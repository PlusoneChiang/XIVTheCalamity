use anyhow::Result;
use reqwest::Url;
use serde_json::{Value, json};
use std::{fs, path::Path};
use xivthecalamity::config;

use super::{Desktop, field, ok, unsupported};

pub(super) fn dispatch(
    state: &Desktop,
    method: &str,
    path: &str,
    url: &Url,
    body: &Value,
) -> Result<(u16, Value)> {
    let root = &state.root;
    let requested_profile = url
        .query_pairs()
        .find(|(k, _)| k == "profile")
        .map(|(_, v)| v.into_owned());
    let profile = || {
        requested_profile
            .clone()
            .map_or_else(|| config::active(root), Ok)
    };
    let response = match (method, path) {
        ("POST", "/api/storage/save" | "/api/storage/load" | "/api/storage/delete") => {
            let file = config::storage_path(root, field(body, "type")?)?;
            let _guard = state.config_write.lock().unwrap();
            match path {
                "/api/storage/save" => {
                    config::write(&file, &body["data"])?;
                    json!({"success":true})
                }
                "/api/storage/load" => json!({"success":true,"data":config::read(&file)?}),
                _ => {
                    if file.exists() {
                        fs::remove_file(file)?;
                    }
                    json!({"success":true})
                }
            }
        }
        ("GET", "/api/config") => ok(config::load(root, &profile()?)?),
        ("GET", "/api/config/global") => ok(config::global(root)?),
        ("GET", "/api/config/profiles") => ok(config::profiles(root)?),
        ("GET", "/api/config/path") => {
            ok(json!({"path":config::profile_dir(root,&profile()?)?.join("config.json")}))
        }
        ("PUT", "/api/config/dalamud") => {
            let Some(enabled) = body["enabled"].as_bool() else {
                return Ok((
                    400,
                    json!({"success":false,"error":{"code":"CONFIG_INVALID","message":"Dalamud 啟用狀態必須為布林值"}}),
                ));
            };
            let _guard = state.config_write.lock().unwrap();
            let value = config::set_dalamud_enabled(root, enabled)?;
            state.broadcast("config-updated", value.clone());
            ok(value)
        }
        ("PUT", "/api/config/global") => {
            let valid = body.as_object().is_some_and(|fields| {
                fields.iter().all(|(field, value)| match field.as_str() {
                    "gamePath" => value.is_string(),
                    "developmentMode" | "enablePreRelease" | "showDalamudTab" => value.is_boolean(),
                    _ => false,
                })
            }) && body["gamePath"]
                .as_str()
                .is_some_and(|game| game.is_empty() || Path::new(game).is_absolute());
            if !valid {
                return Ok((
                    400,
                    json!({"success":false,"error":{"code":"CONFIG_INVALID","message":"全域設定欄位無效，遊戲目錄必須為空或絕對路徑"}}),
                ));
            }
            let _guard = state.config_write.lock().unwrap();
            config::write(&root.join("global.json"), body)?;
            state.broadcast("config-updated", state.current_config()?);
            ok(body.clone())
        }
        ("PUT" | "PATCH", "/api/config") => {
            let patch = method == "PATCH";
            let update = match config::validate_profile_update(body, patch) {
                Ok(update) => update,
                Err(error) => {
                    return Ok((
                        400,
                        json!({"success":false,"error":{"code":"CONFIG_INVALID","message":error.to_string()}}),
                    ));
                }
            };
            let _guard = state.config_write.lock().unwrap();
            let name = profile()?;
            let value = config::save_profile_update(root, &name, update, patch)?;
            if name == config::active(root)? {
                state.broadcast("config-updated", value.clone());
            }
            ok(value)
        }
        ("POST", "/api/config/reset") => {
            let _guard = state.config_write.lock().unwrap();
            let name = profile()?;
            config::write(
                &config::profile_dir(root, &name)?.join("config.json"),
                &config::defaults(),
            )?;
            ok(config::load(root, &name)?)
        }
        ("POST", "/api/config/profiles") => {
            let _guard = state.config_write.lock().unwrap();
            config::create_profile(
                root,
                field(body, "name")?,
                body["copyDefault"].as_bool().unwrap_or(false),
            )?;
            ok(config::profiles(root)?)
        }
        ("POST", "/api/config/profiles/switch") => {
            let _guard = state.config_write.lock().unwrap();
            config::switch(root, field(body, "name")?)?;
            ok(state.current_config()?)
        }
        ("DELETE", path) if path.starts_with("/api/config/profiles/") => {
            let _guard = state.config_write.lock().unwrap();
            let name = &path["/api/config/profiles/".len()..];
            anyhow::ensure!(name != "default", "無法刪除預設設定檔");
            let target = config::profile_dir(root, name)?;
            if name == config::active(root)? {
                config::switch(root, "default")?;
            }
            if target.exists() {
                fs::remove_dir_all(target)?;
            }
            ok(config::profiles(root)?)
        }
        _ => return Ok(unsupported(method, path)),
    };
    Ok((200, response))
}
