use std::{
    fs::{self, File},
    path::Path,
    sync::atomic::AtomicBool,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde_json::Value;

use crate::platform::environment::{
    check_cancelled, find_runtime, install_staged, resource, with_archive,
};

pub(in crate::platform) fn install_runtime(
    client: &Client,
    data_dir: &Path,
    cancelled: &AtomicBool,
    emit: &mut dyn FnMut(&str, Value),
) -> Result<bool> {
    const PROTON: &str = "GE-Proton11-16";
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
