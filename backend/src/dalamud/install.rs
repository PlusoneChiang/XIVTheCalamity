use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    sync::Mutex,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tempfile::{NamedTempFile, TempDir};

use super::MAX_ARCHIVE_SIZE;
use super::archive::{
    check_cancelled, checked_path, copy_tree, extract, relative_path, replace_directory,
};
use super::paths::Paths;
use super::release::{Asset, AssetManifest, assets_manifest, remote_version, request};
use crate::config;

static INSTALL_LOCK: Mutex<()> = Mutex::new(());

pub fn status(client: &Client, user_data: &Path, pre_release: bool) -> Value {
    let paths = Paths::new(user_data);
    if let Ok(_guard) = INSTALL_LOCK.try_lock() {
        maintain_legacy(user_data, &paths, &AtomicBool::new(false));
    }
    let local = paths.local_version(pre_release);
    let local_version = local
        .as_ref()
        .and_then(|version| version["assemblyVersion"].as_str());
    let runtime = paths.runtime_version();
    let assets_version = paths.assets_version();
    let mut status = json!({
        "localVersion": local_version,
        "localVersionInfo": local,
        "runtimeVersion": runtime,
        "runtimeInstalled": runtime.is_some(),
        "assetsInstalled": assets_version > 0,
        "assetsVersion": assets_version
    });
    match remote_version(client, pre_release) {
        Ok(remote) => {
            status["state"] = json!(if let Some(local_version) = local_version {
                let remote_assets = assets_manifest(client)
                    .map(|manifest| manifest.version)
                    .unwrap_or(0);
                if local_version == remote.version
                    && runtime.as_deref() == Some(remote.runtime_version.as_str())
                    && assets_version == remote_assets
                {
                    1
                } else {
                    2
                }
            } else {
                0
            });
            status["remoteVersion"] = json!(remote.version);
            status["supportedGameVersion"] = json!(remote.game_version);
        }
        Err(error) => {
            status["state"] = json!(5);
            status["errorMessage"] = json!(error.to_string());
        }
    }
    status
}

pub fn install(
    client: &Client,
    user_data: &Path,
    pre_release: bool,
    cancelled: &AtomicBool,
    mut emit: impl FnMut(&str, Value),
) -> Result<()> {
    let _guard = INSTALL_LOCK
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Dalamud 正在更新"))?;
    fs::create_dir_all(user_data)?;
    let root = user_data.canonicalize()?;
    let paths = Paths::new(&root);
    maintain_legacy(&root, &paths, cancelled);
    paths.ensure(&root, &config::active(&root)?)?;
    progress(&mut emit, 0, "檢查 Dalamud 版本", 0, 0, false);
    check_cancelled(cancelled)?;
    let remote = remote_version(client, pre_release)?;
    let current_version = paths.local_version(pre_release);
    let channel = paths.channel(pre_release);
    if current_version
        .as_ref()
        .and_then(|version| version["assemblyVersion"].as_str())
        != Some(remote.version.as_str())
        || !channel.join("Dalamud.Injector.exe").is_file()
    {
        let stage = TempDir::new_in(&paths.hooks)?;
        let archive = download(
            client,
            &remote.url,
            stage.path(),
            cancelled,
            |done, total| {
                progress(&mut emit, 1, "Dalamud", done, total, false);
            },
        )?;
        ensure!(
            digest::<Sha256>(archive.path(), cancelled)?.eq_ignore_ascii_case(&remote.sha256),
            "Dalamud 套件 SHA-256 不符"
        );
        let output = stage.path().join("package");
        progress(&mut emit, 2, "解壓 Dalamud", 0, 0, false);
        extract(archive.path(), &output, cancelled)?;
        ensure!(
            output.join("Dalamud.Injector.exe").is_file(),
            "Dalamud 套件缺少 Injector"
        );
        fs::write(
            output.join("version.json"),
            serde_json::to_vec(&remote.record)?,
        )?;
        check_cancelled(cancelled)?;
        replace_directory(&output, &channel)?;
    }

    if paths.runtime_version().as_deref() != Some(remote.runtime_version.as_str())
        || !runtime_layout(&paths.runtime, &remote.runtime_version)
    {
        install_runtime(
            client,
            &paths.runtime,
            &remote.runtime_version,
            cancelled,
            &mut emit,
        )?;
    }
    let manifest = assets_manifest(client)?;
    install_assets(client, &paths, &manifest, cancelled, &mut emit)?;
    let assets_version = paths.assets_version();
    if assets_version > 0 {
        cleanup_directories(&paths.assets, |name, _| {
            name.parse::<u64>()
                .is_ok_and(|version| version != assets_version)
        });
    }
    progress(&mut emit, 7, "Dalamud 更新完成", 1, 1, true);
    Ok(())
}

fn maintain_legacy(root: &Path, paths: &Paths, cancelled: &AtomicBool) {
    if cancelled.load(Ordering::Acquire) {
        return;
    }
    let profiles = root.join("profiles");
    for parent in std::iter::once(root.to_path_buf()).chain(
        checked_path(root, Path::new("profiles"))
            .and_then(|_| Ok(fs::read_dir(profiles)?))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path()),
    ) {
        if let Err(error) = migrate_legacy(&parent, cancelled) {
            eprintln!("Dalamud 舊目錄遷移失敗：{error}");
        }
    }
    if checked_path(root, Path::new("dalamud/hooks")).is_ok()
        && [false, true].iter().any(|&preview| {
            paths
                .channel(preview)
                .join("Dalamud.Injector.exe")
                .is_file()
        })
    {
        let legacy =
            regex::Regex::new(r"^v?\d+\.\d+\.\d+\.\d+-tc\.[1-9]\d*(?:-rc\.[1-9]\d*)?$").unwrap();
        cleanup_directories(&paths.hooks, |name, path| {
            legacy.is_match(name) && path.join("version.json").is_file()
        });
    }
}

fn cleanup_directories(root: &Path, remove: impl Fn(&str, &Path) -> bool) {
    if !fs::symlink_metadata(root).is_ok_and(|entry| entry.is_dir()) {
        return;
    }
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir())
            && entry
                .file_name()
                .to_str()
                .is_some_and(|name| remove(name, &path))
            && let Err(error) = fs::remove_dir_all(&path)
        {
            eprintln!("無法清理舊版 Dalamud 目錄：{error}");
        }
    }
}

fn migrate_legacy(parent: &Path, cancelled: &AtomicBool) -> Result<()> {
    let Some(legacy) = fs::read_dir(parent)?
        .filter_map(|entry| entry.ok())
        .find(|entry| {
            entry.file_name() == "Dalamud" && entry.file_type().is_ok_and(|kind| kind.is_dir())
        })
    else {
        return Ok(());
    };
    let staged = TempDir::new_in(parent)?;
    let output = staged.path().join("dalamud");
    fs::create_dir(&output)?;
    for entry in fs::read_dir(legacy.path())? {
        check_cancelled(cancelled)?;
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            let name = entry.file_name();
            let name = name.to_str().context("Dalamud 目錄名稱格式無效")?;
            let mut chars = name.chars();
            let mut target_name: String = chars
                .next()
                .into_iter()
                .flat_map(char::to_lowercase)
                .collect();
            target_name.push_str(chars.as_str());
            if name.eq_ignore_ascii_case("Plugins") {
                target_name = "installedPlugins".into();
            }
            copy_tree(&entry.path(), &output.join(target_name), cancelled)?;
        } else {
            ensure!(kind.is_file(), "Dalamud 舊目錄包含不支援的檔案類型");
            fs::copy(entry.path(), output.join(entry.file_name()))?;
        }
    }
    let backup = staged.path().join("previous");
    let destination = parent.join("dalamud");
    fs::rename(legacy.path(), &backup)?;
    let published = if destination.exists() {
        Err(anyhow::anyhow!("已有新的 dalamud 目錄，保留兩份資料"))
    } else {
        fs::rename(output, destination).context("無法移入新的 Dalamud 目錄")
    };
    if let Err(error) = published {
        if let Err(restore) = fs::rename(backup, legacy.path()) {
            let saved = staged.keep();
            bail!(
                "Dalamud 遷移失敗：{error}。無法還原：{restore}。備份位於 {}",
                saved.display()
            );
        }
        return Err(error);
    }
    Ok(())
}

fn runtime_layout(root: &Path, version: &str) -> bool {
    root.join("dotnet.exe").is_file()
        && ["Microsoft.NETCore.App", "Microsoft.WindowsDesktop.App"]
            .iter()
            .all(|name| root.join("shared").join(name).join(version).is_dir())
}

fn install_runtime(
    client: &Client,
    destination: &Path,
    version: &str,
    cancelled: &AtomicBool,
    emit: &mut impl FnMut(&str, Value),
) -> Result<()> {
    let stage = TempDir::new_in(destination.parent().context("Runtime 目錄無效")?)?;
    let output = stage.path().join("runtime");
    for (kind, file) in [
        ("Runtime", format!("dotnet-runtime-{version}-win-x64.zip")),
        (
            "WindowsDesktop",
            format!("windowsdesktop-runtime-{version}-win-x64.zip"),
        ),
    ] {
        let url = format!("https://dotnetcli.azureedge.net/dotnet/{kind}/{version}/{file}");
        let archive = download(client, &url, stage.path(), cancelled, |done, total| {
            progress(emit, 3, &file, done, total, false);
        })?;
        progress(emit, 4, &file, 0, 0, false);
        extract(archive.path(), &output, cancelled)?;
    }
    ensure!(runtime_layout(&output, version), "Runtime ZIP 結構不完整");
    fs::write(output.join("version"), version.as_bytes())?;
    check_cancelled(cancelled)?;
    replace_directory(&output, destination)
}

fn install_assets(
    client: &Client,
    paths: &Paths,
    manifest: &AssetManifest,
    cancelled: &AtomicBool,
    emit: &mut impl FnMut(&str, Value),
) -> Result<()> {
    let destination = paths.assets.join(manifest.version.to_string());
    let dev = paths.assets.join("dev");
    let force = paths.assets_version() != manifest.version;
    let current = |root: &Path, asset: &Asset| {
        relative_path(&asset.file_name)
            .and_then(|path| checked_path(root, &path))
            .and_then(|path| verify_asset(&path, asset, cancelled))
            .is_ok()
    };
    if !force
        && destination.is_dir()
        && dev.is_dir()
        && manifest
            .assets
            .iter()
            .all(|asset| current(&destination, asset) && current(&dev, asset))
    {
        return Ok(());
    }
    let stage = TempDir::new_in(&paths.assets)?;
    let output = stage.path().join("assets");
    fs::create_dir(&output)?;
    if let Some(url) = manifest
        .package
        .as_deref()
        .filter(|url| force && !url.is_empty())
    {
        let archive = download(client, url, stage.path(), cancelled, |done, total| {
            progress(emit, 5, "Dalamud 資源 ZIP", done, total, false);
        })?;
        extract(archive.path(), &output, cancelled)?;
    } else {
        for (index, asset) in manifest.assets.iter().enumerate() {
            check_cancelled(cancelled)?;
            let relative = relative_path(&asset.file_name)?;
            let target = output.join(&relative);
            fs::create_dir_all(target.parent().context("Dalamud 資源目錄無效")?)?;
            let cached = destination.join(&relative);
            if !force && current(&destination, asset) {
                fs::copy(cached, &target)?;
            } else {
                let downloaded = download(client, &asset.url, stage.path(), cancelled, |_, _| {})?;
                verify_asset(downloaded.path(), asset, cancelled)?;
                downloaded.persist(target)?;
            }
            emit(
                "progress",
                json!({
                    "stage": 5,
                    "currentFile": asset.file_name,
                    "completedItems": index + 1,
                    "totalItems": manifest.assets.len(),
                    "percentage": (index + 1) as f64 * 100.0 / manifest.assets.len() as f64,
                }),
            );
        }
    }
    progress(emit, 6, "驗證 Dalamud 資源", 0, 0, false);
    for asset in &manifest.assets {
        verify_asset(
            &output.join(relative_path(&asset.file_name)?),
            asset,
            cancelled,
        )?;
    }
    let dev_output = stage.path().join("dev");
    copy_tree(&output, &dev_output, cancelled)?;
    check_cancelled(cancelled)?;
    replace_directory(&output, &destination)?;
    replace_directory(&dev_output, &dev)?;
    let mut marker = NamedTempFile::new_in(&paths.assets)?;
    write!(marker, "{}", manifest.version)?;
    marker.as_file().sync_all()?;
    marker.persist(paths.assets.join("asset.ver"))?;
    Ok(())
}

fn verify_asset(path: &Path, asset: &Asset, cancelled: &AtomicBool) -> Result<()> {
    ensure!(path.is_file(), "找不到 Dalamud 資源 {}", asset.file_name);
    if !asset.hash.is_empty() {
        ensure!(
            digest::<Sha1>(path, cancelled)?.eq_ignore_ascii_case(&asset.hash),
            "Dalamud 資源 {} 的 SHA-1 不符",
            asset.file_name
        );
    }
    Ok(())
}

fn digest<D: Digest>(path: &Path, cancelled: &AtomicBool) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = D::new();
    let mut buffer = [0; 65_536];
    loop {
        check_cancelled(cancelled)?;
        let size = file.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        hash.update(&buffer[..size]);
    }
    let mut result = String::new();
    use std::fmt::Write as _;
    for byte in hash.finalize() {
        write!(&mut result, "{byte:02x}")?;
    }
    Ok(result)
}

fn download(
    client: &Client,
    url: &str,
    parent: &Path,
    cancelled: &AtomicBool,
    mut report: impl FnMut(u64, u64),
) -> Result<NamedTempFile> {
    check_cancelled(cancelled)?;
    let mut response = request(client, url, Duration::from_secs(600))?;
    let total = response.content_length().unwrap_or(0);
    ensure!(total <= MAX_ARCHIVE_SIZE, "Dalamud 下載檔超出大小限制");
    let mut file = NamedTempFile::new_in(parent)?;
    let mut buffer = [0; 65_536];
    let mut done = 0;
    let mut last = Instant::now();
    report(0, total);
    loop {
        check_cancelled(cancelled)?;
        let size = response.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        done += size as u64;
        ensure!(
            done <= MAX_ARCHIVE_SIZE && (total == 0 || done <= total),
            "Dalamud 下載檔大小不符"
        );
        file.write_all(&buffer[..size])?;
        if last.elapsed() >= Duration::from_millis(200) {
            report(done, total);
            last = Instant::now();
        }
    }
    ensure!(total == 0 || done == total, "Dalamud 下載檔大小不符");
    file.as_file().sync_all()?;
    report(done, total);
    Ok(file)
}

fn progress(
    emit: &mut impl FnMut(&str, Value),
    stage: u8,
    message: &str,
    done: u64,
    total: u64,
    complete: bool,
) {
    emit(
        if complete { "complete" } else { "progress" },
        json!({
            "stage": stage,
            "currentFile": message,
            "totalBytes": total,
            "bytesDownloaded": done,
            "percentage": if total == 0 { 0.0 } else { done as f64 * 100.0 / total as f64 },
            "isComplete": complete,
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_plugin_data_with_its_nested_names() {
        let root = TempDir::new().unwrap();
        let plugin = root.path().join("Dalamud/Plugins/Example");
        fs::create_dir_all(&plugin).unwrap();
        fs::write(plugin.join("Data.json"), "{}").unwrap();
        migrate_legacy(root.path(), &AtomicBool::new(false)).unwrap();
        assert_eq!(
            fs::read_to_string(
                root.path()
                    .join("dalamud/installedPlugins/Example/Data.json")
            )
            .unwrap(),
            "{}"
        );
        migrate_legacy(root.path(), &AtomicBool::new(false)).unwrap();
        assert_eq!(
            fs::read_dir(root.path())
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .file_name(),
            "dalamud"
        );
    }
}
