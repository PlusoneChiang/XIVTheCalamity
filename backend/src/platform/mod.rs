pub mod environment;

pub fn gamemode_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::proton::gamemode_runner().is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use anyhow::Result;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use anyhow::ensure;
use serde_json::Value;
use std::path::Path;
#[cfg(not(target_os = "macos"))]
use std::path::PathBuf;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::{ffi::OsString, process::Command};

#[cfg(target_os = "linux")]
use linux::proton::build;
#[cfg(target_os = "macos")]
pub(crate) use macos::home_alias::effective_path;
#[cfg(target_os = "macos")]
pub use macos::home_alias::prepare_home_alias;
#[cfg(target_os = "macos")]
use macos::wine::build;

#[cfg(not(target_os = "macos"))]
pub(crate) fn effective_path(path: &Path, _: &Value) -> Result<PathBuf> {
    Ok(path.to_path_buf())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) fn command(
    data_dir: &Path,
    config: &Value,
    exe: &Path,
    arguments: Vec<OsString>,
) -> Result<Command> {
    let prefix = data_dir.join("wineprefix");
    ensure!(
        prefix.join("drive_c").is_dir(),
        "尚未初始化 Wine 相容層目錄。"
    );
    #[cfg(target_os = "macos")]
    return macos::wine::game_command(data_dir, config, exe, &prefix, arguments);

    #[cfg(target_os = "linux")]
    build(data_dir, config, exe, &prefix, arguments)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn flag(enabled: bool) -> &'static str {
    if enabled { "1" } else { "0" }
}
