use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::{
    profiles::{active, profile_dir},
    storage::{read, write},
};

pub(super) const MANAGED_PLUGIN_REPO_URL: &str = concat!(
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
