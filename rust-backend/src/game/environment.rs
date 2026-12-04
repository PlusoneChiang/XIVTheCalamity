use anyhow::{Result, bail};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::{fmt, path::Path, sync::atomic::AtomicBool};

#[cfg(any(target_os = "macos", target_os = "linux"))]
use {
    anyhow::{Context, ensure},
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
) -> Result<()> {
    let completion_key;
    #[cfg(windows)]
    let _ = (client, data_dir, config, cancelled);

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        static INITIALIZE: Mutex<()> = Mutex::new(());
        let _lock = INITIALIZE.try_lock().map_err(|_| EnvironmentError {
            code: "INIT_IN_PROGRESS",
            key: "error.init_failed",
        })?;
        let data_dir = super::effective_path(data_dir, config)?;
        check_cancelled(cancelled)?;
        if !rosetta_available() {
            return Err(EnvironmentError {
                code: "ROSETTA_REQUIRED",
                key: "error.rosetta_required",
            }
            .into());
        }
        progress(emit, "checking", "progress.checking_wine", 5.0);
        let installed = install_runtime(client, &data_dir, cancelled, emit);
        check_cancelled(cancelled)?;
        let runtime_changed = installed.context(EnvironmentError {
            code: "WINE_DOWNLOAD_FAILED",
            key: "error.wine_download_failed",
        })?;

        let prefix = data_dir.join("wineprefix");
        #[cfg(target_os = "macos")]
        {
            let needs_setup = runtime_changed || !mac_prefix_ready(&prefix);
            if needs_setup {
                progress(emit, "init_prefix", "progress.init_wine_prefix", 90.0);
                if runtime_changed || !prefix.join("drive_c").is_dir() {
                    initialize_prefix(&data_dir, &prefix, config, cancelled)?;
                }
                configure_initial_registry(&prefix)?;
                install_resources(&data_dir, &prefix, cancelled)?;
                if let Err(error) = ensure_d3dcompiler_link(&data_dir, &prefix) {
                    eprintln!("無法建立 d3dcompiler_47.dll 連結：{error}");
                }
            }
            check_cancelled(cancelled)?;
            apply_settings(&data_dir, config)?;
            if let Some(mut warmup) = gstreamer_warmup(&data_dir, &prefix, config) {
                if needs_setup {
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
            completion_key = if needs_setup {
                "progress.environment_ready"
            } else {
                "progress.already_initialized"
            };
        }
        #[cfg(target_os = "linux")]
        {
            if runtime_changed
                || !prefix.join("drive_c").is_dir()
                || !prefix.join("user.reg").is_file()
                || !prefix.join("system.reg").is_file()
            {
                progress(emit, "init_prefix", "progress.init_wine_prefix", 90.0);
                initialize_prefix(&data_dir, &prefix, config, cancelled)?;
            }
            install_resources(&data_dir, &prefix, cancelled)?;
            completion_key = "progress.environment_ready";
        }
    }

    #[cfg(windows)]
    {
        completion_key = "progress.environment_ready";
    }
    emit(
        "complete",
        json!({"stage":"complete","messageKey":completion_key,"percentage":100,"isComplete":true}),
    );
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn progress(emit: &mut dyn FnMut(&str, Value), stage: &str, key: &str, percent: f64) {
    emit(
        "progress",
        json!({"stage":stage, "messageKey":key, "percentage":percent}),
    );
}

#[cfg(target_os = "macos")]
fn install_runtime(
    client: &Client,
    data_dir: &Path,
    cancelled: &AtomicBool,
    emit: &mut dyn FnMut(&str, Value),
) -> Result<bool> {
    const VERSION: &str = "v2026.09.16";
    let current = data_dir.join("wine");
    if current.join("bin/wine").is_file()
        && fs::read_to_string(current.join(".wine-version")).is_ok_and(|s| s.trim() == VERSION)
    {
        return Ok(false);
    }

    let name = format!("wine-macos-x86_64-{VERSION}.tar.xz");
    let url = format!("https://github.com/PlusoneChiang/winecx/releases/download/{VERSION}/{name}");
    with_archive(client, data_dir, &url, &name, cancelled, emit, |tree| {
        let wine = find_runtime(tree, "wine", |path| path.join("bin/wine").is_file())?;
        fs::write(wine.join(".wine-version"), VERSION)?;
        install_staged(&wine, &current)
    })
    .map(|()| true)
}

#[cfg(target_os = "linux")]
fn install_runtime(
    client: &Client,
    data_dir: &Path,
    cancelled: &AtomicBool,
    emit: &mut dyn FnMut(&str, Value),
) -> Result<bool> {
    const PROTON: &str = "GE-Proton11-7";
    let root = data_dir.join("proton");
    let version_path = root.join("version.txt");
    let current = root.join("current");
    let has_proton = |path: &Path| {
        path.join("files/bin/wine64").is_file() || path.join("files/bin/wine").is_file()
    };
    let proton_changed = !has_proton(&current)
        || !fs::read_to_string(&version_path).is_ok_and(|s| s.trim() == PROTON);
    if proton_changed {
        let metadata = format!(
            "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases/tags/{PROTON}"
        );
        let (tag, name, url) = find_asset(client, &metadata, |name| {
            name.ends_with(".tar.gz") && !name.contains("aarch64")
        })?;
        ensure!(tag == PROTON, "GE-Proton 版本與預期不符。");
        with_archive(client, data_dir, &url, &name, cancelled, emit, |tree| {
            let proton = find_runtime(tree, &tag, has_proton)?;
            install_staged(&proton, &current)
        })?;
        fs::write(version_path, tag)?;
    }

    let umu = data_dir.join("umu");
    if !umu.join("umu-run").is_file() {
        let result = (|| -> Result<()> {
            let (tag, name, url) = find_asset(
                client,
                "https://api.github.com/repos/Open-Wine-Components/umu-launcher/releases/latest",
                |name| name.contains("zipapp") && name.ends_with(".tar"),
            )?;
            with_archive(client, data_dir, &url, &name, cancelled, emit, |tree| {
                let package = find_runtime(tree, "umu", |path| path.join("umu-run").is_file())?;
                fs::write(package.join("version.txt"), tag)?;
                install_staged(&package, &umu)
            })
        })();
        check_cancelled(cancelled)?;
        if let Err(error) = result {
            // C# 版在 UMU 不可用時也會回退到直接執行 Proton Wine。
            eprintln!("無法安裝 UMU，將使用 Proton Wine。{error}");
        }
    }
    Ok(proton_changed)
}

#[cfg(target_os = "linux")]
fn find_asset(
    client: &Client,
    metadata: &str,
    accept: impl Fn(&str) -> bool,
) -> Result<(String, String, String)> {
    let release: Value = client
        .get(metadata)
        .header("User-Agent", "XIVTheCalamity/1.0")
        .timeout(Duration::from_secs(30))
        .send()?
        .error_for_status()?
        .json()?;
    let tag = release["tag_name"].as_str().context("發行版本缺少標籤。")?;
    let assets = release["assets"]
        .as_array()
        .context("發行版本缺少下載項目。")?;
    for asset in assets {
        let Some(name) = asset["name"].as_str().filter(|name| accept(name)) else {
            continue;
        };
        let url = asset["browser_download_url"]
            .as_str()
            .context("缺少下載網址。")?;
        let url = reqwest::Url::parse(url)?;
        ensure!(
            url.scheme() == "https" && url.host_str() == Some("github.com"),
            "發行檔案網址無效。"
        );
        return Ok((tag.to_owned(), name.to_owned(), url.to_string()));
    }
    bail!("找不到指定版本的發行檔案。")
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn with_archive(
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
fn find_runtime(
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
fn install_staged(source: &Path, destination: &Path) -> Result<()> {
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
fn check_cancelled(cancelled: &AtomicBool) -> Result<()> {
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
    super::platform::build(&root, config, tool, &prefix, args)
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

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn resource(path: &Path) -> Result<Option<PathBuf>> {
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

#[cfg(target_os = "linux")]
fn install_resources(data_dir: &Path, prefix: &Path, cancelled: &AtomicBool) -> Result<()> {
    check_cancelled(cancelled)?;
    let system = prefix.join("drive_c/windows/system32");
    let proton = data_dir.join("proton/current/files");
    let dirs = [
        "lib/vkd3d/x86_64-windows",
        "lib64/vkd3d/x86_64-windows",
        "share/default_pfx/drive_c/windows/system32",
        "lib/wine/icu/x86_64-windows",
    ];
    fs::create_dir_all(&system)?;
    fs::create_dir_all(prefix.join("dxvk_cache"))?;
    for dll in [
        "libvkd3d-1.dll",
        "libvkd3d-shader-1.dll",
        "icuuc68.dll",
        "icuin68.dll",
        "icudt68.dll",
    ] {
        if let Some(source) = dirs
            .iter()
            .map(|dir| proton.join(dir).join(dll))
            .find(|file| file.is_file())
        {
            // Proton 可能已在 prefix 建立同名連結；以暫存檔取代，避免覆寫連結目標。
            let mut replacement = tempfile::NamedTempFile::new_in(&system)?;
            std::io::copy(&mut File::open(source)?, &mut replacement)?;
            replacement.as_file().sync_all()?;
            replacement.persist(system.join(dll))?;
        }
    }
    let dxvk = prefix.join("dxvk.conf");
    if !dxvk.is_file() {
        if let Some(source) = resource(Path::new("dxvk/dxvk.conf"))? {
            fs::copy(source, dxvk)?;
        } else {
            File::create(dxvk)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
const PREFIX_FONTS: [&str; 2] = ["NotoSansTC-Regular.ttf", "NotoSansSC-Regular.ttf"];

#[cfg(target_os = "macos")]
fn mac_prefix_ready(prefix: &Path) -> bool {
    let windows = prefix.join("drive_c/windows");
    let system = windows.join("system32");
    prefix.join("drive_c").is_dir()
        && PREFIX_FONTS
            .iter()
            .all(|font| windows.join("Fonts").join(font).is_file())
        && fs::read_to_string(prefix.join("user.reg")).is_ok_and(|registry| {
            registry.contains("DllOverrides") && registry.contains("winegstreamer")
        })
        && ["dxgi.dll", "d3dcompiler_47.dll"]
            .iter()
            .all(|dll| system.join(dll).is_file())
        && fs::metadata(system.join("d3d11.dll"))
            .is_ok_and(|file| file.is_file() && file.len() >= 2_000_000)
}

#[cfg(target_os = "macos")]
fn ensure_d3dcompiler_link(data_dir: &Path, prefix: &Path) -> Result<()> {
    let system = prefix.join("drive_c/windows/system32");
    let target = system.join("d3dcompiler_47.dll");
    if target.exists() {
        return Ok(());
    }
    let source =
        super::platform::wine_root(data_dir).join("lib/wine/x86_64-windows/d3dcompiler_47.dll");
    ensure!(source.is_file(), "找不到 Wine 內建的 d3dcompiler_47.dll。");
    fs::create_dir_all(system)?;
    if fs::symlink_metadata(&target).is_ok_and(|entry| entry.file_type().is_symlink()) {
        fs::remove_file(&target)?;
    }
    std::os::unix::fs::symlink(source, target)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn install_resources(_data_dir: &Path, prefix: &Path, cancelled: &AtomicBool) -> Result<()> {
    check_cancelled(cancelled)?;
    let fonts = prefix.join("drive_c/windows/Fonts");
    fs::create_dir_all(&fonts)?;
    let mut missing = Vec::new();
    for font in PREFIX_FONTS {
        let destination = fonts.join(font);
        if !destination.is_file() {
            let source = resource(&Path::new("fonts").join(font))?
                .with_context(|| format!("找不到相容層字型 {font}。"))?;
            missing.push((source, destination));
        }
    }
    if !missing.is_empty() {
        let _guard = WINE_REGISTRY.lock().unwrap();
        edit_registry(&prefix.join("user.reg"), |original| {
            update_registry_section(
                original,
                r"Software\\Wine\\Fonts\\Replacements",
                &[
                    "MS Shell Dlg",
                    "MS Shell Dlg 2",
                    "MS Sans Serif",
                    "Microsoft Sans Serif",
                    "Tahoma",
                    "Segoe UI",
                    "Arial",
                    "Courier New",
                ]
                .map(|font| (font, "Noto Sans TC")),
                true,
            )
        })?;
        edit_registry(&prefix.join("system.reg"), |original| {
            let registry = update_registry_section(
                original,
                r"Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts",
                &[
                    ("Noto Sans TC (TrueType)", PREFIX_FONTS[0]),
                    ("Noto Sans SC (TrueType)", PREFIX_FONTS[1]),
                ],
                true,
            )?;
            let registry = update_registry_section(
                &registry,
                r"Software\\Microsoft\\Windows NT\\CurrentVersion\\FontLink\\SystemLink",
                &[
                    "Tahoma",
                    "Microsoft Sans Serif",
                    "MS Sans Serif",
                    "Lucida Sans Unicode",
                    "Arial",
                ]
                .map(|font| {
                    (
                        font,
                        r"NotoSansTC-Regular.ttf,Noto Sans TC\nNotoSansSC-Regular.ttf,Noto Sans SC",
                    )
                }),
                true,
            )?;
            update_registry_section(
                &registry,
                r"System\\CurrentControlSet\\Control\\Nls\\Language",
                &[("InstallLanguage", "0404"), ("Default", "0404")],
                true,
            )
        })?;
        use std::os::unix::fs::PermissionsExt;
        for (source, destination) in missing {
            let mut staged = tempfile::NamedTempFile::new_in(&fonts)?;
            std::io::copy(&mut File::open(source)?, &mut staged)?;
            staged
                .as_file()
                .set_permissions(fs::Permissions::from_mode(0o644))?;
            if let Err(error) = staged.persist_noclobber(destination)
                && error.error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(error.into());
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn configure_initial_registry(prefix: &Path) -> Result<()> {
    let _guard = WINE_REGISTRY.lock().unwrap();
    let path = prefix.join("user.reg");
    match File::create_new(&path) {
        Ok(mut file) => file.write_all(b"WINE REGISTRY Version 2\n")?,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    edit_registry(&path, |original| {
        let registry = update_registry_section(
            original,
            r"Control Panel\\International",
            &[
                ("Locale", "00000404"),
                ("LocaleName", "zh-TW"),
                ("sLanguage", "CHT"),
                ("sCountry", "Taiwan"),
            ],
            true,
        )?;
        let registry = update_registry_section(
            &registry,
            r"Software\\Wine\\DllOverrides",
            &[
                ("winegstreamer", "native,builtin"),
                ("mfplat", "native,builtin"),
                ("mf", "native,builtin"),
                ("mfreadwrite", "native,builtin"),
            ],
            false,
        )?;
        update_registry_section(
            &registry,
            r"Software\\Wine\\MediaFoundation",
            &[("DisableGstByteStreamHandler", "0")],
            true,
        )
    })
}

#[cfg(target_os = "macos")]
fn gstreamer_warmup(data: &Path, prefix: &Path, config: &Value) -> Option<Command> {
    let executable = super::platform::wine_root(data).join("bin/gst-inspect-1.0");
    if !executable.is_file() {
        return None;
    }
    let wine = super::platform::build(data, config, Path::new("wineboot"), prefix, vec![]).ok()?;
    let mut warmup = Command::new(executable);
    for (name, value) in wine.get_envs() {
        if let Some(value) = value {
            warmup.env(name, value);
        }
    }
    warmup.arg("avdec_wmv3").env("GST_DEBUG", "0");
    Some(warmup)
}

#[cfg(target_os = "macos")]
static WINE_REGISTRY: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
fn mac_driver_values(config: &Value) -> [(&'static str, &'static str); 5] {
    [
        ("nativeResolution", "RetinaMode", false),
        ("leftOptionIsAlt", "LeftOptionIsAlt", true),
        ("rightOptionIsAlt", "RightOptionIsAlt", true),
        ("leftCommandIsCtrl", "LeftCommandIsCtrl", true),
        ("rightCommandIsCtrl", "RightCommandIsCtrl", true),
    ]
    .map(|(field, key, default)| {
        let enabled = config["wine"][field].as_bool().unwrap_or(default);
        (key, if enabled { "y" } else { "n" })
    })
}

#[cfg(target_os = "macos")]
fn update_mac_driver(registry: &str, config: &Value) -> Result<String> {
    update_registry_section(
        registry,
        r"Software\\Wine\\Mac Driver",
        &mac_driver_values(config),
        true,
    )
}

#[cfg(target_os = "macos")]
fn update_registry_section(
    registry: &str,
    section_name: &str,
    values: &[(&str, &str)],
    overwrite: bool,
) -> Result<String> {
    ensure!(
        registry.lines().next() == Some("WINE REGISTRY Version 2"),
        "Wine 使用者登錄檔格式無效。"
    );
    let newline = if registry.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut output = String::with_capacity(registry.len() + 180);
    let mut seen = false;
    let mut active = false;
    let mut continued = false;
    let mut written = vec![false; values.len()];
    let append_missing = |output: &mut String, written: &[bool]| {
        for (index, (key, value)) in values.iter().enumerate() {
            if !written[index] {
                if !output.ends_with('\n') {
                    output.push_str(newline);
                }
                output.push_str(&format!("\"{key}\"=\"{value}\"{newline}"));
            }
        }
    };
    for line in registry.split_inclusive('\n') {
        if let Some((section, _)) = line.strip_prefix('[').and_then(|line| line.split_once(']')) {
            if active && written.contains(&false) {
                append_missing(&mut output, &written);
                output.push_str(newline);
            }
            active = section.eq_ignore_ascii_case(section_name);
            ensure!(!active || !seen, "Wine 登錄檔有重複的設定區段。");
            seen |= active;
            continued = false;
        } else if active {
            if continued {
                continued = line.trim_end().ends_with('\\');
                continue;
            }
            if let Some((name, _)) = line.split_once('=')
                && let Some(name) = name
                    .trim()
                    .strip_prefix('"')
                    .and_then(|name| name.strip_suffix('"'))
                && let Some(index) = values
                    .iter()
                    .position(|(key, _)| name.eq_ignore_ascii_case(key))
            {
                if !overwrite {
                    written[index] = true;
                    output.push_str(line);
                    continue;
                }
                if !written[index] {
                    let (key, value) = values[index];
                    output.push_str(&format!("\"{key}\"=\"{value}\"{newline}"));
                    written[index] = true;
                }
                continued = line.trim_end().ends_with('\\');
                continue;
            }
        }
        output.push_str(line);
    }
    if !seen {
        if !output.ends_with('\n') {
            output.push_str(newline);
        }
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        output.push_str(&format!("{newline}[{section_name}] {timestamp}{newline}"));
    }
    if active || !seen {
        append_missing(&mut output, &written);
    }
    Ok(output)
}

#[cfg(target_os = "macos")]
fn edit_registry(path: &Path, update: impl FnOnce(&str) -> Result<String>) -> Result<()> {
    let metadata = fs::symlink_metadata(path).context("找不到 Wine 登錄檔。")?;
    ensure!(metadata.is_file(), "Wine 登錄檔必須是一般檔案。");
    let original = fs::read_to_string(path)?;
    let updated = update(&original)?;
    if updated != original {
        let mut staged =
            tempfile::NamedTempFile::new_in(path.parent().context("找不到 Wine Prefix。")?)?;
        staged.write_all(updated.as_bytes())?;
        staged.as_file().set_permissions(metadata.permissions())?;
        staged.as_file().sync_all()?;
        ensure!(
            fs::read(path)? == original.as_bytes(),
            "Wine 登錄檔已被其他程序修改，請重新套用設定。"
        );
        staged.persist(path)?;
    }
    Ok(())
}

pub fn apply_settings(data_dir: &Path, config: &Value) -> Result<Value> {
    #[cfg(target_os = "macos")]
    {
        let _guard = WINE_REGISTRY.lock().unwrap();
        let prefix = super::effective_path(data_dir, config)?.join("wineprefix");
        edit_registry(&prefix.join("user.reg"), |original| {
            update_mac_driver(original, config)
        })?;
        Ok(json!({"success":true,"message":"Wine 設定已套用。"}))
    }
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

    #[cfg(target_os = "macos")]
    #[test]
    fn configures_media_without_overwriting_existing_overrides() {
        let prefix = tempfile::tempdir().unwrap();
        let registry = prefix.path().join("user.reg");
        fs::write(&registry, "WINE REGISTRY Version 2\n\n[Software\\\\Wine\\\\DllOverrides] 1\n\"mfplat\"=\"builtin\"\n").unwrap();
        configure_initial_registry(prefix.path()).unwrap();
        let contents = fs::read_to_string(&registry).unwrap();
        assert!(contents.contains("\"mfplat\"=\"builtin\""));
        assert!(contents.contains("\"winegstreamer\"=\"native,builtin\""));
        assert!(contents.contains("\"DisableGstByteStreamHandler\"=\"0\""));
        configure_initial_registry(prefix.path()).unwrap();
        assert_eq!(fs::read_to_string(registry).unwrap(), contents);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_prefix_requires_fonts_media_overrides_and_dxmt() {
        let root = tempfile::tempdir().unwrap();
        let windows = root.path().join("drive_c/windows");
        let fonts = windows.join("Fonts");
        let system = windows.join("system32");
        fs::create_dir_all(&fonts).unwrap();
        fs::create_dir_all(&system).unwrap();
        assert!(!mac_prefix_ready(root.path()));
        for font in PREFIX_FONTS {
            File::create(fonts.join(font)).unwrap();
        }
        for dll in ["dxgi.dll", "d3dcompiler_47.dll"] {
            File::create(system.join(dll)).unwrap();
        }
        let registry = root.path().join("user.reg");
        fs::write(
            &registry,
            "[Software\\\\Wine\\\\DllOverrides]\n\"winegstreamer\"=\"native,builtin\"\n",
        )
        .unwrap();
        let dxmt = File::create(system.join("d3d11.dll")).unwrap();
        dxmt.set_len(1_999_999).unwrap();
        assert!(!mac_prefix_ready(root.path()));
        dxmt.set_len(2_000_000).unwrap();
        assert!(mac_prefix_ready(root.path()));
        fs::write(registry, "WINE REGISTRY Version 2").unwrap();
        assert!(!mac_prefix_ready(root.path()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn applies_mac_driver_settings_without_wine() {
        let root = tempfile::tempdir().unwrap();
        let prefix = root.path().join("wineprefix");
        fs::create_dir(&prefix).unwrap();
        let path = prefix.join("user.reg");
        let unrelated = "[Software\\\\Wine\\\\DllOverrides] 2\n\"RetinaMode\"=\"outside\"\n";
        let original = format!(
            "WINE REGISTRY Version 2\n\n[Software\\\\Wine\\\\Mac Driver] 1\n\
             #time=123\n\"RetinaMode\"=\"n\"\n\"Keep\"=hex:11,22,\\\n  33,44\n\n{unrelated}"
        );
        fs::write(&path, original).unwrap();
        let config = json!({"wine":{"nativeResolution":true,"rightCommandIsCtrl":false}});
        apply_settings(root.path(), &config).unwrap();
        let updated = fs::read_to_string(&path).unwrap();
        assert!(updated.contains("#time=123\n\"RetinaMode\"=\"y\""));
        assert!(updated.contains("\"Keep\"=hex:11,22,\\\n  33,44"));
        assert!(updated.contains("\"LeftOptionIsAlt\"=\"y\""));
        assert!(updated.contains("\"RightCommandIsCtrl\"=\"n\""));
        assert!(updated.ends_with(unrelated));
        assert_eq!(update_mac_driver(&updated, &config).unwrap(), updated);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn creates_missing_mac_driver_section_and_rejects_invalid_file() {
        let registry = "WINE REGISTRY Version 2\n\n[Software\\\\Wine] 1\n\"Keep\"=\"yes\"\n";
        let updated = update_mac_driver(registry, &json!({})).unwrap();
        assert!(updated.starts_with(registry));
        assert!(updated.contains("[Software\\\\Wine\\\\Mac Driver] "));
        assert!(updated.contains("\"RetinaMode\"=\"n\""));
        assert!(update_mac_driver("invalid", &json!({})).is_err());
    }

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
