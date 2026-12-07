use std::{
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::{settings::load, storage::write_bytes};

fn validate_profile(name: &str) -> Result<()> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric()) {
        bail!("設定檔名稱僅接受英數字");
    }
    Ok(())
}

pub fn active(root: &Path) -> Result<String> {
    let name = match fs::read_to_string(root.join("active_profile.txt")) {
        Ok(name) => name.trim().to_owned(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => "default".into(),
        Err(error) => return Err(error.into()),
    };
    validate_profile(&name)?;
    Ok(name)
}

pub fn profile_dir(root: &Path, name: &str) -> Result<PathBuf> {
    validate_profile(name)?;
    Ok(if name == "default" {
        root.to_path_buf()
    } else {
        root.join("profiles").join(name)
    })
}

pub fn switch(root: &Path, name: &str) -> Result<()> {
    let dir = profile_dir(root, name)?;
    if name != "default" && !dir.is_dir() {
        bail!("找不到設定檔");
    }
    write_bytes(&root.join("active_profile.txt"), name.as_bytes())
}

pub fn create_profile(root: &Path, name: &str, copy_default: bool) -> Result<()> {
    anyhow::ensure!(name != "default", "預設設定檔已存在");
    let directory = profile_dir(root, name)?;
    fs::create_dir_all(&directory)?;
    if copy_default {
        for name in [
            "config.json",
            "ffxivConfig",
            "dalamud/config",
            "dalamud/installedPlugins",
        ] {
            let destination = directory.join(name);
            if !destination.exists() {
                copy_profile_data(&root.join(name), &destination)?;
            }
        }
    }
    Ok(())
}

fn copy_profile_data(source: &Path, destination: &Path) -> Result<()> {
    let metadata = match fs::symlink_metadata(source) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if metadata.is_symlink() {
        bail!("設定檔範本含符號連結");
    }
    if metadata.is_dir() {
        fs::create_dir_all(destination)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_profile_data(&entry.path(), &destination.join(entry.file_name()))?;
        }
    } else if metadata.is_file() {
        fs::create_dir_all(destination.parent().context("找不到設定檔資料目錄")?)?;
        fs::copy(source, destination)?;
    }
    Ok(())
}

pub(super) fn profile_names(root: &Path) -> Result<Vec<String>> {
    let mut names = vec!["default".to_owned()];
    match fs::read_dir(root.join("profiles")) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                if entry.file_type()?.is_dir()
                    && let Ok(name) = entry.file_name().into_string()
                    && name != "default"
                    && validate_profile(&name).is_ok()
                {
                    names.push(name);
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    names[1..].sort();
    Ok(names)
}

pub fn profiles(root: &Path) -> Result<Value> {
    let mut profiles = Vec::new();
    for name in profile_names(root)? {
        profiles.push(json!({"name":name,"description":load(root, &name)?["launcher"]["description"].as_str().unwrap_or("")}));
    }
    Ok(json!({"active":active(root)?,"profiles":profiles}))
}
