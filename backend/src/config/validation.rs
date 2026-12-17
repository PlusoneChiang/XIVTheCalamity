use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::settings::{COMPATIBILITY_SECTIONS, parse_wine_runtime_id};

pub fn validate_global_update(body: &Value) -> Result<()> {
    let fields = body.as_object().context("全域設定格式無效")?;
    anyhow::ensure!(
        body["gamePath"]
            .as_str()
            .is_some_and(|path| path.is_empty() || Path::new(path).is_absolute()),
        "遊戲目錄必須為空或絕對路徑"
    );
    for (field, value) in fields {
        let valid = match field.as_str() {
            "gamePath" => true,
            "developmentMode" | "enablePreRelease" | "showDalamudTab" | "gameSetupDeferred" => {
                value.is_boolean()
            }
            "wine" | "protonGe" => {
                if !value.is_null() {
                    validate_fields(field, value, false)?;
                }
                true
            }
            _ => false,
        };
        anyhow::ensure!(valid, "全域設定欄位無效：{field}");
    }
    Ok(())
}

pub fn validate_profile_update(body: &Value, patch: bool) -> Result<Value> {
    let mut update = body.as_object().context("設定格式無效")?.clone();
    for section in COMPATIBILITY_SECTIONS {
        update.remove(section);
    }
    for (section, value) in &mut update {
        validate_fields(section, value, patch)?;
        let fields = value.as_object_mut().unwrap();
        match section.as_str() {
            "game" => {
                fields.remove("gamePath");
                fields.remove("gameSetupDeferred");
            }
            "launcher" => {
                for field in ["developmentMode", "enablePreRelease", "showDalamudTab"] {
                    fields.remove(field);
                }
            }
            "dalamud" | "discordRpc" => {}
            _ => bail!("不支援的設定區段：{section}"),
        }
    }
    Ok(Value::Object(update))
}

fn validate_fields(section: &str, value: &Value, patch: bool) -> Result<()> {
    let fields = value
        .as_object()
        .with_context(|| format!("{section} 必須是物件"))?;
    for (field, value) in fields {
        let valid = match (section, field.as_str()) {
            ("game", "gamePath") => !patch && value.is_string(),
            ("game", "gameSetupDeferred") => !patch && value.is_boolean(),
            ("launcher", "developmentMode" | "enablePreRelease" | "showDalamudTab") => {
                !patch && value.is_boolean()
            }
            ("game", "region") => value.as_str() == Some("TraditionalChinese"),
            ("launcher", "language" | "theme" | "description")
            | ("wine" | "protonGe", "wineDebug")
            | ("protonGe", "launchOptions")
            | ("dalamud", "pluginRepoUrl") => value.is_string(),
            ("wine", "runtime") => value.as_str().and_then(parse_wine_runtime_id).is_some(),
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
            ("wine", "maxFramerate") => value.as_i64().is_some_and(|fps| (30..=240).contains(&fps)),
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
    Ok(())
}

fn is_i32(value: &Value) -> bool {
    value
        .as_i64()
        .is_some_and(|number| i32::try_from(number).is_ok())
}
