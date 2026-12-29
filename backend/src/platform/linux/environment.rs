use std::{
    fs::{self, File},
    path::Path,
    sync::atomic::AtomicBool,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde_json::{Value, json};

use crate::platform::environment::{
    check_cancelled, find_runtime, install_staged, resource, with_archive,
};

const PROTON: &str = "GE-Proton11-16";
const PREFIX_MARKER: &str = ".proton-version";

fn has_proton(path: &Path) -> bool {
    path.join("files/bin/wine64").is_file() || path.join("files/bin/wine").is_file()
}

pub(in crate::platform) fn installed(root: &Path) -> bool {
    has_proton(&root.join("proton/current"))
        && fs::read_to_string(root.join("proton/version.txt")).is_ok_and(|s| s.trim() == PROTON)
}

fn prefix_files_exist(prefix: &Path) -> bool {
    prefix.join("drive_c").is_dir()
        && prefix.join("user.reg").is_file()
        && prefix.join("system.reg").is_file()
}

pub(in crate::platform) fn prefix_ready(prefix: &Path) -> bool {
    prefix_files_exist(prefix)
        && fs::read_to_string(prefix.join(PREFIX_MARKER)).is_ok_and(|s| s.trim() == PROTON)
}

pub(in crate::platform) fn mark_prefix(prefix: &Path) -> Result<()> {
    ensure!(
        prefix_files_exist(prefix),
        "GE-Proton Prefix 初始化不完整。"
    );
    fs::write(prefix.join(PREFIX_MARKER), PROTON)?;
    Ok(())
}

fn archive_progress(package: &str, start: f64, end: f64, mut data: Value) -> Value {
    let stage = data["stage"].as_str().unwrap_or_default();
    data["messageKey"] = json!(format!("progress.{stage}_{package}"));
    // The shared archive downloader reports 5% through 85% for each package.
    let fraction = (data["percentage"].as_f64().unwrap_or(5.) - 5.) / 80.;
    data["percentage"] = json!(start + (end - start) * fraction.clamp(0., 1.));
    data
}

pub(in crate::platform) fn install_runtime(
    client: &Client,
    data_dir: &Path,
    cancelled: &AtomicBool,
    emit: &mut dyn FnMut(&str, Value),
) -> Result<bool> {
    let root = data_dir.join("proton");
    let version_path = root.join("version.txt");
    let current = root.join("current");
    let proton_changed = !installed(data_dir);
    let umu = data_dir.join("umu");
    let needs_umu = !umu.join("umu-run").is_file();
    let proton_end = if needs_umu { 75. } else { 85. };
    if proton_changed {
        let mut report =
            |kind: &str, data| emit(kind, archive_progress("proton", 5., proton_end, data));
        let metadata = format!(
            "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases/tags/{PROTON}"
        );
        let (tag, name, url) = find_asset(client, &metadata, |name| {
            name.ends_with(".tar.gz") && !name.contains("aarch64")
        })?;
        ensure!(tag == PROTON, "GE-Proton 版本與預期不符。");
        with_archive(
            client,
            data_dir,
            &url,
            &name,
            cancelled,
            &mut report,
            |tree| {
                let proton = find_runtime(tree, &tag, has_proton)?;
                install_staged(&proton, &current)
            },
        )?;
        fs::write(version_path, tag)?;
    }

    if needs_umu {
        let start = if proton_changed { proton_end } else { 5. };
        let mut report = |kind: &str, data| emit(kind, archive_progress("umu", start, 85., data));
        let result = (|| -> Result<()> {
            let (tag, name, url) = find_asset(
                client,
                "https://api.github.com/repos/Open-Wine-Components/umu-launcher/releases/latest",
                |name| name.contains("zipapp") && name.ends_with(".tar"),
            )?;
            with_archive(
                client,
                data_dir,
                &url,
                &name,
                cancelled,
                &mut report,
                |tree| {
                    let package = find_runtime(tree, "umu", |path| path.join("umu-run").is_file())?;
                    fs::write(package.join("version.txt"), tag)?;
                    install_staged(&package, &umu)
                },
            )
        })();
        check_cancelled(cancelled)?;
        if let Err(error) = result {
            // C# 版在 UMU 不可用時也會回退到直接執行 Proton Wine。
            eprintln!("無法安裝 UMU，將使用 Proton Wine。{error}");
        }
    }
    Ok(proton_changed)
}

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

pub(in crate::platform) fn install_resources(
    data_dir: &Path,
    prefix: &Path,
    cancelled: &AtomicBool,
) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_and_prefix_must_both_match_the_pinned_version() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let bin = root.join("proton/current/files/bin");
        let prefix = root.join("wineprefix");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(prefix.join("drive_c")).unwrap();
        fs::write(bin.join("wine64"), "").unwrap();
        fs::write(root.join("proton/version.txt"), PROTON).unwrap();
        assert!(installed(root));
        assert!(mark_prefix(&prefix).is_err());
        for name in ["user.reg", "system.reg"] {
            fs::write(prefix.join(name), "").unwrap();
        }
        assert!(!prefix_ready(&prefix));
        mark_prefix(&prefix).unwrap();
        assert!(prefix_ready(&prefix));
        fs::write(prefix.join(PREFIX_MARKER), "old").unwrap();
        assert!(!prefix_ready(&prefix));
        fs::write(root.join("proton/version.txt"), "old").unwrap();
        assert!(!installed(root));
    }

    #[test]
    fn umu_continues_after_proton_without_resetting_download_progress() {
        let event =
            |stage, percentage| json!({"stage":stage,"percentage":percentage,"downloadedMB":2.5});
        let proton = archive_progress("proton", 5., 75., event("installing", 85.));
        let umu = archive_progress("umu", 75., 85., event("downloading", 5.));
        assert_eq!(proton["percentage"], umu["percentage"]);
        assert_eq!(proton["messageKey"], "progress.installing_proton");
        assert_eq!(umu["messageKey"], "progress.downloading_umu");
        assert_eq!(umu["downloadedMB"], 2.5);
    }
}
