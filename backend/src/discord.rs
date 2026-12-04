use std::path::Path;

use anyhow::Result;
use serde_json::{Value, json};

const PREFIX_BRIDGE: &str = "wineprefix/drive_c/windows/xbridge.exe";

fn installed(root: &Path) -> bool {
    cfg!(target_os = "macos") && root.join(PREFIX_BRIDGE).is_file()
}

pub fn status(root: &Path) -> Value {
    json!({
        "status": {
            "supported": cfg!(target_os = "macos"),
            "prefixBridgeInstalled": installed(root),
            "lastError": null,
        }
    })
}

#[cfg(target_os = "macos")]
fn result(root: &Path, message: &str) -> Value {
    let mut result = status(root);
    result["success"] = json!(true);
    result["message"] = json!(message);
    result
}

pub fn install(root: &Path) -> Result<Value> {
    #[cfg(target_os = "macos")]
    {
        macos::install(root)?;
        Ok(result(root, "xbridge 已安裝。"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = root;
        anyhow::bail!("xbridge 僅支援 macOS Wine。")
    }
}

pub fn remove(root: &Path) -> Result<Value> {
    #[cfg(target_os = "macos")]
    {
        macos::remove(root)?;
        Ok(result(root, "xbridge 已移除。"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = root;
        anyhow::bail!("xbridge 僅支援 macOS Wine。")
    }
}

pub fn refresh_ipc_path(root: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    macos::refresh_ipc_path(root)?;
    #[cfg(not(target_os = "macos"))]
    let _ = root;
    Ok(())
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{PREFIX_BRIDGE, installed};
    use anyhow::{Context, Result, ensure};
    use std::{
        ffi::{OsStr, OsString},
        fs,
        io::{self, Read, Seek, Write},
        path::{Path, PathBuf},
        process::Output,
        sync::{Mutex, MutexGuard},
        time::Duration,
    };

    const RELEASE_URL: &str =
        "https://github.com/PlusoneChiang/xbridge/releases/latest/download/xbridge.exe";
    const MAX_DOWNLOAD_BYTES: u64 = 128 * 1024 * 1024;
    const IPC_REG_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
    static BRIDGE_OPERATION: Mutex<()> = Mutex::new(());

    fn operation() -> Result<MutexGuard<'static, ()>> {
        BRIDGE_OPERATION
            .lock()
            .map_err(|_| anyhow::anyhow!("無法鎖定 xbridge 作業。"))
    }

    pub fn install(root: &Path) -> Result<()> {
        let _operation = operation()?;
        let bridge = safe_path(root, PREFIX_BRIDGE)?;
        let cached = safe_path(root, "discord-rpc/xbridge.exe")?;
        // 先確認 Wine 可以處理這個 prefix，才下載並覆蓋本機快取。
        wine_command(root, &wine_path(&cached)?, ["--install"])?;
        download(&cached)?;

        if bridge.is_file() {
            let _ = run(root, &wine_path(&bridge)?, ["--uninstall"])?;
        }

        let output = run(root, &wine_path(&cached)?, ["--install"])?;
        ensure!(
            output.status.success(),
            "xbridge 安裝失敗 {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        ensure!(
            safe_path(root, PREFIX_BRIDGE)?.is_file(),
            "xbridge 安裝完成後找不到 Wine prefix 內的執行檔。"
        );
        write_ipc_path(root)
    }

    pub fn remove(root: &Path) -> Result<()> {
        let _operation = operation()?;
        let bridge = safe_path(root, PREFIX_BRIDGE)?;
        if bridge.is_file() {
            let _ = run(root, &wine_path(&bridge)?, ["--uninstall"])?;
            let bridge = safe_path(root, PREFIX_BRIDGE)?;
            match fs::remove_file(bridge) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error).context("無法移除 Wine prefix 裡的 xbridge。"),
            }
        }
        ensure!(!installed(root), "Wine prefix 仍有 xbridge 執行檔。");
        Ok(())
    }

    pub fn refresh_ipc_path(root: &Path) -> Result<()> {
        let _operation = operation()?;
        if safe_path(root, PREFIX_BRIDGE)?.is_file() {
            write_ipc_path(root)?;
        }
        Ok(())
    }

    fn write_ipc_path(root: &Path) -> Result<()> {
        let Some(tmp_dir) = std::env::var_os("TMPDIR").filter(|path| !path.is_empty()) else {
            return Ok(());
        };
        let output = run(
            root,
            OsStr::new("reg"),
            [
                OsStr::new("add"),
                OsStr::new(IPC_REG_KEY),
                OsStr::new("/v"),
                OsStr::new("DISCORD_IPC_PATH"),
                OsStr::new("/t"),
                OsStr::new("REG_SZ"),
                OsStr::new("/d"),
                tmp_dir.as_os_str(),
                OsStr::new("/f"),
            ],
        )?;
        if !output.status.success() {
            eprintln!("無法更新 Wine 的 DISCORD_IPC_PATH。");
        }
        Ok(())
    }

    fn download(target: &Path) -> Result<()> {
        let parent = target.parent().context("找不到 xbridge 暫存目錄。")?;
        fs::create_dir_all(parent)?;
        let response = reqwest::blocking::Client::builder()
            .https_only(true)
            .timeout(Duration::from_secs(120))
            .build()?
            .get(RELEASE_URL)
            .send()?
            .error_for_status()?;

        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        let length = io::copy(&mut response.take(MAX_DOWNLOAD_BYTES + 1), &mut temp)?;
        ensure!(
            length >= 2 && length <= MAX_DOWNLOAD_BYTES,
            "xbridge 下載檔大小不符。"
        );
        temp.rewind()?;
        let mut header = [0; 2];
        temp.read_exact(&mut header)?;
        ensure!(&header == b"MZ", "xbridge 下載檔格式錯誤。");
        temp.flush()?;
        temp.as_file().sync_all()?;
        temp.persist(target)?;
        Ok(())
    }

    fn safe_path(root: &Path, relative: &str) -> Result<PathBuf> {
        let mut path = root.to_path_buf();
        for component in Path::new(relative).components() {
            path.push(component);
            match fs::symlink_metadata(&path) {
                Ok(meta) => ensure!(
                    !meta.file_type().is_symlink(),
                    "xbridge 路徑不可包含符號連結。"
                ),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(path)
    }

    fn wine_path(path: &Path) -> Result<OsString> {
        ensure!(path.is_absolute(), "xbridge 必須位在絕對路徑。");
        let path = path.to_str().context("xbridge 路徑含有無法轉換的字元。")?;
        Ok(format!("Z:{}", path.replace('/', "\\")).into())
    }

    fn wine_command(
        root: &Path,
        executable: &OsStr,
        args: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Result<std::process::Command> {
        crate::platform::environment::wine_command(
            root,
            &serde_json::json!({}),
            Path::new(executable),
            args.into_iter().map(Into::into).collect(),
        )
    }

    fn run(
        root: &Path,
        executable: &OsStr,
        args: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Result<Output> {
        wine_command(root, executable, args)?
            .output()
            .context("無法啟動 Wine 執行 xbridge 作業。")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn keeps_space_in_windows_path() -> Result<()> {
            assert_eq!(
                wine_path(Path::new("/test/Launcher Data/xbridge.exe"))?,
                r"Z:\test\Launcher Data\xbridge.exe"
            );
            assert!(wine_path(Path::new("relative/xbridge.exe")).is_err());
            Ok(())
        }

        #[test]
        fn removal_is_idempotent_without_a_bridge() -> Result<()> {
            let root = tempfile::tempdir()?;
            let result = super::super::remove(root.path())?;
            assert_eq!(result["status"]["supported"], true);
            assert_eq!(result["status"]["prefixBridgeInstalled"], false);
            Ok(())
        }

        #[test]
        fn rejects_symlink_in_prefix() -> Result<()> {
            let fake_root = tempfile::tempdir()?;
            let outside = tempfile::tempdir()?;
            std::os::unix::fs::symlink(outside.path(), fake_root.path().join("wineprefix"))?;
            assert!(safe_path(fake_root.path(), PREFIX_BRIDGE).is_err());
            Ok(())
        }
    }
}
