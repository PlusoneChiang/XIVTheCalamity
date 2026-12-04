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

const MANAGED_PLUGIN_REPO_URL: &str = concat!(
    "https://raw.githubusercontent.com/yanmucorp/PluginDistD17/refs/heads/main/pluginmaster.json;",
    "https://raw.githubusercontent.com/cycleapple/DalamudPlugins-TW/main/repo.json;",
    "https://raw.githubusercontent.com/cycleapple/DalamudPlugins-TW-API13-Extended/main/repo.json"
);

pub fn defaults() -> Value {
    json!({
        "game": {"gamePath":"", "region":"TraditionalChinese"},
        "launcher":{"language":"zh-TW","theme":"dark","encryptedArguments":true,"nonZeroExitError":true,"exitWithGame":true,"description":""},
        "wine": if cfg!(target_os = "macos") { json!({"metalFxSpatialFactor":2.0,"hudScale":1.0,"maxFramerate":60,"msync":true,"gameModeLoaderEnabled":true}) } else { Value::Null },
        "protonGe": if cfg!(target_os = "linux") { json!({"esyncEnabled":true,"fsyncEnabled":true,"launchOptions":"%command%"}) } else { Value::Null },
        "dalamud":{"enabled":false,"injectDelay":5000,"useEntryPoint":true,"pluginRepoUrl":MANAGED_PLUGIN_REPO_URL}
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
    let stored =
        read(&profile_dir(root, profile)?.join("config.json"))?.unwrap_or_else(|| json!({}));
    effective_config(root, stored)
}

fn effective_config(root: &Path, mut stored: Value) -> Result<Value> {
    let mut config = defaults();
    anyhow::ensure!(stored.is_object(), "設定檔格式無效");
    if cfg!(target_os = "macos") && stored["wine"].is_null() {
        stored.as_object_mut().unwrap().remove("wine");
    }
    merge(&mut config, stored);
    let global = global(root)?;
    for section in ["game", "launcher"] {
        anyhow::ensure!(config[section].is_object(), "設定檔欄位格式無效");
    }
    config["game"]["gamePath"] = global["gamePath"].clone();
    for key in ["developmentMode", "enablePreRelease", "showDalamudTab"] {
        config["launcher"][key] = global[key].clone();
    }
    apply_managed_fields(&mut config);
    Ok(config)
}

fn apply_managed_fields(config: &mut Value) {
    if !config["dalamud"].is_object() {
        config["dalamud"] = json!({});
    }
    config["dalamud"]["pluginRepoUrl"] = json!(MANAGED_PLUGIN_REPO_URL);
}

pub fn validate_profile_update(body: &Value, patch: bool) -> Result<Value> {
    let mut update = body.as_object().context("設定格式無效")?.clone();
    for (section, value) in &mut update {
        if matches!(section.as_str(), "wine" | "protonGe") && value.is_null() {
            continue;
        }
        let fields = value
            .as_object_mut()
            .with_context(|| format!("{section} 必須是物件"))?;
        for (field, value) in fields.iter() {
            let valid = match (section.as_str(), field.as_str()) {
                ("game", "gamePath") => !patch && value.is_string(),
                ("launcher", "developmentMode" | "enablePreRelease" | "showDalamudTab") => {
                    !patch && value.is_boolean()
                }
                ("game", "region") => value.as_str() == Some("TraditionalChinese"),
                ("launcher", "language" | "theme" | "description")
                | ("wine" | "protonGe", "wineDebug")
                | ("protonGe", "launchOptions")
                | ("dalamud", "pluginRepoUrl") => value.is_string(),
                ("launcher", "encryptedArguments" | "nonZeroExitError" | "exitWithGame")
                | ("dalamud", "enabled" | "safeMode" | "useEntryPoint" | "useLatestPreRelease")
                | (
                    "wine",
                    "metalFxSpatialEnabled"
                    | "metal3PerformanceOverlay"
                    | "nativeResolution"
                    | "gameModeLoaderEnabled"
                    | "msync"
                    | "useHomeAlias"
                    | "leftOptionIsAlt"
                    | "rightOptionIsAlt"
                    | "leftCommandIsCtrl"
                    | "rightCommandIsCtrl"
                    | "fsyncEnabled",
                )
                | (
                    "protonGe",
                    "dxvkHudEnabled"
                    | "esyncEnabled"
                    | "fsyncEnabled"
                    | "gameModeEnabled"
                    | "wineAlsaSpacialEnabled"
                    | "useProtonOptiscaler"
                    | "useProtonDiscordBridge",
                ) => value.is_boolean(),
                ("wine", "metalFxSpatialFactor") => value
                    .as_f64()
                    .is_some_and(|factor| (1.0..=4.0).contains(&factor)),
                ("wine", "hudScale") => value.is_number(),
                ("wine", "maxFramerate") => {
                    value.as_i64().is_some_and(|fps| (30..=240).contains(&fps))
                }
                ("dalamud", "injectDelay") => value
                    .as_i64()
                    .is_some_and(|delay| (0..=30_000).contains(&delay)),
                ("protonGe", "maxFramerate") => is_i32(value),
                ("protonGe", "wineAlsaChannels") => value.is_null() || is_i32(value),
                ("protonGe", "extraEnvironmentVariables") => value
                    .as_object()
                    .is_some_and(|map| map.values().all(Value::is_string)),
                _ => false,
            };
            anyhow::ensure!(valid, "設定欄位不支援或值無效：{section}.{field}");
        }
        match section.as_str() {
            "game" => {
                fields.remove("gamePath");
            }
            "launcher" => {
                for field in ["developmentMode", "enablePreRelease", "showDalamudTab"] {
                    fields.remove(field);
                }
            }
            "wine" | "protonGe" | "dalamud" | "discordRpc" => {}
            _ => bail!("不支援的設定區段：{section}"),
        }
    }
    Ok(Value::Object(update))
}

fn is_i32(value: &Value) -> bool {
    value
        .as_i64()
        .is_some_and(|number| i32::try_from(number).is_ok())
}

pub fn save_profile_update(
    root: &Path,
    profile: &str,
    update: Value,
    patch: bool,
) -> Result<Value> {
    let file = profile_dir(root, profile)?.join("config.json");
    let previous = read(&file)?.unwrap_or_else(|| json!({}));
    let mut stored = if patch {
        previous
    } else {
        // 保留舊版設定檔中的全域值，供尚未建立 global.json 的使用者讀取。
        let mut stored = json!({});
        for (section, field) in [
            ("game", "gamePath"),
            ("launcher", "developmentMode"),
            ("launcher", "enablePreRelease"),
            ("launcher", "showDalamudTab"),
        ] {
            if let Some(value) = previous[section].get(field) {
                stored[section][field] = value.clone();
            }
        }
        stored
    };
    merge(&mut stored, update);
    anyhow::ensure!(stored.is_object(), "設定檔格式無效");
    apply_managed_fields(&mut stored);
    let effective = effective_config(root, stored.clone())?;
    write(&file, &stored)?;
    Ok(effective)
}

pub fn set_dalamud_enabled(root: &Path, enabled: bool) -> Result<Value> {
    let profile = active(root)?;
    let mut global = global(root)?;
    let mut config = load(root, &profile)?;
    let was_enabled = config["dalamud"]["enabled"].as_bool().unwrap_or(false);
    let update_enabled =
        |enabled| save_profile_update(root, &profile, json!({"dalamud":{"enabled":enabled}}), true);
    if was_enabled != enabled {
        config = update_enabled(enabled)?;
    }
    if global["showDalamudTab"].as_bool() != Some(enabled) {
        global["showDalamudTab"] = json!(enabled);
        if let Err(error) = write(&root.join("global.json"), &global) {
            if was_enabled != enabled {
                update_enabled(was_enabled).with_context(|| {
                    format!("分頁設定儲存失敗（{error:#}），也無法還原 Dalamud 設定")
                })?;
            }
            return Err(error);
        }
    }
    config["launcher"]["showDalamudTab"] = json!(enabled);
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
    fn dalamud_toggle_updates_active_profile_and_global_tab() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        write(
            &root.join("config.json"),
            &json!({"dalamud":{"enabled":true}}),
        )
        .unwrap();
        create_profile(root, "Raid", false).unwrap();
        switch(root, "Raid").unwrap();
        let profile = profile_dir(root, "Raid").unwrap();
        write(
            &profile.join("config.json"),
            &json!({"game":{"gamePath":"/game"},"dalamud":{"safeMode":true},"wineCompat":{"leftOptionIsAlt":true}}),
        )
        .unwrap();

        for enabled in [true, false] {
            let updated = set_dalamud_enabled(root, enabled).unwrap();
            assert_eq!(updated["launcher"]["showDalamudTab"], enabled);
            assert_eq!(global(root).unwrap()["showDalamudTab"], enabled);
            assert_eq!(global(root).unwrap()["gamePath"], "/game");
            let saved = load(root, "Raid").unwrap();
            assert_eq!(saved["dalamud"]["enabled"], enabled);
            assert_eq!(saved["dalamud"]["safeMode"], true);
            assert_eq!(saved["wineCompat"]["leftOptionIsAlt"], true);
            assert_eq!(load(root, "default").unwrap()["dalamud"]["enabled"], true);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_game_mode_loader_defaults_on_and_can_be_disabled() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let file = root.join("config.json");
        for old_config in [json!({}), json!({"wine":null})] {
            write(&file, &old_config).unwrap();
            assert_eq!(
                load(root, "default").unwrap()["wine"]["gameModeLoaderEnabled"],
                true
            );
        }
        let update =
            validate_profile_update(&json!({"wine":{"gameModeLoaderEnabled":false}}), false)
                .unwrap();
        save_profile_update(root, "default", update, false).unwrap();
        assert_eq!(
            load(root, "default").unwrap()["wine"]["gameModeLoaderEnabled"],
            false
        );
        assert!(
            validate_profile_update(&json!({"wine":{"gameModeLoaderEnabled":"false"}}), false)
                .is_err()
        );
    }

    #[test]
    fn patch_preserves_omitted_fields_and_rejects_invalid_changes() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let file = profile_dir(root, "default").unwrap().join("config.json");
        write(
            &file,
            &json!({"wine":{"maxFramerate":120}, "dalamud":{"pluginRepoUrl":"legacy"}}),
        )
        .unwrap();
        let update = validate_profile_update(
            &json!({
                "wine":{"nativeResolution":true},
                "dalamud":{"pluginRepoUrl":"custom"}
            }),
            true,
        )
        .unwrap();
        let saved = save_profile_update(root, "default", update, true).unwrap();
        assert_eq!(saved["wine"]["nativeResolution"], true);
        assert_eq!(saved["wine"]["maxFramerate"], 120);
        assert_eq!(saved["dalamud"]["pluginRepoUrl"], MANAGED_PLUGIN_REPO_URL);
        assert_eq!(
            read(&file).unwrap().unwrap()["dalamud"]["pluginRepoUrl"],
            MANAGED_PLUGIN_REPO_URL
        );
        assert!(
            validate_profile_update(&json!({"wine":{"nativeResolution":"true"}}), true).is_err()
        );
        assert!(validate_profile_update(&json!({"game":{"gamePath":"/new"}}), true).is_err());
        assert!(
            validate_profile_update(&json!({"launcher":{"developmentMode":true}}), true).is_err()
        );
    }

    #[test]
    fn profile_put_accepts_game_path_echo_without_changing_legacy_global_value() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let file = profile_dir(root, "default").unwrap().join("config.json");
        write(
            &file,
            &json!({"game":{"gamePath":"/original"},"dalamud":{"pluginRepoUrl":"old"}}),
        )
        .unwrap();
        assert_eq!(
            load(root, "default").unwrap()["dalamud"]["pluginRepoUrl"],
            MANAGED_PLUGIN_REPO_URL
        );
        let update = validate_profile_update(&json!({
            "game":{"gamePath":"/ignored","region":"TraditionalChinese"},
            "launcher":{"theme":"dark"},
            "wine":{"fsyncEnabled":true,"metalFxSpatialFactor":2.0},
            "protonGe":{"wineAlsaChannels":null,"extraEnvironmentVariables":{"WINEDEBUG":"-all"}},
            "discordRpc":{},
            "dalamud":{"pluginRepoUrl":""}
        }), false).unwrap();
        let saved = save_profile_update(root, "default", update, false).unwrap();
        assert_eq!(saved["game"]["gamePath"], "/original");
        assert_eq!(saved["dalamud"]["pluginRepoUrl"], MANAGED_PLUGIN_REPO_URL);
        assert_eq!(global(root).unwrap()["gamePath"], "/original");
    }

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
