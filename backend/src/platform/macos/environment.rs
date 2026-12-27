use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    process::Command,
    sync::{Mutex, atomic::AtomicBool},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::config::{WINE_ARM64EC, wine_runtime_id};
use crate::platform::environment::{
    EnvironmentError, check_cancelled, find_runtime, install_staged, progress, with_archive,
};

const WINE_RELEASE: &str = "v2026.12.27-1";

pub(in crate::platform) struct WineRuntime {
    pub arm64ec: bool,
    archive_name: String,
}

impl WineRuntime {
    pub fn selected(config: &Value) -> Self {
        let arm64ec = wine_runtime_id(&config["wine"]) == WINE_ARM64EC;
        let arch = if arm64ec { "ARM64EC" } else { "x86_64" };
        Self {
            arm64ec,
            archive_name: format!("ffxiv-wine-12.0-rc3-{arch}-{WINE_RELEASE}.tar.xz"),
        }
    }

    fn windows_dir(&self, wine: &Path) -> std::path::PathBuf {
        wine.join(if self.arm64ec {
            "lib/wine/aarch64-windows"
        } else {
            "lib/wine/x86_64-windows"
        })
    }

    fn archive(&self) -> (&str, String) {
        let name = self.archive_name.as_str();
        let url = format!(
            "https://github.com/PlusoneChiang/ffxiv-wine/releases/download/{WINE_RELEASE}/{name}"
        );
        (name, url)
    }

    pub fn check_host(&self) -> Result<()> {
        if self.arm64ec {
            let supported = cfg!(target_arch = "aarch64")
                && Command::new("/usr/bin/sw_vers")
                    .arg("-productVersion")
                    .output()
                    .is_ok_and(|output| {
                        output.status.success() && supports_arm64ec(&output.stdout)
                    });
            ensure!(
                supported,
                EnvironmentError {
                    code: "WINE_ARM64EC_UNSUPPORTED",
                    key: "error.wine_arm64ec_unsupported",
                }
            );
        } else {
            ensure!(
                super::super::environment::rosetta_available(),
                EnvironmentError {
                    code: "ROSETTA_REQUIRED",
                    key: "error.rosetta_required",
                }
            );
        }
        Ok(())
    }

    pub fn is_installed(&self, wine: &Path) -> bool {
        wine.join("bin/wine").is_file()
            && self.has_marker(wine)
            && self.windows_dir(wine).join("ntdll.dll").is_file()
    }

    pub fn has_marker(&self, path: &Path) -> bool {
        fs::read_to_string(path.join(".wine-version"))
            .is_ok_and(|marker| marker.trim() == self.archive_name)
    }

    pub fn mark(&self, path: &Path) -> Result<()> {
        fs::write(path.join(".wine-version"), &self.archive_name)?;
        Ok(())
    }
}

fn supports_arm64ec(version: &[u8]) -> bool {
    String::from_utf8_lossy(version)
        .trim()
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .is_some_and(|major| major >= 27)
}

pub(in crate::platform) fn install_runtime(
    client: &Client,
    data_dir: &Path,
    runtime: &WineRuntime,
    cancelled: &AtomicBool,
    emit: &mut dyn FnMut(&str, Value),
) -> Result<()> {
    let current = data_dir.join("wine");
    let (name, url) = runtime.archive();
    with_archive(client, data_dir, &url, name, cancelled, emit, |tree| {
        let wine = find_runtime(tree, "wine", |path| {
            path.join("bin/wine").is_file() && runtime.windows_dir(path).join("ntdll.dll").is_file()
        })?;
        runtime.mark(&wine)?;
        install_staged(&wine, &current)
    })
}

const PREFIX_FONTS: [&str; 2] = ["NotoSansTC-Regular.ttf", "NotoSansSC-Regular.ttf"];
const FONT_SOURCE: &str =
    "https://raw.githubusercontent.com/PlusoneChiang/XIVTheCalamity/main/shared/resources/fonts";
const FONT_DOWNLOADS: [(&str, usize, &str); 2] = [
    (
        PREFIX_FONTS[0],
        7_109_460,
        "add35d53f70727657b4509531677c4e3712b67df3d54661efdee5d3a0c16d954",
    ),
    (
        PREFIX_FONTS[1],
        10_559_284,
        "d45f67f0a7c0ca3f256950777ce6a61cc7ce5f9696d02900cbbaac25f8aa7d16",
    ),
];

pub(in crate::platform) fn mac_prefix_ready(prefix: &Path) -> bool {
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

pub(in crate::platform) fn ensure_d3dcompiler_link(
    data_dir: &Path,
    prefix: &Path,
    runtime: &WineRuntime,
) -> Result<()> {
    let system = prefix.join("drive_c/windows/system32");
    let target = system.join("d3dcompiler_47.dll");
    let source = runtime
        .windows_dir(&super::wine::wine_root(data_dir))
        .join("d3dcompiler_47.dll");
    let symlink = fs::symlink_metadata(&target).is_ok_and(|entry| entry.file_type().is_symlink());
    if target.exists() && (!symlink || fs::read_link(&target).is_ok_and(|link| link == source)) {
        return Ok(());
    }
    ensure!(source.is_file(), "找不到 Wine 內建的 d3dcompiler_47.dll。");
    fs::create_dir_all(system)?;
    if symlink {
        fs::remove_file(&target)?;
    }
    std::os::unix::fs::symlink(source, target)?;
    Ok(())
}

pub(in crate::platform) fn install_resources(
    client: &Client,
    prefix: &Path,
    cancelled: &AtomicBool,
    emit: &mut dyn FnMut(&str, Value),
) -> Result<()> {
    check_cancelled(cancelled)?;
    let fonts = prefix.join("drive_c/windows/Fonts");
    fs::create_dir_all(&fonts)?;
    let missing: Vec<_> = FONT_DOWNLOADS
        .into_iter()
        .map(|(font, size, sha256)| (font, size, sha256, fonts.join(font)))
        .filter(|(_, _, _, destination)| !destination.is_file())
        .collect();
    let total_size: usize = missing.iter().map(|(_, size, _, _)| *size).sum();
    let mut completed_size = 0;
    let mut downloaded_fonts = Vec::with_capacity(missing.len());
    for (font, size, sha256, destination) in missing {
        let started = Instant::now();
        let mut report = |downloaded: usize| {
            const MB: f64 = 1024.0 * 1024.0;
            let downloaded_mb = downloaded as f64 / MB;
            emit(
                "progress",
                json!({
                    "stage": "downloading_fonts",
                    "messageKey": "progress.downloading_fonts",
                    "currentFile": font,
                    "downloadedMB": downloaded_mb,
                    "totalMB": size as f64 / MB,
                    "downloadSpeedMBps": downloaded_mb / started.elapsed().as_secs_f64().max(0.001),
                    "percentage": 91.0 + 4.0 * (completed_size + downloaded) as f64 / total_size as f64,
                }),
            );
        };
        check_cancelled(cancelled)?;
        report(0);
        let mut response = client
            .get(format!("{FONT_SOURCE}/{font}"))
            .timeout(Duration::from_secs(120))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .with_context(|| format!("無法下載相容層字型 {font}。"))?
            .take(size as u64 + 1);
        let mut digest = Sha256::new();
        let mut staged = tempfile::NamedTempFile::new_in(&fonts)?;
        let mut buffer = vec![0; 128 * 1024];
        let mut downloaded = 0;
        let mut last_report = Instant::now();
        loop {
            check_cancelled(cancelled)?;
            let count = response.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            downloaded += count;
            ensure!(downloaded <= size, "相容層字型 {font} 驗證失敗。");
            let chunk = &buffer[..count];
            staged.write_all(chunk)?;
            digest.update(chunk);
            if last_report.elapsed() >= Duration::from_millis(250) {
                report(downloaded);
                last_report = Instant::now();
            }
        }
        check_cancelled(cancelled)?;
        ensure!(
            downloaded == size && format!("{:x}", digest.finalize()) == sha256,
            "相容層字型 {font} 驗證失敗。"
        );
        use std::os::unix::fs::PermissionsExt;
        staged
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o644))?;
        report(downloaded);
        completed_size += downloaded;
        downloaded_fonts.push((staged, destination));
    }
    if !downloaded_fonts.is_empty() {
        check_cancelled(cancelled)?;
        progress(emit, "installing_fonts", "progress.installing_fonts", 96.0);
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
        for (staged, destination) in downloaded_fonts {
            if let Err(error) = staged.persist_noclobber(destination)
                && error.error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(error.into());
            }
        }
    }
    Ok(())
}

pub(in crate::platform) fn configure_initial_registry(prefix: &Path) -> Result<()> {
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

pub(in crate::platform) fn gstreamer_warmup(
    data: &Path,
    prefix: &Path,
    config: &Value,
) -> Option<Command> {
    let executable = super::wine::wine_root(data).join("bin/gst-inspect-1.0");
    if !executable.is_file() {
        return None;
    }
    let wine = super::wine::build(data, config, Path::new("wineboot"), prefix, vec![]).ok()?;
    let mut warmup = Command::new(executable);
    for (name, value) in wine.get_envs() {
        if let Some(value) = value {
            warmup.env(name, value);
        }
    }
    warmup.arg("avdec_wmv3").env("GST_DEBUG", "0");
    Some(warmup)
}

static WINE_REGISTRY: Mutex<()> = Mutex::new(());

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

fn update_mac_driver(registry: &str, config: &Value) -> Result<String> {
    update_registry_section(
        registry,
        r"Software\\Wine\\Mac Driver",
        &mac_driver_values(config),
        true,
    )
}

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

pub(in crate::platform) fn apply_settings(data_dir: &Path, config: &Value) -> Result<Value> {
    let _guard = WINE_REGISTRY.lock().unwrap();
    let prefix = crate::platform::effective_path(data_dir, config)?.join("wineprefix");
    edit_registry(&prefix.join("user.reg"), |original| {
        update_mac_driver(original, config)
    })?;
    Ok(json!({"success":true,"message":"Wine 設定已套用。"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_fixed_archives_and_distinguishes_runtime_markers() {
        let root = tempfile::tempdir().unwrap();
        let prefix = root.path();
        for (id, asset, old_marker) in [
            (
                None,
                "ffxiv-wine-12.0-rc3-x86_64-v2026.12.27-1.tar.xz",
                "ffxiv-wine-12.0-rc3-x86_64-v2026.12.27.tar.xz",
            ),
            (
                Some(WINE_ARM64EC),
                "ffxiv-wine-12.0-rc3-ARM64EC-v2026.12.27-1.tar.xz",
                "ffxiv-wine-12.0-rc3-ARM64EC-v2026.12.27.tar.xz",
            ),
        ] {
            let runtime = WineRuntime::selected(&json!({"wine":{"runtime":id}}));
            let (name, url) = runtime.archive();
            assert_eq!(name, asset);
            assert_eq!(
                url,
                format!(
                    "https://github.com/PlusoneChiang/ffxiv-wine/releases/download/v2026.12.27-1/{asset}"
                )
            );
            assert!(!runtime.has_marker(prefix));
            fs::write(prefix.join(".wine-version"), old_marker).unwrap();
            assert!(!runtime.has_marker(prefix));
            runtime.mark(prefix).unwrap();
            assert!(runtime.has_marker(prefix));
        }
    }

    #[test]
    fn arm64ec_requires_macos_27_or_later() {
        assert!(supports_arm64ec(b"27.0\n"));
        assert!(supports_arm64ec(b"28.1\n"));
        assert!(!supports_arm64ec(b"26.9\n"));
        assert!(!supports_arm64ec(b""));
    }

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

    #[test]
    fn creates_missing_mac_driver_section_and_rejects_invalid_file() {
        let registry = "WINE REGISTRY Version 2\n\n[Software\\\\Wine] 1\n\"Keep\"=\"yes\"\n";
        let updated = update_mac_driver(registry, &json!({})).unwrap();
        assert!(updated.starts_with(registry));
        assert!(updated.contains("[Software\\\\Wine\\\\Mac Driver] "));
        assert!(updated.contains("\"RetinaMode\"=\"n\""));
        assert!(update_mac_driver("invalid", &json!({})).is_err());
    }
}
