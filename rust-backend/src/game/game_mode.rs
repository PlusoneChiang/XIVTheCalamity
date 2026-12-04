use std::{
    fs,
    io::{ErrorKind, Write},
    os::unix::fs::{MetadataExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

const INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>wine</string>
  <key>CFBundleIdentifier</key><string>com.XIVTheCalamity.launcher.game</string>
  <key>CFBundleName</key><string>FINAL FANTASY XIV</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>NSPrincipalClass</key><string>WineApplication</string>
  <key>LSUIElement</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.games</string>
  <key>LSSupportsGameMode</key><true/>
  <key>GCSupportsGameMode</key><true/>
</dict>
</plist>
"#;
const MARKER: &[u8] = b"XIVTheCalamity Game Mode\n";
const APP_NAME: &str = "FFXIV.app";
const LOADER_PATH: &str = "Contents/MacOS/wine";
const REVISION_PATH: &str = "Contents/loader-revision";

pub(super) fn prepare(data: &Path, wine: &Path) -> Result<PathBuf> {
    let temp = Command::new("/usr/bin/getconf")
        .arg("DARWIN_USER_TEMP_DIR")
        .output()?;
    ensure!(temp.status.success(), "找不到 macOS 使用者暫存目錄。");
    let directory = Path::new(std::str::from_utf8(&temp.stdout)?.trim());
    ensure!(
        directory.is_absolute() && directory.is_dir(),
        "macOS 使用者暫存目錄無效。"
    );
    // LaunchServices 對外登記 bundle 時使用實際路徑，遊戲參數仍可使用 Home Alias。
    let data = data.canonicalize()?;
    let loader = prepare_bundle(&data, wine, directory)?;
    if let Err(error) = cleanup_legacy_bundles(&data, directory) {
        eprintln!("無法清理舊的 Game Mode bundle：{error:#}");
    }
    Ok(loader)
}

fn prepare_bundle(data: &Path, wine: &Path, temporary: &Path) -> Result<PathBuf> {
    let wine = wine.canonicalize()?;
    let libraries = wine.join("lib/wine");
    let unix = libraries.join("x86_64-unix");
    let windows = libraries.join("x86_64-windows");
    let source_loader = unix.join("wine");
    let mut version = Sha256::new();
    version.update(b"winecx-bundle-v3");
    version.update(INFO);
    version.update(wine.as_os_str().as_encoded_bytes());
    for source in [source_loader.clone(), unix.join("ntdll.so")] {
        let metadata = source
            .metadata()
            .with_context(|| format!("缺少 WineCX 檔案 {}", source.display()))?;
        ensure!(metadata.is_file(), "WineCX loader 或 ntdll.so 格式無效。");
        for value in [
            metadata.dev(),
            metadata.ino(),
            metadata.size(),
            metadata.mtime() as u64,
            metadata.mtime_nsec() as u64,
        ] {
            version.update(value.to_le_bytes());
        }
    }
    let cache = data.join("game-mode-loader");
    fs::create_dir_all(&cache)?;
    ensure!(
        fs::symlink_metadata(&cache)?.is_dir(),
        "Game Mode 快取路徑必須是目錄。"
    );
    let destination = cache.join(APP_NAME);
    let loader = destination.join(LOADER_PATH);
    let revision = version.finalize();
    let replacing = match fs::symlink_metadata(&destination) {
        Ok(_) => {
            ensure!(
                is_generated_bundle(&destination),
                "Game Mode bundle 路徑已被其他檔案占用。"
            );
            true
        }
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => return Err(error.into()),
    };
    let revision_file = destination.join(REVISION_PATH);
    if !fs::symlink_metadata(&loader).is_ok_and(|entry| entry.is_file())
        || !fs::symlink_metadata(&revision_file)
            .is_ok_and(|entry| entry.is_file() && entry.len() == revision.len() as u64)
        || !fs::read(revision_file).is_ok_and(|value| value == revision.as_slice())
    {
        let stage = tempfile::tempdir_in(&cache)?;
        let app = stage.path().join(APP_NAME);
        let macos = app.join("Contents/MacOS");
        fs::create_dir_all(&macos)?;
        fs::copy(source_loader, macos.join("wine"))?;
        // Wine 的圖形模組也會載入原始路徑的 ntdll.so。兩個路徑必須對應同一
        // inode，讓 dyld 共用同一份 Wine 執行狀態，同時保留 bundle 的載入路徑。
        fs::hard_link(unix.join("ntdll.so"), macos.join("ntdll.so"))
            .context("無法讓遊戲 bundle 共用 Wine 的 ntdll.so")?;
        // 原本的簽章屬於 Wine 的發行檔，複本移入另一個 bundle 後會被 macOS 拒絕。
        let signature = Command::new("/usr/bin/codesign")
            .arg("--remove-signature")
            .arg(macos.join("wine"))
            .output()?;
        ensure!(
            signature.status.success(),
            "無法準備遊戲模式 loader 的簽章：{}",
            String::from_utf8_lossy(&signature.stderr).trim()
        );
        for directory in [&unix, &windows] {
            symlink(directory, macos.join(directory.file_name().unwrap()))?;
        }
        for entry in fs::read_dir(&unix)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_name() != "ntdll.so" && path.extension().is_some_and(|ext| ext == "so") {
                symlink(&path, macos.join(entry.file_name()))?;
            }
        }
        for name in ["bin", "lib", "share"] {
            symlink(wine.join(name), app.join(name))?;
        }
        fs::write(app.join("Contents/Info.plist"), INFO)?;
        fs::write(app.join(REVISION_PATH), revision)?;
        let previous = stage.path().join("previous.app");
        if replacing {
            fs::rename(&destination, &previous)?;
        }
        if let Err(error) = fs::rename(app, &destination) {
            if replacing && let Err(restore) = fs::rename(&previous, &destination) {
                let backup = stage.keep();
                anyhow::bail!(
                    "無法替換遊戲模式 bundle：{error}。還原失敗：{restore}。備份位於 {}",
                    backup.display()
                );
            }
            return Err(error).context("無法建立遊戲模式 bundle。");
        }
        if replacing {
            remove_loader_marker(&previous.join(LOADER_PATH), temporary);
        }
    }
    keep_loader_in_bundle(&loader, temporary)?;
    Ok(loader)
}

fn is_generated_bundle(app: &Path) -> bool {
    let contents = app.join("Contents");
    let info = contents.join("Info.plist");
    [app, contents.as_path()]
        .iter()
        .all(|path| fs::symlink_metadata(path).is_ok_and(|entry| entry.is_dir()))
        && fs::symlink_metadata(&info).is_ok_and(|entry| entry.is_file() && entry.len() <= 16_384)
        && fs::read_to_string(info).is_ok_and(|text| {
            text.contains(
                "<key>CFBundleIdentifier</key><string>com.XIVTheCalamity.launcher.game</string>",
            )
        })
}

fn cleanup_legacy_bundles(data: &Path, temporary: &Path) -> Result<()> {
    let cache = data.join("game-mode");
    if !fs::symlink_metadata(&cache).is_ok_and(|entry| entry.is_dir()) {
        return Ok(());
    }
    for entry in fs::read_dir(&cache)? {
        let entry = entry?;
        let name = entry.file_name();
        if !entry.file_type()?.is_dir()
            || !name.to_str().is_some_and(|name| {
                name.len() == 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
        {
            continue;
        }
        let revision = entry.path();
        let app = revision.join(APP_NAME);
        if is_generated_bundle(&app) {
            remove_loader_marker(&app.join(LOADER_PATH), temporary);
            fs::remove_dir_all(app)?;
            let _ = fs::remove_dir(revision);
        }
    }
    let _ = fs::remove_dir(cache);
    Ok(())
}

fn loader_marker(loader: &Path, temporary: &Path) -> Result<PathBuf> {
    let metadata = fs::symlink_metadata(loader)?;
    ensure!(metadata.is_file(), "WineCX loader 必須是一般檔案。");
    Ok(temporary.join(format!(
        "winetemp-{}-{}-{}-{}",
        metadata.ino(),
        metadata.size(),
        metadata.mtime(),
        metadata.mtime_nsec()
    )))
}

fn is_loader_marker(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|entry| entry.is_file() && entry.len() == MARKER.len() as u64)
        && fs::read(path).is_ok_and(|content| content == MARKER)
}

fn remove_loader_marker(loader: &Path, temporary: &Path) {
    if let Ok(marker) = loader_marker(loader, temporary)
        && is_loader_marker(&marker)
    {
        let _ = fs::remove_file(marker);
    }
}

fn keep_loader_in_bundle(loader: &Path, temporary: &Path) -> Result<()> {
    // WineCX 會在此建立 loader 的硬連結。只為本程式複製出的 inode 保留檔名，
    // 讓 WineCX 改由 bundle 內的 loader 啟動後續子程序。
    let marker = loader_marker(loader, temporary)?;
    match fs::File::create_new(&marker) {
        Ok(mut file) => file.write_all(MARKER)?,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            ensure!(
                is_loader_marker(&marker),
                "WineCX loader 的暫存路徑已被占用。"
            );
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_bundle_replaces_loader_at_the_same_path() {
        let root = tempfile::tempdir().unwrap();
        let wine = root.path().join("wine");
        let unix = wine.join("lib/wine/x86_64-unix");
        fs::create_dir_all(&unix).unwrap();
        fs::copy("/usr/bin/true", unix.join("wine")).unwrap();
        fs::write(unix.join("ntdll.so"), b"ntdll").unwrap();
        let loader = prepare_bundle(root.path(), &wine, root.path()).unwrap();
        assert_eq!(
            loader,
            root.path()
                .join("game-mode-loader/FFXIV.app/Contents/MacOS/wine")
        );
        let first_inode = loader.metadata().unwrap().ino();
        let first_marker = loader_marker(&loader, root.path()).unwrap();
        assert_ne!(
            loader.metadata().unwrap().ino(),
            unix.join("wine").metadata().unwrap().ino()
        );
        assert!(
            !loader
                .with_file_name("ntdll.so")
                .symlink_metadata()
                .unwrap()
                .is_symlink()
        );
        assert_eq!(
            loader.with_file_name("ntdll.so").metadata().unwrap().ino(),
            unix.join("ntdll.so").metadata().unwrap().ino()
        );
        assert_eq!(
            prepare_bundle(root.path(), &wine, root.path()).unwrap(),
            loader
        );
        assert_eq!(loader.metadata().unwrap().ino(), first_inode);
        fs::write(unix.join("ntdll.so"), b"updated").unwrap();
        assert_eq!(
            prepare_bundle(root.path(), &wine, root.path()).unwrap(),
            loader
        );
        assert_ne!(loader.metadata().unwrap().ino(), first_inode);
        assert!(!first_marker.exists());
        assert_eq!(
            fs::read_dir(root.path().join("game-mode-loader"))
                .unwrap()
                .count(),
            1
        );
    }

    #[test]
    fn cleans_only_generated_legacy_bundles() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("game-mode");
        let owned = cache.join("a".repeat(64)).join(APP_NAME);
        fs::create_dir_all(owned.join("Contents/MacOS")).unwrap();
        fs::write(owned.join("Contents/Info.plist"), INFO).unwrap();
        let loader = owned.join(LOADER_PATH);
        fs::write(&loader, b"loader").unwrap();
        keep_loader_in_bundle(&loader, root.path()).unwrap();
        let marker = loader_marker(&loader, root.path()).unwrap();

        let unrelated = cache.join("b".repeat(64)).join(APP_NAME);
        fs::create_dir_all(unrelated.join("Contents")).unwrap();
        fs::write(unrelated.join("Contents/Info.plist"), "other app").unwrap();
        let link = cache.join("c".repeat(64));
        symlink(unrelated.parent().unwrap(), &link).unwrap();

        cleanup_legacy_bundles(root.path(), root.path()).unwrap();
        assert!(!owned.parent().unwrap().exists());
        assert!(!marker.exists());
        assert!(unrelated.is_dir());
        assert!(fs::symlink_metadata(link).unwrap().is_symlink());
    }
}
