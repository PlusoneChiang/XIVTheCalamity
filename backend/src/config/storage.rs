use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde_json::Value;

pub fn root() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("XIVTC_RUST_DATA_DIR") {
        let path = PathBuf::from(path);
        anyhow::ensure!(path.is_absolute(), "XIVTC_RUST_DATA_DIR 必須是絕對路徑");
        return Ok(path);
    }
    let base = if cfg!(target_os = "linux") {
        dirs::home_dir().map(|home| home.join(".config"))
    } else {
        dirs::data_dir()
    };
    Ok(base
        .context("找不到應用程式資料目錄")?
        .join("XIVTheCalamity"))
}

pub fn read(path: &Path) -> Result<Option<Value>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(
            serde_json::from_slice(&bytes)
                .with_context(|| format!("無法讀取 {}", path.display()))?,
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn write_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("找不到資料目錄")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

pub fn write(path: &Path, value: &Value) -> Result<()> {
    write_bytes(path, &serde_json::to_vec_pretty(value)?)
}

pub fn storage_path(root: &Path, kind: &str) -> Result<PathBuf> {
    let name = match kind {
        "credentials" => "credentials.json",
        "encryptionKey" => "config.json",
        "legacyPasswords" => "passwords.json",
        "legacyOtpSecrets" => "otp_secrets.json",
        "legacyPasswordsBackup" => "passwords.json.bak",
        "legacyOtpSecretsBackup" => "otp_secrets.json.bak",
        _ => bail!("不支援的儲存資料類型"),
    };
    Ok(root.join("credentials").join(name))
}
