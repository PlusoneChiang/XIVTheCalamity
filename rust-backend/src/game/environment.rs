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
    #[cfg(windows)]
    let _ = (client, data_dir, config, cancelled);

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        static INITIALIZE: Mutex<()> = Mutex::new(());
        let _lock = INITIALIZE.try_lock().map_err(|_| EnvironmentError {
            code: "INIT_IN_PROGRESS",
            key: "error.init_failed",
        })?;
        let data_dir = super::effective_path(data_dir);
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
        installed.context(EnvironmentError {
            code: "WINE_DOWNLOAD_FAILED",
            key: "error.wine_download_failed",
        })?;

        progress(emit, "init_prefix", "progress.init_wine_prefix", 90.0);
        let prefix = data_dir.join("wineprefix");
        if !prefix.join("drive_c").is_dir()
            || !prefix.join("user.reg").is_file()
            || !prefix.join("system.reg").is_file()
        {
            initialize_prefix(&data_dir, &prefix, config, cancelled)?;
        }
        install_resources(&data_dir, &prefix, cancelled)?;
        #[cfg(target_os = "macos")]
        import_initial_registry(&data_dir, config, cancelled)?;
    }

    emit(
        "complete",
        json!({"stage":"complete","messageKey":"progress.environment_ready","percentage":100,"isComplete":true}),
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
) -> Result<()> {
    const VERSION: &str = "v2026.09.16";
    let current = data_dir.join("wine");
    if current.join("bin/wine").is_file()
        && fs::read_to_string(current.join(".wine-version")).is_ok_and(|s| s.trim() == VERSION)
    {
        return Ok(());
    }

    let name = format!("wine-macos-x86_64-{VERSION}.tar.xz");
    let url = format!("https://github.com/PlusoneChiang/winecx/releases/download/{VERSION}/{name}");
    with_archive(client, data_dir, &url, &name, cancelled, emit, |tree| {
        let wine = find_runtime(tree, "wine", |path| path.join("bin/wine").is_file())?;
        fs::write(wine.join(".wine-version"), VERSION)?;
        install_staged(&wine, &current)
    })
}

#[cfg(target_os = "linux")]
fn install_runtime(
    client: &Client,
    data_dir: &Path,
    cancelled: &AtomicBool,
    emit: &mut dyn FnMut(&str, Value),
) -> Result<()> {
    const PROTON: &str = "GE-Proton11-7";
    let root = data_dir.join("proton");
    let version_path = root.join("version.txt");
    let current = root.join("current");
    let has_proton = |path: &Path| {
        path.join("files/bin/wine64").is_file() || path.join("files/bin/wine").is_file()
    };
    if !has_proton(&current) || !fs::read_to_string(&version_path).is_ok_and(|s| s.trim() == PROTON)
    {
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
    Ok(())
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

    let root = super::effective_path(data_dir);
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
fn install_resources(_data_dir: &Path, prefix: &Path, cancelled: &AtomicBool) -> Result<()> {
    check_cancelled(cancelled)?;
    let fonts = prefix.join("drive_c/windows/Fonts");
    fs::create_dir_all(&fonts)?;
    for font in ["NotoSansTC-Regular.ttf", "NotoSansSC-Regular.ttf"] {
        let destination = fonts.join(font);
        if !destination.is_file() {
            let source = resource(&Path::new("fonts").join(font))?
                .with_context(|| format!("找不到相容層字型 {font}。"))?;
            fs::copy(source, destination)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn import_initial_registry(data_dir: &Path, config: &Value, cancelled: &AtomicBool) -> Result<()> {
    let _guard = WINE_REGISTRY.lock().unwrap();
    let mut reg = tempfile::Builder::new()
        .suffix(".reg")
        .tempfile_in(data_dir)?;
    write!(
        reg,
        "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\Wine\\Mac Driver]\r\n"
    )?;
    for (key, value) in mac_driver_values(config) {
        write!(reg, "\"{key}\"=\"{value}\"\r\n")?;
    }
    write!(
        reg,
        "\r\n[HKEY_CURRENT_USER\\Software\\Wine\\DllOverrides]\r\n"
    )?;
    for key in ["winegstreamer", "mfplat", "mf", "mfreadwrite"] {
        write!(reg, "\"{key}\"=\"native,builtin\"\r\n")?;
    }
    write!(
        reg,
        "\r\n[HKEY_CURRENT_USER\\Control Panel\\International]\r\n\"Locale\"=\"00000404\"\r\n\"LocaleName\"=\"zh-TW\"\r\n\"sLanguage\"=\"CHT\"\r\n\"sCountry\"=\"Taiwan\"\r\n"
    )?;
    write!(
        reg,
        "\r\n[HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Control\\Nls\\Language]\r\n\"InstallLanguage\"=\"0404\"\r\n\"Default\"=\"0404\"\r\n"
    )?;
    write!(
        reg,
        "\r\n[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts]\r\n\"Noto Sans TC (TrueType)\"=\"NotoSansTC-Regular.ttf\"\r\n\"Noto Sans SC (TrueType)\"=\"NotoSansSC-Regular.ttf\"\r\n"
    )?;
    write!(
        reg,
        "\r\n[HKEY_CURRENT_USER\\Software\\Wine\\Fonts\\Replacements]\r\n"
    )?;
    for font in [
        "MS Shell Dlg",
        "MS Shell Dlg 2",
        "MS Sans Serif",
        "Microsoft Sans Serif",
        "Tahoma",
        "Segoe UI",
        "Arial",
        "Courier New",
    ] {
        write!(reg, "\"{font}\"=\"Noto Sans TC\"\r\n")?;
    }
    reg.flush()?;
    let wine_path = format!("Z:{}", reg.path().to_string_lossy().replace('/', "\\"));
    run_command(
        &mut wine_command(
            data_dir,
            config,
            Path::new("reg.exe"),
            vec!["import".into(), wine_path.into()],
        )?,
        cancelled,
        Duration::from_secs(120),
    )?;
    Ok(())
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
    const SECTION: &str = r"Software\\Wine\\Mac Driver";
    ensure!(
        registry.lines().next() == Some("WINE REGISTRY Version 2"),
        "Wine 使用者登錄檔格式無效。"
    );
    let newline = if registry.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let values = mac_driver_values(config);
    let mut output = String::with_capacity(registry.len() + 180);
    let mut seen = false;
    let mut active = false;
    let mut continued = false;
    let mut written = [false; 5];
    let append_missing = |output: &mut String, written: &[bool; 5]| {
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
            active = section.eq_ignore_ascii_case(SECTION);
            ensure!(!active || !seen, "Wine 登錄檔有重複的 Mac Driver 區段。");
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
        output.push_str(&format!("{newline}[{SECTION}] {timestamp}{newline}"));
    }
    if active || !seen {
        append_missing(&mut output, &written);
    }
    Ok(output)
}

pub fn apply_settings(data_dir: &Path, config: &Value) -> Result<Value> {
    #[cfg(target_os = "macos")]
    {
        let _guard = WINE_REGISTRY.lock().unwrap();
        let prefix = super::effective_path(data_dir).join("wineprefix");
        let path = prefix.join("user.reg");
        let metadata = fs::symlink_metadata(&path).context("找不到 Wine 使用者登錄檔。")?;
        ensure!(metadata.is_file(), "Wine 使用者登錄檔必須是一般檔案。");
        let original = fs::read_to_string(&path)?;
        let updated = update_mac_driver(&original, config)?;
        if updated != original {
            let mut staged = tempfile::NamedTempFile::new_in(&prefix)?;
            staged.write_all(updated.as_bytes())?;
            staged.as_file().set_permissions(metadata.permissions())?;
            staged.as_file().sync_all()?;
            ensure!(
                fs::read(&path)? == original.as_bytes(),
                "Wine 使用者登錄檔已被其他程序修改，請重新套用設定。"
            );
            staged.persist(&path)?;
        }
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
        let prefix = super::effective_path(data_dir).join("wineprefix");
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
