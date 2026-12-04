use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde_json::Value;

pub fn prepare_home_alias(config: &Value) -> Result<Option<(PathBuf, PathBuf)>> {
    if config["wine"]["useHomeAlias"].as_bool() != Some(true) {
        return Ok(None);
    }
    let home = dirs::home_dir().context("找不到使用者家目錄。")?;
    let alias = PathBuf::from(format!("/tmp/xivtc-home-{}", unsafe { libc::getuid() }));
    match std::os::unix::fs::symlink(&home, &alias) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            ensure!(
                fs::read_link(&alias).ok().as_ref() == Some(&home),
                "Home Alias 路徑已被其他檔案或連結占用：{}",
                alias.display()
            );
        }
        Err(error) => return Err(error).context("無法建立 Home Alias。"),
    }
    Ok(Some((home, alias)))
}

fn home_alias() -> Option<(PathBuf, PathBuf)> {
    Some((
        std::env::var_os("XIV_REAL_HOME")?.into(),
        std::env::var_os("XIV_HOME_ALIAS")?.into(),
    ))
}

pub(crate) fn effective_path(path: &Path, _: &Value) -> Result<PathBuf> {
    if let Some((real, alias)) = home_alias()
        && let Ok(relative) = path.strip_prefix(real)
    {
        return Ok(alias.join(relative));
    }
    Ok(path.to_path_buf())
}
