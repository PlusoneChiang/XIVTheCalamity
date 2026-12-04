use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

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

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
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

pub fn defaults() -> Value {
    json!({
        "game": {"gamePath":"", "region":"TraditionalChinese"},
        "launcher":{"language":"zh-TW","theme":"dark","encryptedArguments":true,"nonZeroExitError":true,"exitWithGame":true,"description":""},
        "wine": if cfg!(target_os = "macos") { json!({"metalFxSpatialFactor":2.0,"hudScale":1.0,"maxFramerate":60,"msync":true}) } else { Value::Null },
        "protonGe": if cfg!(target_os = "linux") { json!({"esyncEnabled":true,"fsyncEnabled":true,"launchOptions":"%command%"}) } else { Value::Null },
        "dalamud":{"enabled":false,"injectDelay":5000,"useEntryPoint":true}
    })
}

pub fn global(root: &Path) -> Result<Value> {
    if let Some(value) = read(&root.join("global.json"))? {
        anyhow::ensure!(value.is_object(), "全域設定格式無效");
        return Ok(value);
    }
    let legacy = read(&profile_dir(root, &active(root)?)?.join("config.json"))?.unwrap_or_default();
    Ok(json!({
        "gamePath":legacy["game"]["gamePath"].as_str().unwrap_or(""),
        "developmentMode":legacy["launcher"]["developmentMode"].as_bool().unwrap_or(false),
        "enablePreRelease":legacy["launcher"]["enablePreRelease"].as_bool().unwrap_or(false),
        "showDalamudTab":legacy["launcher"]["showDalamudTab"].as_bool().unwrap_or(false)
    }))
}

pub fn merge(target: &mut Value, update: Value) {
    match (target, update) {
        (Value::Object(target), Value::Object(update)) => {
            for (key, value) in update {
                merge(target.entry(key).or_insert(Value::Null), value);
            }
        }
        (target, update) => *target = update,
    }
}

pub fn load(root: &Path, profile: &str) -> Result<Value> {
    let mut config = defaults();
    if let Some(stored) = read(&profile_dir(root, profile)?.join("config.json"))? {
        anyhow::ensure!(stored.is_object(), "設定檔格式無效");
        merge(&mut config, stored);
    }
    let global = global(root)?;
    for section in ["game", "launcher"] {
        anyhow::ensure!(config[section].is_object(), "設定檔欄位格式無效");
    }
    config["game"]["gamePath"] = global["gamePath"].clone();
    for key in ["developmentMode", "enablePreRelease", "showDalamudTab"] {
        config["launcher"][key] = global[key].clone();
    }
    Ok(config)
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

pub fn profiles(root: &Path) -> Result<Value> {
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
    let mut profiles = Vec::new();
    for name in names {
        profiles.push(json!({"name":name,"description":load(root, &name)?["launcher"]["description"].as_str().unwrap_or("")}));
    }
    Ok(json!({"active":active(root)?,"profiles":profiles}))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_values_override_profile_and_paths_stay_in_root() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        write(
            &profile_dir(root, "test").unwrap().join("config.json"),
            &json!({"game":{"gamePath":"old"},"launcher":{"description":"test"}}),
        )
        .unwrap();
        write(
            &root.join("global.json"),
            &json!({"gamePath":"new","developmentMode":true}),
        )
        .unwrap();
        switch(root, "test").unwrap();
        let config = load(root, &active(root).unwrap()).unwrap();
        assert_eq!(config["game"]["gamePath"], "new");
        assert_eq!(config["launcher"]["description"], "test");
        assert!(profile_dir(root, "../test").is_err());
        write(
            &root.join("ffxivConfig").join("test.json"),
            &json!({"test":true}),
        )
        .unwrap();
        create_profile(root, "copied", true).unwrap();
        let copied = profile_dir(root, "copied")
            .unwrap()
            .join("ffxivConfig/test.json");
        assert_eq!(read(&copied).unwrap(), Some(json!({"test":true})));
    }
}
