use anyhow::{Result, bail};
use reqwest::blocking::Client;
use serde_json::Value;
use std::{fmt, path::Path, sync::atomic::AtomicBool};

#[cfg(any(target_os = "macos", target_os = "linux"))]
use {
    anyhow::{Context, ensure},
    serde_json::json,
    std::{
        fs::{self, File},
        io::{Read, Write},
        path::PathBuf,
        process::{Command, Stdio},
        sync::{Mutex, atomic::Ordering},
        thread,
        time::{Duration, Instant},
    },
};

#[cfg(target_os = "linux")]
use super::linux::environment as proton;
#[cfg(target_os = "macos")]
use super::macos::environment::{
    WineRuntime, configure_initial_registry, ensure_d3dcompiler_link, gstreamer_warmup,
    install_resources, install_runtime, mac_prefix_ready,
};

#[derive(Debug)]
pub struct EnvironmentError {
    pub code: &'static str,
    pub key: &'static str,
}

impl fmt::Display for EnvironmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key)
    }
}

impl std::error::Error for EnvironmentError {}

pub fn rosetta_available() -> bool {
    !cfg!(all(target_os = "macos", target_arch = "aarch64"))
        || Path::new("/Library/Apple/System/Library/Receipts/com.apple.pkg.RosettaUpdateAuto.plist")
            .is_file()
}

pub fn install_rosetta() -> Result<Value> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        static INSTALL: Mutex<()> = Mutex::new(());
        let _lock = INSTALL.try_lock().map_err(|_| EnvironmentError {
            code: "INSTALL_IN_PROGRESS",
            key: "rosetta.install_in_progress",
        })?;
        if !rosetta_available() {
            if run_command(
                Command::new("/usr/sbin/softwareupdate")
                    .args(["--install-rosetta", "--agree-to-license"]),
                &AtomicBool::new(false),
                Duration::from_secs(15 * 60),
            )
            .is_err()
                || !rosetta_available()
            {
                return Err(EnvironmentError {
                    code: "INSTALL_FAILED",
                    key: "rosetta.install_failed",
                }
                .into());
            }
        }
        Ok(json!("installed"))
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    bail!("只有 Apple Silicon 的 macOS 需要 Rosetta。")
}

pub fn initialize(
    client: &Client,
    data_dir: &Path,
    config: &Value,
    cancelled: &AtomicBool,
    emit: &mut dyn FnMut(&str, Value),
) -> Result<&'static str> {
    let completion_key;
    #[cfg(windows)]
    let _ = (client, data_dir, config, cancelled, emit);

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        static INITIALIZE: Mutex<()> = Mutex::new(());
        let _lock = INITIALIZE.try_lock().map_err(|_| EnvironmentError {
            code: "INIT_IN_PROGRESS",
            key: "error.init_failed",
        })?;
        let data_dir = super::effective_path(data_dir, config)?;
        check_cancelled(cancelled)?;
        let prefix = data_dir.join("wineprefix");
        #[cfg(target_os = "macos")]
        {
            progress(emit, "checking", "progress.checking_wine", 5.0);
            let runtime = WineRuntime::selected(config);
            runtime.check_host()?;
            let wine = data_dir.join("wine");
            let runtime_changed = !runtime.is_installed(&wine);
            let needs_boot = runtime_changed || !runtime.has_marker(&prefix);
            let needs_setup = needs_boot || !mac_prefix_ready(&prefix);
            if needs_boot
                && prefix.is_dir()
                && wine.join("bin/wineserver").is_file()
                && (rosetta_available() || wine.join("lib/wine/aarch64-unix/ntdll.so").is_file())
            {
                wait_for_wineserver(&wine, &prefix, cancelled)
                    .context("請先關閉遊戲和 Wine 工具，再切換 Wine 版本。")?;
            }
            if runtime_changed {
                let installed = install_runtime(client, &data_dir, &runtime, cancelled, emit);
                check_cancelled(cancelled)?;
                installed.context(EnvironmentError {
                    code: "WINE_DOWNLOAD_FAILED",
                    key: "error.wine_download_failed",
                })?;
            }
            if needs_setup {
                progress(emit, "init_prefix", "progress.init_wine_prefix", 90.0);
                if needs_boot || !prefix.join("drive_c").is_dir() {
                    initialize_prefix(&data_dir, &prefix, config, cancelled)?;
                }
                // Wineboot can exit before wineserver saves the registry files.
                wait_for_wineserver(&wine, &prefix, cancelled)
                    .context("等待 Wine 儲存登錄檔失敗。")?;
                configure_initial_registry(&prefix)?;
                install_resources(client, &prefix, cancelled, emit)?;
                if let Err(error) = ensure_d3dcompiler_link(&data_dir, &prefix, &runtime) {
                    eprintln!("無法建立 d3dcompiler_47.dll 連結：{error}");
                }
            }
            check_cancelled(cancelled)?;
            apply_settings(&data_dir, config)?;
            if let Some(mut warmup) = gstreamer_warmup(&data_dir, &prefix, config) {
                if needs_setup {
                    progress(
                        emit,
                        "warming_up_gstreamer",
                        "progress.warming_up_gstreamer",
                        98.0,
                    );
                    let _ = run_command(&mut warmup, cancelled, Duration::from_secs(30));
                    check_cancelled(cancelled)?;
                } else {
                    thread::spawn(move || {
                        let _ = run_command(
                            &mut warmup,
                            &AtomicBool::new(false),
                            Duration::from_secs(30),
                        );
                    });
                }
            }
            if needs_boot {
                runtime.mark(&prefix)?;
            }
            completion_key = if needs_setup {
                "progress.environment_ready"
            } else {
                "progress.already_initialized"
            };
        }
        #[cfg(target_os = "linux")]
        {
            progress(emit, "checking", "progress.checking_proton", 5.0);
            let installed = proton::install_runtime(client, &data_dir, cancelled, emit);
            check_cancelled(cancelled)?;
            let changed = installed.context("GE-Proton 下載或安裝失敗。")?;
            let needs_boot = changed || !proton::prefix_ready(&prefix);
            if needs_boot {
                progress(emit, "init_prefix", "progress.init_proton_prefix", 90.0);
                initialize_prefix(&data_dir, &prefix, config, cancelled)?;
            }
            progress(emit, "resources", "progress.proton_resources", 96.0);
            proton::install_resources(&data_dir, &prefix, cancelled)?;
            check_cancelled(cancelled)?;
            if needs_boot {
                proton::mark_prefix(&prefix)?;
            }
            completion_key = if needs_boot {
                "progress.environment_ready"
            } else {
                "progress.proton_initialized"
            };
        }
    }

    #[cfg(windows)]
    {
        completion_key = "progress.environment_ready";
    }
    Ok(completion_key)
}

#[cfg(target_os = "macos")]
fn wait_for_wineserver(wine: &Path, prefix: &Path, cancelled: &AtomicBool) -> Result<()> {
    run_command(
        Command::new(wine.join("bin/wineserver"))
            .arg("-w")
            .env("WINEPREFIX", prefix),
        cancelled,
        Duration::from_secs(30),
    )
}

#[cfg(target_os = "linux")]
pub fn ensure_wine_ready(data_dir: &Path, config: &Value) -> Result<()> {
    let root = super::effective_path(data_dir, config)?;
    ensure!(
        proton::installed(&root) && proton::prefix_ready(&root.join("wineprefix")),
        "GE-Proton 環境尚未準備完成。"
    );
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn ensure_wine_ready(data_dir: &Path, config: &Value) -> Result<()> {
    let root = super::effective_path(data_dir, config)?;
    let runtime = WineRuntime::selected(config);
    ensure!(
        runtime.is_installed(&root.join("wine")) && runtime.has_marker(&root.join("wineprefix")),
        "選取的 Wine 版本尚未準備好。請等候準備完成，或在 Wine 設定重新套用。"
    );
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn progress(emit: &mut dyn FnMut(&str, Value), stage: &str, key: &str, percent: f64) {
    emit(
        "progress",
        json!({"stage":stage, "messageKey":key, "percentage":percent}),
    );
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn with_archive(
    client: &Client,
    root: &Path,
    url: &str,
    name: &str,
    cancelled: &AtomicBool,
    emit: &mut dyn FnMut(&str, Value),
    publish: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    fs::create_dir_all(root)?;
    let staging = tempfile::tempdir_in(root)?;
    let archive = staging.path().join("archive");
    let tree = staging.path().join("extracted");
    fs::create_dir(&tree)?;
    let mut response = client
        .get(url)
        .header("User-Agent", "XIVTheCalamity/1.0")
        .timeout(Duration::from_secs(30 * 60))
        .send()?
        .error_for_status()?;
    ensure!(
        response.url().scheme() == "https",
        "相容層下載使用了非 HTTPS 網址。"
    );
    let total = response.content_length();
    let mut file = File::create(&archive)?;
    let mut buf = vec![0u8; 128 * 1024];
    let mut size = 0u64;
    let start = Instant::now();
    let mut last = None;
    loop {
        check_cancelled(cancelled)?;
        let count = response.read(&mut buf)?;
        if count == 0 {
            break;
        }
        file.write_all(&buf[..count])?;
        size += count as u64;
        if last.is_none_or(|last: Instant| last.elapsed() >= Duration::from_millis(250)) {
            const MB: f64 = 1024.0 * 1024.0;
            emit(
                "progress",
                json!({
                    "stage":"downloading", "messageKey":"progress.downloading_wine",
                    "currentFile":name, "downloadedMB":size as f64/MB,
                    "totalMB":total.map(|n| n as f64/MB),
                    "downloadSpeedMBps":size as f64/MB/start.elapsed().as_secs_f64().max(0.001),
                    "percentage":total.filter(|n| *n > 0).map_or(5.0, |n| 5.0 + 60.0 * size as f64 / n as f64)
                }),
            );
            last = Some(Instant::now());
        }
    }
    ensure!(
        size > 0 && total.is_none_or(|total| total == size),
        "相容層下載長度不符。"
    );
    file.sync_all()?;
    drop(file);
    progress(emit, "extracting", "progress.extracting_wine", 70.0);
    run_command(
        Command::new("/usr/bin/tar")
            .args(["--no-same-owner", "--no-same-permissions", "-xf"])
            .arg(archive)
            .arg("-C")
            .arg(&tree),
        cancelled,
        Duration::from_secs(15 * 60),
    )?;
    check_cancelled(cancelled)?;
    progress(emit, "installing", "progress.installing_wine", 85.0);
    publish(&tree)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn find_runtime(
    tree: &Path,
    name: &str,
    has_executable: impl Fn(&Path) -> bool,
) -> Result<PathBuf> {
    let preferred = tree.join(name);
    let valid = |path: &Path| {
        fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
            && has_executable(path)
    };
    if valid(&preferred) {
        return Ok(preferred);
    }
    for candidate in fs::read_dir(tree)? {
        let candidate = candidate?.path();
        if valid(&candidate) {
            return Ok(candidate);
        }
    }
    bail!("解壓縮後找不到相容層執行檔。")
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn install_staged(source: &Path, destination: &Path) -> Result<()> {
    let parent = destination.parent().context("找不到相容層安裝目錄。")?;
    fs::create_dir_all(parent)?;
    let backup = tempfile::tempdir_in(parent)?;
    let previous = backup.path().join("previous");
    let exists = match fs::symlink_metadata(destination) {
        Ok(_) => {
            fs::rename(destination, &previous)?;
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
    };
    if let Err(error) = fs::rename(source, destination) {
        if exists && let Err(restore) = fs::rename(&previous, destination) {
            let saved = backup.keep();
            bail!(
                "無法還原上一版相容層，原資料位於 {}。{restore}",
                saved.display()
            );
        }
        return Err(error.into());
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn check_cancelled(cancelled: &AtomicBool) -> Result<()> {
    ensure!(!cancelled.load(Ordering::Relaxed), "作業已取消。");
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn run_command(command: &mut Command, cancelled: &AtomicBool, timeout: Duration) -> Result<()> {
    check_cancelled(cancelled)?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "相容層工具執行失敗（{status}）。");
            return Ok(());
        }
        let cancelled = cancelled.load(Ordering::Relaxed);
        if cancelled || start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            if cancelled {
                bail!("作業已取消。");
            }
            bail!("相容層工具執行逾時。");
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn wine_command(
    data_dir: &Path,
    config: &Value,
    tool: &Path,
    args: Vec<std::ffi::OsString>,
) -> Result<Command> {
    #[cfg(target_os = "linux")]
    let unwrapped = if let Some(proton) = config["protonGe"].as_object() {
        let mut modified = config.clone();
        let mut proton = proton.clone();
        proton.insert("launchOptions".into(), json!("%command%"));
        modified["protonGe"] = Value::Object(proton);
        modified
    } else {
        config.clone()
    };
    #[cfg(target_os = "linux")]
    let config = &unwrapped;

    let root = super::effective_path(data_dir, config)?;
    let prefix = root.join("wineprefix");
    super::build(&root, config, tool, &prefix, args)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn initialize_prefix(
    data_dir: &Path,
    prefix: &Path,
    config: &Value,
    cancelled: &AtomicBool,
) -> Result<()> {
    fs::create_dir_all(prefix)?;
    run_command(
        &mut wine_command(data_dir, config, Path::new("wineboot"), vec!["-u".into()])?,
        cancelled,
        Duration::from_secs(10 * 60),
    )?;
    ensure!(
        prefix.join("drive_c").is_dir(),
        "相容層未建立 Windows 目錄。"
    );
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn resource(path: &Path) -> Result<Option<PathBuf>> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().context("找不到執行檔所在的目錄。")?;
    let bundled = [
        dir.join("../Resources").join(path),
        dir.join("../Resources/resources").join(path),
        dir.join("../resources").join(path),
        dir.join("resources").join(path),
    ];
    Ok(bundled
        .into_iter()
        .chain(
            dir.ancestors()
                .map(|dir| dir.join("shared/resources").join(path)),
        )
        .find(|candidate| candidate.is_file()))
}

pub fn apply_settings(data_dir: &Path, config: &Value) -> Result<Value> {
    #[cfg(target_os = "macos")]
    return super::macos::environment::apply_settings(data_dir, config);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (data_dir, config);
        bail!("只有 macOS 版提供 Wine 登錄設定。");
    }
}

pub fn launch_tool(data_dir: &Path, config: &Value, tool: &str) -> Result<Value> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let executable = match tool {
            "winecfg" => "winecfg.exe",
            "regedit" => "regedit.exe",
            "wineconsole" => "wineconsole.exe",
            "cmd" => "cmd.exe",
            "notepad" => "notepad.exe",
            "explorer" => "explorer.exe",
            _ => bail!("尚未支援此 Wine 工具。"),
        };
        let path = format!(r"C:\windows\system32\{executable}");
        let prefix = super::effective_path(data_dir, config)?.join("wineprefix");
        ensure!(
            prefix.join("drive_c").is_dir(),
            "尚未初始化 Wine 相容層目錄。"
        );
        let mut process = wine_command(data_dir, config, Path::new(&path), vec![])?.spawn()?;
        let id = process.id();
        thread::spawn(move || {
            let _ = process.wait();
        });
        Ok(json!({"success":true,"message":"Wine 工具已啟動。","processId":id}))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (data_dir, config, tool);
        bail!("此平台不提供 Wine 工具。");
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests {
    use super::*;

    #[test]
    fn publish_replaces_previous_runtime() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("wine");
        let new = root.path().join("staged");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("version"), "old").unwrap();
        fs::create_dir(&new).unwrap();
        fs::write(new.join("version"), "new").unwrap();
        install_staged(&new, &old).unwrap();
        assert_eq!(fs::read_to_string(old.join("version")).unwrap(), "new");
        assert!(install_staged(&new, &old).is_err());
        assert_eq!(fs::read_to_string(old.join("version")).unwrap(), "new");
    }
}
