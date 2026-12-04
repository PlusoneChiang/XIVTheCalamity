use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::TempDir;
use zip::ZipArchive;

use super::MAX_ARCHIVE_SIZE;

pub(super) fn check_cancelled(cancelled: &AtomicBool) -> Result<()> {
    ensure!(!cancelled.load(Ordering::Relaxed), "Dalamud 更新已取消");
    Ok(())
}

pub(super) fn relative_path(raw: &str) -> Result<PathBuf> {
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

pub(super) fn checked_path(base: &Path, relative: &Path) -> Result<PathBuf> {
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

pub(super) fn extract(file: &Path, output: &Path, cancelled: &AtomicBool) -> Result<()> {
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

pub(super) fn copy_tree(source: &Path, destination: &Path, cancelled: &AtomicBool) -> Result<()> {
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

pub(super) fn replace_directory(source: &Path, destination: &Path) -> Result<()> {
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
