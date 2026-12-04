use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::{StatusCode, Url, blocking::Client};
use serde::Serialize;
use serde_json::{Map, Value, json};
use tempfile::NamedTempFile;

use crate::patch::{install_patch, verify_patch};

const BASE_VERSION: &str = "2012.01.01.0000.0000";
const VERSION_URL: &str = "http://patch-gamever.ffxiv.com.tw/http/win32/ffxivtc_release_tc_game";
const PATCH_HOST: &str = "patch-dl.ffxiv.com.tw";
const REPOSITORIES: [&str; 7] = ["Boot", "Game", "Ex1", "Ex2", "Ex3", "Ex4", "Ex5"];
const DOWNLOAD_WORKERS: usize = 4;

static UPDATE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Patch {
    repository: usize,
    version: String,
    hash_type: String,
    hash_block_size: u64,
    hashes: Vec<String>,
    url: String,
    file_name: String,
    size: u64,
}

fn version_file(repository: usize) -> PathBuf {
    match repository {
        0 => PathBuf::from("boot/ffxivboot.ver"),
        1 => PathBuf::from("game/ffxivgame.ver"),
        n => {
            let expansion = format!("ex{}", n - 1);
            Path::new("game/sqpack")
                .join(&expansion)
                .join(format!("{expansion}.ver"))
        }
    }
}

fn local_versions(game_path: &Path) -> [Option<String>; 7] {
    std::array::from_fn(|repository| {
        fs::read_to_string(game_path.join(version_file(repository)))
            .ok()
            .map(|version| version.trim_start_matches('\u{feff}').trim().to_owned())
    })
}

fn versions_json(game_path: &Path, versions: &[Option<String>; 7]) -> Value {
    let entries: Map<String, Value> = versions
        .iter()
        .enumerate()
        .map(|(repo, local)| {
            let version = local.as_deref().unwrap_or(BASE_VERSION);
            let file_path = local
                .as_ref()
                .map(|_| {
                    game_path
                        .join(version_file(repo))
                        .to_string_lossy()
                        .into_owned()
                })
                .unwrap_or_default();
            (
                REPOSITORIES[repo].to_owned(),
                json!({
                    "repository": repo,
                    "version": version,
                    "filePath": file_path,
                    "isBaseVersion": version.starts_with("2012.01.01")
                }),
            )
        })
        .collect();
    json!({ "versions": entries })
}

pub fn versions(game_path: &Path) -> Result<Value> {
    ensure!(game_path.is_dir(), "遊戲目錄不存在");
    Ok(versions_json(game_path, &local_versions(game_path)))
}

pub fn check(client: &Client, game_path: &Path) -> Result<Value> {
    let versions = local_versions(game_path);
    let patches = fetch_required(client, &versions)?;
    let total = total_size(&patches)?;
    Ok(json!({
        "needsUpdate": !patches.is_empty(),
        "requiredPatches": patches,
        "totalDownloadSize": total,
        "currentVersions": versions_json(game_path, &versions)
    }))
}

fn total_size(patches: &[Patch]) -> Result<u64> {
    patches.iter().try_fold(0_u64, |size, patch| {
        size.checked_add(patch.size).context("更新總大小超出範圍")
    })
}

fn fetch_required(client: &Client, versions: &[Option<String>; 7]) -> Result<Vec<Patch>> {
    let version = versions[1].as_deref().unwrap_or(BASE_VERSION);
    ensure!(
        version.bytes().all(|b| b.is_ascii_digit() || b == b'.'),
        "遊戲版本格式無效"
    );
    let mut body = String::from("\n");
    for (repo, version) in versions.iter().enumerate().skip(2) {
        if let Some(version) = version {
            ensure!(
                version.bytes().all(|b| b.is_ascii_digit() || b == b'.'),
                "資料片版本格式無效"
            );
            body.push_str(&format!("ex{}\t{version}\n", repo - 1));
        }
    }

    let response = client
        .post(format!("{VERSION_URL}/{version}/"))
        .timeout(Duration::from_secs(30))
        .header("X-Hash-Check", "enabled")
        .body(body)
        .send()
        .context("無法取得台服更新清單")?
        .error_for_status()
        .context("台服更新清單回應錯誤")?;
    if response.status() == StatusCode::NO_CONTENT {
        return Ok(Vec::new());
    }
    parse_required(&response.text()?, versions)
}

fn parse_required(text: &str, versions: &[Option<String>; 7]) -> Result<Vec<Patch>> {
    if !text.contains(PATCH_HOST) {
        return Ok(Vec::new());
    }
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<_> = normalized.split('\n').collect();
    ensure!(lines.len() >= 7, "台服更新清單格式無效");
    let mut patches = Vec::new();
    for line in &lines[5..lines.len() - 2] {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() < 6 {
            continue;
        }
        let url_field = fields[if fields.len() == 9 { 8 } else { 5 }];
        if !(url_field.starts_with("http://") || url_field.starts_with("https://")) {
            continue;
        }
        let mut url = Url::parse(url_field).context("更新檔網址格式無效")?;
        ensure!(is_patch_url(&url), "更新檔網址的來源無效");
        url.set_scheme("https")
            .map_err(|_| anyhow::anyhow!("無法啟用更新檔 HTTPS"))?;
        let repository = (1..=5)
            .find(|n| url.path().contains(&format!("/ex{n}/")))
            .map(|n| n + 1)
            .unwrap_or(if url.path().contains("/boot/") { 0 } else { 1 });
        if repository == 0 {
            continue;
        }
        let version = fields[4];
        if version <= versions[repository].as_deref().unwrap_or(BASE_VERSION) {
            continue;
        }
        ensure!(
            !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit() || b == b'.'),
            "更新版本格式無效"
        );
        let file_name = url
            .path_segments()
            .and_then(|mut parts| parts.next_back())
            .filter(|name| {
                !name.is_empty()
                    && name.ends_with(".patch")
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
            })
            .context("更新檔名稱格式無效")?;
        let (hash_type, hash_block_size, hashes) = if fields.len() == 9 {
            (
                fields[5],
                fields[6].parse().unwrap_or_default(),
                fields[7]
                    .split(',')
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
                    .collect(),
            )
        } else {
            ("", 0, Vec::new())
        };
        patches.push(Patch {
            repository,
            version: version.to_owned(),
            hash_type: hash_type.to_owned(),
            hash_block_size,
            hashes,
            file_name: file_name.to_owned(),
            url: url.into(),
            size: fields[0].trim().parse().context("更新檔大小格式無效")?,
        });
    }

    patches.sort_by(|a, b| (a.repository, &a.version).cmp(&(b.repository, &b.version)));
    let mut seen = HashSet::new();
    patches.retain(|patch| seen.insert((patch.repository, patch.file_name.clone())));
    Ok(patches)
}

fn is_patch_url(url: &Url) -> bool {
    url.host_str() == Some(PATCH_HOST)
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
}

pub fn install(
    client: &Client,
    game_path: &Path,
    cancelled: &AtomicBool,
    mut emit: impl FnMut(&str, Value),
) -> Result<()> {
    let _guard = UPDATE_LOCK
        .try_lock()
        .map_err(|_| anyhow::anyhow!("已有遊戲更新正在執行"))?;
    let root = game_path.canonicalize().context("找不到遊戲目錄")?;
    ensure!(root.is_dir(), "遊戲目錄無效");
    emit(
        "progress",
        json!({
            "stage": "checking", "messageKey": "progress.checking_updates",
            "phase": "checking", "percentage": 0
        }),
    );
    let download_client = Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(600))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 10
                && is_patch_url(attempt.url())
                && attempt.url().scheme() == "https"
            {
                attempt.follow()
            } else {
                attempt.error("更新檔轉址的來源無效")
            }
        }))
        .build()?;

    loop {
        check_cancelled(cancelled)?;
        let patches = fetch_required(client, &local_versions(&root))?;
        if patches.is_empty() {
            break;
        }
        install_batch(&download_client, &root, &patches, cancelled, &mut emit)?;
        backup_versions(&root);
        sleep_cancelled(cancelled, Duration::from_secs(1))?;
    }

    emit(
        "complete",
        json!({
            "stage": "all_complete", "messageKey": "progress.all_complete",
            "phase": "complete", "isComplete": true, "percentage": 100
        }),
    );
    Ok(())
}

enum Download {
    Progress {
        index: usize,
        bytes: u64,
    },
    Ready {
        index: usize,
        result: Result<PathBuf>,
    },
}

fn install_batch(
    client: &Client,
    root: &Path,
    patches: &[Patch],
    cancelled: &AtomicBool,
    emit: &mut impl FnMut(&str, Value),
) -> Result<()> {
    let total = total_size(patches)?;
    let paths: Vec<PathBuf> = patches
        .iter()
        .map(|patch| {
            safe_path(
                root,
                &Path::new(".patches")
                    .join(REPOSITORIES[patch.repository])
                    .join(&patch.file_name),
            )
        })
        .collect::<Result<_>>()?;
    let next = AtomicUsize::new(0);
    let stopped = AtomicBool::new(false);
    let interrupted = || cancelled.load(Ordering::Relaxed) || stopped.load(Ordering::Relaxed);

    thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        for _ in 0..DOWNLOAD_WORKERS.min(patches.len()) {
            let tx = tx.clone();
            let paths = &paths;
            let next = &next;
            scope.spawn(move || {
                while !interrupted() {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(patch) = patches.get(index) else {
                        break;
                    };
                    let result =
                        download_one(client, patch, &paths[index], &interrupted, |bytes| {
                            let _ = tx.send(Download::Progress { index, bytes });
                        });
                    let failed = result.is_err();
                    if tx.send(Download::Ready { index, result }).is_err() || failed {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let result = (|| {
            let mut slots = Vec::<Option<Result<PathBuf>>>::new();
            slots.resize_with(patches.len(), || None);
            let mut bytes = vec![0_u64; patches.len()];
            let mut ready = 0;
            let mut downloading = HashSet::new();
            let mut installed = 0;
            let started = Instant::now();
            while installed < patches.len() {
                check_cancelled(cancelled)?;
                if let Some(result) = slots[installed].take() {
                    let patch = &patches[installed];
                    let path = result?;
                    let mut progress = progress_value(
                        "installing",
                        patch,
                        installed,
                        downloading.len(),
                        &bytes,
                        total,
                        started,
                    );
                    progress["installingCount"] = json!(1);
                    progress["installingFileName"] = json!(patch.file_name);
                    emit("progress", progress);
                    let target = safe_path(
                        root,
                        Path::new(if patch.repository == 0 {
                            "boot"
                        } else {
                            "game"
                        }),
                    )?;
                    fs::create_dir_all(&target)?;
                    install_patch(&path, &target)
                        .with_context(|| format!("無法安裝 {}", patch.file_name))?;
                    let version = safe_path(root, &version_file(patch.repository))?;
                    fs::create_dir_all(version.parent().context("版本目錄無效")?)?;
                    let mut temp = temporary_file(&version)?;
                    temp.write_all(patch.version.as_bytes())?;
                    temp.as_file().sync_all()?;
                    temp.persist(&version)?;
                    let _ = fs::remove_file(path);
                    installed += 1;
                    continue;
                }
                let message = match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(message) => message,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => bail!("更新檔下載已中斷"),
                };
                let index = match message {
                    Download::Progress {
                        index,
                        bytes: current,
                    } => {
                        bytes[index] = current;
                        downloading.insert(index);
                        index
                    }
                    Download::Ready { index, result } => {
                        if result.is_ok() {
                            ready += 1;
                            bytes[index] = patches[index].size;
                        }
                        downloading.remove(&index);
                        slots[index] = Some(result);
                        index
                    }
                };
                let mut progress = progress_value(
                    "downloading",
                    &patches[index],
                    installed,
                    downloading.len(),
                    &bytes,
                    total,
                    started,
                );
                progress["currentFileDownloaded"] = json!(bytes[index]);
                progress["downloadedCount"] = json!(ready);
                emit("progress", progress);
            }
            Ok(())
        })();
        stopped.store(true, Ordering::Relaxed);
        drop(rx);
        result
    })
}

fn progress_value(
    phase: &str,
    patch: &Patch,
    installed: usize,
    downloading: usize,
    bytes: &[u64],
    total: u64,
    started: Instant,
) -> Value {
    let received: u64 = bytes.iter().sum();
    let speed = received as f64 / started.elapsed().as_secs_f64().max(0.001);
    let remaining = if speed > 0.0 {
        (total.saturating_sub(received) as f64 / speed) as u64
    } else {
        0
    };
    json!({
        "stage": phase,
        "messageKey": if phase == "installing" { "progress.installing" } else { "progress.downloading" },
        "phase": phase,
        "totalPatches": bytes.len(),
        "installedPatches": installed,
        "completedPatches": installed,
        "downloadingCount": downloading,
        "installingCount": 0,
        "currentFileName": patch.file_name,
        "currentFileSize": patch.size,
        "totalBytesDownloaded": received,
        "totalBytes": total,
        "downloadSpeedBytesPerSec": speed,
        "estimatedTimeRemaining": format!("{:02}:{:02}:{:02}", remaining / 3600, remaining / 60 % 60, remaining % 60),
        "percentage": if total == 0 { 0.0 } else { received as f64 * 100.0 / total as f64 },
    })
}

fn download_one(
    client: &Client,
    patch: &Patch,
    path: &Path,
    interrupted: &impl Fn() -> bool,
    mut progress: impl FnMut(u64),
) -> Result<PathBuf> {
    let verify = |file: &Path| {
        verify_patch(
            file,
            patch.size,
            &patch.hash_type,
            patch.hash_block_size,
            &patch.hashes,
            patch.repository == 0,
        )
    };
    if path.is_file() && verify(path).is_ok() {
        return Ok(path.to_owned());
    }

    fs::create_dir_all(path.parent().context("更新快取目錄無效")?)?;
    for attempt in 1..=3 {
        ensure!(!interrupted(), "更新已取消");
        progress(0);
        let mut response = client.get(&patch.url).send()?.error_for_status()?;
        if let Some(length) = response.content_length() {
            ensure!(length == patch.size, "伺服器回報的更新檔大小不符");
        }
        let mut temp = temporary_file(path)?;
        let mut bytes = 0;
        let mut buf = [0_u8; 81_920];
        let mut last = Instant::now();
        loop {
            ensure!(!interrupted(), "更新已取消");
            let count = response.read(&mut buf)?;
            if count == 0 {
                break;
            }
            bytes += count as u64;
            ensure!(bytes <= patch.size, "更新檔大小超出預期");
            temp.write_all(&buf[..count])?;
            if last.elapsed() >= Duration::from_millis(200) {
                progress(bytes);
                last = Instant::now();
            }
        }
        temp.as_file().sync_all()?;
        let result = verify(temp.path());
        if result.is_ok() {
            temp.persist(path)?;
            return Ok(path.to_owned());
        }
        if attempt == 3 {
            return result
                .with_context(|| format!("更新檔 {} 校驗失敗", patch.file_name))
                .map(|()| path.to_owned());
        }
        for _ in 0..attempt * 10 {
            ensure!(!interrupted(), "更新已取消");
            thread::sleep(Duration::from_millis(100));
        }
    }
    unreachable!()
}

// 避免沿用安裝目錄裡可能指向其他位置的快取、版本或遊戲資料夾。
fn safe_path(root: &Path, relative: &Path) -> Result<PathBuf> {
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(component) = component else {
            bail!("更新目標路徑無效")
        };
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                ensure!(!metadata.file_type().is_symlink(), "更新目標含有符號連結");
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    ensure!(
                        metadata.file_attributes() & 0x400 == 0,
                        "更新目標含有重新解析點"
                    );
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(current)
}

fn temporary_file(destination: &Path) -> Result<NamedTempFile> {
    Ok(NamedTempFile::new_in(
        destination.parent().context("更新目標路徑無效")?,
    )?)
}

fn backup_versions(root: &Path) {
    for repo in 0..REPOSITORIES.len() {
        let relative = version_file(repo);
        let result = (|| -> Result<()> {
            let source = safe_path(root, &relative)?;
            if !source.is_file() {
                return Ok(());
            }
            let backup = safe_path(root, &relative.with_extension("bck"))?;
            let mut temp = temporary_file(&backup)?;
            io::copy(&mut File::open(&source)?, &mut temp)?;
            temp.as_file().sync_all()?;
            temp.persist(backup)?;
            Ok(())
        })();
        if let Err(error) = result {
            eprintln!("無法備份版本 {}：{error}", relative.display());
        }
    }
}

fn check_cancelled(cancelled: &AtomicBool) -> Result<()> {
    ensure!(!cancelled.load(Ordering::Relaxed), "更新已取消");
    Ok(())
}

fn sleep_cancelled(cancelled: &AtomicBool, delay: Duration) -> Result<()> {
    let start = Instant::now();
    while let Some(remaining) = delay.checked_sub(start.elapsed()) {
        check_cancelled(cancelled)?;
        thread::sleep(remaining.min(Duration::from_millis(100)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taiwan_list_filters_and_orders_repositories() {
        let mut versions = std::array::from_fn(|_| None);
        versions[1] = Some("2026.01.02.0000.0000".to_owned());
        let row = |version, path| {
            format!("10\t-\t-\t-\t{version}\tsha1\t10\tdeadbeef\thttp://{PATCH_HOST}/{path}")
        };
        let ex1 = row("2026.01.04.0000.0000", "game/ex1/hash/ex1.patch");
        let game = row("2026.01.03.0000.0000", "game/hash/game.patch");
        let old = row("2026.01.01.0000.0000", "game/hash/old.patch");
        let boot = row("2026.01.04.0000.0000", "boot/hash/boot.patch");
        let text = format!(
            "1\r\n2\r\n3\r\n4\r\n5\r\n{ex1}\r\n{old}\r\n{game}\r\n{game}\r\n{boot}\r\n--\r\n"
        );
        let patches = parse_required(&text, &versions).unwrap();
        assert_eq!(
            patches.iter().map(|p| p.repository).collect::<Vec<_>>(),
            [1, 2]
        );
        assert!(patches[0].url.starts_with("https://"));
        assert_eq!(total_size(&patches).unwrap(), 20);
    }

    #[test]
    fn cached_batch_commits_versions_and_cleans_up() {
        let root = tempfile::tempdir().unwrap();
        let patch_dir = root.path().join(".patches/Ex1");
        fs::create_dir_all(&patch_dir).unwrap();
        let mut bytes = b"\x91ZIPATCH\r\n\x1a\n\0\0\0\0EOF_".to_vec();
        bytes.extend_from_slice(&crc32fast::hash(b"EOF_").to_be_bytes());
        let patches: Vec<_> = ["2026.01.02.0000.0000", "2026.01.03.0000.0000"]
            .into_iter()
            .map(|version| {
                let file_name = format!("D{version}.patch");
                fs::write(patch_dir.join(&file_name), &bytes).unwrap();
                Patch {
                    repository: 2,
                    file_name,
                    version: version.to_owned(),
                    hash_type: String::new(),
                    hash_block_size: 0,
                    hashes: Vec::new(),
                    url: String::new(),
                    size: bytes.len() as u64,
                }
            })
            .collect();
        let mut installs = Vec::new();
        install_batch(
            &Client::new(),
            root.path(),
            &patches,
            &AtomicBool::new(false),
            &mut |_, value| {
                if let Some(name) = value.get("installingFileName").and_then(Value::as_str) {
                    installs.push(name.to_owned());
                }
            },
        )
        .unwrap();
        backup_versions(root.path());
        assert_eq!(
            installs,
            patches
                .iter()
                .map(|patch| patch.file_name.as_str())
                .collect::<Vec<_>>()
        );
        let current = fs::read_to_string(root.path().join(version_file(2))).unwrap();
        let backup =
            fs::read_to_string(root.path().join(version_file(2).with_extension("bck"))).unwrap();
        assert_eq!(current, "2026.01.03.0000.0000");
        assert_eq!(backup, current);
        assert_eq!(fs::read_dir(patch_dir).unwrap().count(), 0);
    }
}
