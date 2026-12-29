use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::{
    profiles::{active, profile_dir, profile_names},
    storage::{read, write},
};

pub(super) const COMPATIBILITY_SECTIONS: [&str; 2] = ["wine", "protonGe"];
pub(crate) const WINE_X86_64: &str = "ffxiv-wine-12.0-rc3-x86_64";
pub(crate) const WINE_ARM64EC: &str = "ffxiv-wine-12.0-rc3-arm64ec";

pub(super) fn parse_wine_runtime_id(id: &str) -> Option<&'static str> {
    match id {
        WINE_X86_64 | "ffxiv-wine-11.23-x86_64" | "winecx-11.17" | "winecx-12.0-rc1-x86_64" => {
            Some(WINE_X86_64)
        }
        WINE_ARM64EC | "ffxiv-wine-11.23-arm64ec" | "winecx-12.0-rc1-arm64ec" => Some(WINE_ARM64EC),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn wine_runtime_id(wine: &Value) -> &'static str {
    wine["runtime"]
        .as_str()
        .and_then(parse_wine_runtime_id)
        .unwrap_or(WINE_X86_64)
}

pub(super) const MANAGED_PLUGIN_REPO_URL: &str = concat!(
    "https://raw.githubusercontent.com/yanmucorp/PluginDistD17/refs/heads/main/pluginmaster.json;",
    "https://raw.githubusercontent.com/cycleapple/DalamudPlugins-TW/main/repo.json;",
    "https://raw.githubusercontent.com/cycleapple/DalamudPlugins-TW-API13-Extended/main/repo.json"
);

pub fn defaults() -> Value {
    json!({
        "game": {"gamePath":"", "gameSetupDeferred":false, "region":"TraditionalChinese"},
        "launcher":{"language":"zh-TW","theme":"dark","encryptedArguments":true,"nonZeroExitError":true,"exitWithGame":true,"description":""},
        "wine": if cfg!(target_os = "macos") { json!({"runtime":WINE_X86_64,"metalFxSpatialFactor":2.0,"hudScale":1.0,"maxFramerate":60,"msync":true,"gameModeLoaderEnabled":true}) } else { Value::Null },
        "protonGe": if cfg!(target_os = "linux") { json!({"esyncEnabled":true,"fsyncEnabled":true,"launchOptions":"%command%"}) } else { Value::Null },
        "dalamud":{"enabled":false,"injectDelay":5000,"useEntryPoint":true,"pluginRepoUrl":MANAGED_PLUGIN_REPO_URL}
    })
}

fn normalize_update_channel(global: &mut Value) {
    if global["developmentMode"] != true && global["enablePreRelease"] == true {
        global["enablePreRelease"] = json!(false);
    }
}

pub fn global(root: &Path) -> Result<Value> {
    let mut settings = read_global(root)?;
    normalize_update_channel(&mut settings);
    Ok(settings)
}

fn read_global(root: &Path) -> Result<Value> {
    if let Some(mut value) = read(&root.join("global.json"))? {
        anyhow::ensure!(value.is_object(), "全域設定格式無效");
        if value.get("gameSetupDeferred").is_none() {
            value["gameSetupDeferred"] = json!(false);
        }
        return Ok(value);
    }
    let legacy = read(&profile_dir(root, &active(root)?)?.join("config.json"))?.unwrap_or_default();
    Ok(json!({
        "gamePath":legacy["game"]["gamePath"].as_str().unwrap_or(""),
        "gameSetupDeferred":false,
        "developmentMode":legacy["launcher"]["developmentMode"].as_bool().unwrap_or(false),
        "enablePreRelease":legacy["launcher"]["enablePreRelease"].as_bool().unwrap_or(false),
        "showDalamudTab":legacy["launcher"]["showDalamudTab"].as_bool().unwrap_or(false)
    }))
}

pub fn save_global_update(root: &Path, mut update: Value) -> Result<Value> {
    let previous = global(root)?;
    normalize_update_channel(&mut update);
    if update["gamePath"]
        .as_str()
        .is_some_and(|path| !path.is_empty())
    {
        update["gameSetupDeferred"] = json!(false);
    } else if update.get("gameSetupDeferred").is_none() {
        update["gameSetupDeferred"] = previous["gameSetupDeferred"].clone();
    }
    for section in COMPATIBILITY_SECTIONS {
        if update.get(section).is_none()
            && let Some(value) = previous.get(section)
        {
            update[section] = value.clone();
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(wine) = update.get_mut("wine").filter(|wine| wine.is_object()) {
        wine["runtime"] = json!(wine_runtime_id(wine));
    }
    if update["developmentMode"].as_bool() != Some(true) {
        if previous["developmentMode"].as_bool() == Some(true) {
            for name in profile_names(root)? {
                let path = profile_dir(root, &name)?.join("config.json");
                if let Some(mut profile) = read(&path)?
                    && profile["dalamud"]["useLatestPreRelease"].as_bool() == Some(true)
                {
                    profile["dalamud"]["useLatestPreRelease"] = json!(false);
                    write(&path, &profile)?;
                }
            }
        }
    }
    write(&root.join("global.json"), &update)?;
    Ok(update)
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
    let fields = stored.as_object_mut().context("設定檔格式無效")?;
    if let Some(wine) = fields.get_mut("wine").and_then(Value::as_object_mut) {
        wine.remove("runtime");
    }
    let global = global(root)?;
    for section in COMPATIBILITY_SECTIONS {
        if let Some(value) = global.get(section).filter(|value| value.is_object()) {
            fields.insert(section.into(), value.clone());
        } else if fields.get(section).is_some_and(Value::is_null) {
            fields.remove(section);
        }
    }
    merge(&mut config, stored);
    for section in ["game", "launcher"] {
        anyhow::ensure!(config[section].is_object(), "設定檔欄位格式無效");
    }
    config["game"]["gamePath"] = global["gamePath"].clone();
    config["game"]["gameSetupDeferred"] = global["gameSetupDeferred"].clone();
    for key in ["developmentMode", "enablePreRelease", "showDalamudTab"] {
        config["launcher"][key] = global[key].clone();
    }
    apply_managed_fields(&mut config);
    #[cfg(target_os = "macos")]
    if let Some(wine) = config.get_mut("wine").filter(|wine| wine.is_object()) {
        wine["runtime"] = json!(wine_runtime_id(wine));
    }
    if global["developmentMode"].as_bool() != Some(true) {
        config["dalamud"]["useLatestPreRelease"] = json!(false);
    }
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
        // Preserve legacy fallback values when replacing the profile settings.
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
        for section in COMPATIBILITY_SECTIONS {
            if let Some(value) = previous.get(section) {
                stored[section] = value.clone();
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
