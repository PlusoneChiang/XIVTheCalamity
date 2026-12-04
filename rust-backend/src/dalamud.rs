use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::{Client, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use tempfile::{NamedTempFile, TempDir};
use zip::ZipArchive;

use crate::config;

const RELEASES: &str =
    "https://api.github.com/repos/PlusoneChiang/Dalamud-TC-Patcher/releases?per_page=100";
const ASSETS: &str = "https://plusonechiang.github.io/DalamudAssets/asset.json";
const MAX_ARCHIVE_SIZE: u64 = 8 * 1024 * 1024 * 1024;
static INSTALL_LOCK: Mutex<()> = Mutex::new(());

struct Paths {
    base: PathBuf,
    hooks: PathBuf,
    runtime: PathBuf,
    assets: PathBuf,
}

impl Paths {
    fn new(root: &Path) -> Self {
        let base = root.join("dalamud");
        Self {
            hooks: base.join("hooks"),
            runtime: base.join("runtime"),
            assets: base.join("assets"),
            base,
        }
    }

    fn channel(&self, pre_release: bool) -> PathBuf {
        self.hooks.join(if pre_release { "dev" } else { "release" })
    }

    fn local_version(&self, pre_release: bool) -> Option<Value> {
        let file = File::open(self.channel(pre_release).join("version.json")).ok()?;
        let value: Value = serde_json::from_reader(file).ok()?;
        value["assemblyVersion"].as_str()?;
        Some(value)
    }

    fn runtime_version(&self) -> Option<String> {
        fs::read_to_string(self.runtime.join("version"))
            .ok()
            .map(|version| version.trim().to_owned())
    }

    fn assets_version(&self) -> u64 {
        fs::read_to_string(self.assets.join("asset.ver"))
            .ok()
            .and_then(|version| version.trim().parse().ok())
            .unwrap_or_default()
    }

    fn ensure(&self, user_data: &Path, profile: &str) -> Result<()> {
        let profile_data = config::profile_dir(user_data, profile)?;
        for path in [
            self.hooks.clone(),
            self.runtime.clone(),
            self.assets.clone(),
            profile_data.join("dalamud/config"),
            profile_data.join("dalamud/installedPlugins"),
            user_data.join("logs/dalamud"),
        ] {
            let relative = path
                .strip_prefix(user_data)
                .context("Dalamud 目錄超出資料根目錄")?;
            checked_path(user_data, relative)?;
            fs::create_dir_all(path)?;
        }
        Ok(())
    }
}

pub fn paths(user_data: &Path, profile: &str, pre_release: bool) -> Result<Value> {
    let paths = Paths::new(user_data);
    let profile_path = config::profile_dir(user_data, profile)?.join("dalamud");
    Ok(json!({
        "basePath": paths.base,
        "hooksPath": paths.hooks,
        "runtimePath": paths.runtime,
        "assetsPath": paths.assets,
        "configPath": profile_path.join("config"),
        "pluginsPath": profile_path.join("installedPlugins"),
        "injectorPath": paths.channel(pre_release).join("Dalamud.Injector.exe"),
    }))
}

#[derive(Deserialize)]
struct Release {
    draft: bool,
    prerelease: bool,
    tag_name: String,
    name: Option<String>,
    published_at: Option<String>,
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

impl Release {
    fn asset(&self, name: &str) -> Result<&str> {
        let mut matching = self.assets.iter().filter(|asset| asset.name == name);
        let found = matching.next().context("Dalamud 發布缺少必要附件")?;
        ensure!(matching.next().is_none(), "Dalamud 發布附件名稱重複");
        Ok(&found.browser_download_url)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseInfo {
    id: String,
    upstream_version: String,
    game_version: String,
    release_tag: String,
    runtime_requirements: Value,
}

struct Remote {
    version: String,
    game_version: String,
    runtime_version: String,
    url: String,
    sha256: String,
    record: Value,
}

fn https_url(url: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(url)?;
    ensure!(
        url.scheme() == "https" && url.username().is_empty() && url.password().is_none(),
        "Dalamud 下載網址必須使用 HTTPS"
    );
    ensure!(url.host_str().is_some(), "Dalamud 下載網址缺少主機");
    Ok(url)
}

fn request(client: &Client, url: &str, timeout: Duration) -> Result<Response> {
    let url = https_url(url)?;
    let response = client
        .get(url)
        .header("User-Agent", "XIVTheCalamity")
        .timeout(timeout)
        .send()?
        .error_for_status()?;
    ensure!(
        response.url().scheme() == "https",
        "Dalamud 下載轉址必須使用 HTTPS"
    );
    Ok(response)
}

fn metadata(client: &Client, url: &str) -> Result<Response> {
    request(client, url, Duration::from_secs(30))
}

fn version_parts(version: &str, count: usize) -> bool {
    let parts: Vec<_> = version.split('.').collect();
    parts.len() == count
        && parts.iter().all(|part| {
            part.parse::<u32>()
                .is_ok_and(|number| number <= i32::MAX as u32 && number.to_string() == *part)
        })
}

fn remote_version(client: &Client, pre_release: bool) -> Result<Remote> {
    let mut releases = Vec::new();
    for page in 1.. {
        let batch: Vec<Release> = metadata(client, &format!("{RELEASES}&page={page}"))?.json()?;
        let last_page = batch.len() < 100;
        releases.extend(batch.into_iter().filter(|release| !release.draft));
        if last_page {
            break;
        }
    }
    releases.sort_by(|first, second| second.published_at.cmp(&first.published_at));
    let release = pre_release
        .then(|| releases.iter().find(|release| release.prerelease))
        .flatten()
        .or_else(|| releases.iter().find(|release| !release.prerelease))
        .context("找不到所選 Dalamud 發布版本")?;
    let manifest: ReleaseInfo = metadata(client, release.asset("versionInfo.json")?)?.json()?;
    let name = format!("dalamud-{}.zip", manifest.id);
    let checksum = metadata(client, release.asset(&format!("{name}.sha256"))?)?.text()?;
    parse_release(release, manifest, &checksum)
}

fn parse_release(release: &Release, manifest: ReleaseInfo, checksum: &str) -> Result<Remote> {
    let (upstream, revisions) = manifest
        .id
        .split_once("-tc.")
        .context("Dalamud 版本格式無效")?;
    let (tc, rc) = revisions
        .split_once("-rc.")
        .map_or((revisions, None), |(tc, rc)| (tc, Some(rc)));
    let revision = |part: &str| {
        part.parse::<i32>()
            .ok()
            .filter(|v| *v > 0 && v.to_string() == part)
            .context("Dalamud 修補版次無效")
    };
    let tc = revision(tc)?;
    let rc = rc.map(revision).transpose()?;
    ensure!(
        version_parts(upstream, 4)
            && upstream == manifest.upstream_version
            && manifest.release_tag == release.tag_name
            && manifest.release_tag == format!("v{}", manifest.id)
            && release.prerelease == rc.is_some()
            && !manifest.game_version.trim().is_empty(),
        "Dalamud 版本資訊與發布不一致"
    );
    let file = format!("dalamud-{}.zip", manifest.id);
    let checksum: Vec<_> = checksum.split_whitespace().collect();
    ensure!(
        checksum.len() == 2 && checksum[1] == file && is_hex(checksum[0], 64),
        "Dalamud SHA-256 附件格式無效"
    );

    let injector =
        &manifest.runtime_requirements["Dalamud.Injector.runtimeconfig.json"]["framework"];
    let runtime = injector["version"]
        .as_str()
        .context("Dalamud 缺少 Runtime 版本")?;
    let frameworks = manifest.runtime_requirements["Dalamud.runtimeconfig.json"]["frameworks"]
        .as_array()
        .context("Dalamud 缺少 Runtime 需求")?;
    ensure!(
        injector["name"] == "Microsoft.NETCore.App"
            && version_parts(runtime, 3)
            && frameworks.len() == 2
            && ["Microsoft.NETCore.App", "Microsoft.WindowsDesktop.App"]
                .iter()
                .all(|name| {
                    frameworks.iter().any(|framework| {
                        framework["name"] == *name && framework["version"] == runtime
                    })
                }),
        "Dalamud 與 Injector 必須使用同版 .NET 與 Windows Desktop Runtime"
    );
    let url = release.asset(&file)?;
    https_url(url)?;
    let record = json!({
        "assemblyVersion": manifest.id,
        "upstreamVersion": upstream,
        "tcRevision": tc,
        "preReleaseRevision": rc,
        "supportedGameVer": manifest.game_version,
        "runtimeRequired": true,
        "runtimeVersion": runtime,
        "downloadUrl": url,
        "sha256": checksum[0],
        "track": if release.prerelease { "pre-release" } else { "stable" },
        "displayName": release.name.as_deref().unwrap_or(&release.tag_name),
    });
    Ok(Remote {
        version: manifest.id,
        game_version: manifest.game_version,
        runtime_version: runtime.to_owned(),
        url: url.to_owned(),
        sha256: checksum[0].to_owned(),
        record,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AssetManifest {
    version: u64,
    assets: Vec<Asset>,
    package: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Asset {
    url: String,
    file_name: String,
    #[serde(default)]
    hash: String,
}

fn assets_manifest(client: &Client) -> Result<AssetManifest> {
    let manifest: AssetManifest = metadata(client, ASSETS)?.json()?;
    let mut names = HashSet::new();
    ensure!(
        manifest.version > 0 && !manifest.assets.is_empty(),
        "Dalamud 資源清單無效"
    );
    for asset in &manifest.assets {
        let path = relative_path(&asset.file_name)?;
        ensure!(
            names.insert(path.to_string_lossy().to_lowercase()),
            "Dalamud 資源路徑重複"
        );
        ensure!(
            asset.hash.is_empty() || is_hex(&asset.hash, 40),
            "Dalamud 資源 SHA-1 格式無效"
        );
    }
    Ok(manifest)
}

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

fn is_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|byte| byte.is_ascii_hexdigit())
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

fn check_cancelled(cancelled: &AtomicBool) -> Result<()> {
    ensure!(!cancelled.load(Ordering::Relaxed), "Dalamud 更新已取消");
    Ok(())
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

fn relative_path(raw: &str) -> Result<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let name = normalized.trim_end_matches('/');
    ensure!(!name.is_empty(), "Dalamud ZIP 路徑無效");
    let mut path = PathBuf::new();
    for part in name.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        let reserved = matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem[3..].chars().count() == 1
            && stem[3..]
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³'));
        ensure!(
            !part.is_empty() && !reserved && !part.ends_with(['.', ' ']) &&
                !part.chars().any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*')),
            "Dalamud 套件內含不安全的路徑"
        );
        path.push(part);
    }
    Ok(path)
}

fn checked_path(base: &Path, relative: &Path) -> Result<PathBuf> {
    let mut current = base.to_path_buf();
    check_not_link(&current)?;
    for part in relative.components() {
        let std::path::Component::Normal(name) = part else {
            bail!("Dalamud 目標路徑無效")
        };
        current.push(name);
        check_not_link(&current)?;
    }
    Ok(current)
}

fn check_not_link(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            ensure!(
                !metadata.file_type().is_symlink(),
                "Dalamud 目標含有符號連結"
            );
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                ensure!(
                    metadata.file_attributes() & 0x400 == 0,
                    "Dalamud 目標含有重新解析點"
                );
            }
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn extract(file: &Path, output: &Path, cancelled: &AtomicBool) -> Result<()> {
    let mut archive = ZipArchive::new(File::open(file)?).context("無法讀取 Dalamud ZIP")?;
    let mut total = 0_u64;
    let mut paths = HashSet::new();
    for index in 0..archive.len() {
        check_cancelled(cancelled)?;
        let mut entry = archive.by_index(index)?;
        let name = relative_path(entry.name())?;
        let mode = entry.unix_mode().unwrap_or(0) & 0o170000;
        ensure!(
            mode == 0 || mode == 0o100000 || mode == 0o040000,
            "Dalamud ZIP 包含不支援的檔案類型"
        );
        ensure!(
            paths.insert(name.to_string_lossy().to_lowercase()),
            "Dalamud ZIP 路徑重複"
        );
        total = total
            .checked_add(entry.size())
            .context("Dalamud ZIP 大小無效")?;
        ensure!(total <= MAX_ARCHIVE_SIZE, "Dalamud ZIP 解壓後超出大小限制");

        let path = checked_path(output, &name)?;
        if entry.is_dir() {
            fs::create_dir_all(path)?;
        } else {
            fs::create_dir_all(path.parent().context("Dalamud ZIP 路徑無效")?)?;
            let mut out = File::create(path)?;
            let expected = entry.size();
            let mut copied = 0;
            let mut buffer = [0; 65_536];
            loop {
                check_cancelled(cancelled)?;
                let size = entry.read(&mut buffer)?;
                if size == 0 {
                    break;
                }
                copied += size as u64;
                ensure!(copied <= expected, "Dalamud ZIP 解壓大小不符");
                out.write_all(&buffer[..size])?;
            }
            ensure!(copied == expected, "Dalamud ZIP 解壓大小不符");
            out.sync_all()?;
        }
    }
    Ok(())
}

fn copy_tree(source: &Path, destination: &Path, cancelled: &AtomicBool) -> Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        check_cancelled(cancelled)?;
        let entry = entry?;
        let target = destination.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&entry.path(), &target, cancelled)?;
        } else {
            ensure!(kind.is_file(), "Dalamud 資源目錄包含不支援的檔案類型");
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn replace_directory(source: &Path, destination: &Path) -> Result<()> {
    check_not_link(destination)?;
    let parent = destination.parent().context("Dalamud 安裝路徑無效")?;
    let backup = TempDir::new_in(parent)?;
    let old = backup.path().join("previous");
    let exists = destination.exists();
    if exists {
        ensure!(destination.is_dir(), "Dalamud 目標不是目錄");
        fs::rename(destination, &old)?;
    }
    if let Err(error) = fs::rename(source, destination) {
        if exists && let Err(restore) = fs::rename(&old, destination) {
            let path = backup.keep();
            bail!(
                "安裝資料夾替換失敗：{error}。無法還原：{restore}。備份仍在 {}",
                path.display()
            );
        }
        return Err(error).context("Dalamud 安裝資料夾替換失敗");
    }
    Ok(())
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

    #[test]
    fn release_manifest_checks_runtime_and_digest_target() {
        let id = "13.0.0.16-tc.2";
        let archive = format!("dalamud-{id}.zip");
        let tag = format!("v{id}");
        let release = Release {
            draft: false,
            prerelease: false,
            tag_name: tag.clone(),
            name: None,
            published_at: None,
            assets: vec![ReleaseAsset {
                name: archive.clone(),
                browser_download_url: "https://example.com/package.zip".into(),
            }],
        };
        let manifest = || ReleaseInfo {
            id: id.into(),
            upstream_version: "13.0.0.16".into(),
            game_version: "2026.01.01.0000.0000".into(),
            release_tag: tag.clone(),
            runtime_requirements: json!({
                "Dalamud.Injector.runtimeconfig.json": {"framework": {"name": "Microsoft.NETCore.App", "version": "9.0.3"}},
                "Dalamud.runtimeconfig.json": {"frameworks": [
                    {"name": "Microsoft.NETCore.App", "version": "9.0.3"},
                    {"name": "Microsoft.WindowsDesktop.App", "version": "9.0.3"}
                ]}
            }),
        };
        let good = format!("{}  {archive}\n", "a".repeat(64));
        let remote = parse_release(&release, manifest(), &good).unwrap();
        assert_eq!(remote.runtime_version, "9.0.3");
        assert_eq!(remote.version, id);
        let wrong = format!("{}  unrelated.zip", "a".repeat(64));
        assert!(parse_release(&release, manifest(), &wrong).is_err());
    }

    #[test]
    fn bad_zip_leaves_existing_installation_untouched() {
        let root = tempfile::tempdir().unwrap();
        let original = root.path().join("release");
        fs::create_dir(&original).unwrap();
        fs::write(original.join("version.json"), "old").unwrap();
        let archive = root.path().join("invalid.zip");
        let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
        zip.start_file("../escape", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"invalid").unwrap();
        zip.finish().unwrap();

        assert!(
            extract(
                &archive,
                &root.path().join("staging"),
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert!(!root.path().join("escape").exists());
        assert_eq!(
            fs::read_to_string(original.join("version.json")).unwrap(),
            "old"
        );
        let missing = root.path().join("nonexistent");
        assert!(replace_directory(&missing, &original).is_err());
        assert_eq!(
            fs::read_to_string(original.join("version.json")).unwrap(),
            "old"
        );
    }

    #[test]
    fn rejects_paths_with_windows_reparse_or_escape_names() {
        for name in [
            "../outside",
            "a\\..\\x",
            "/root",
            "C:\\file",
            "a/NUL.dat",
            "a/file:stream",
            "file.",
        ] {
            assert!(relative_path(name).is_err(), "{name}");
        }
        assert_eq!(
            relative_path("UIRes\\logo.png").unwrap(),
            PathBuf::from("UIRes/logo.png")
        );
    }
}
