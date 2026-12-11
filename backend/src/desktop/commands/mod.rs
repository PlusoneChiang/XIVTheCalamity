mod app;
mod config;
mod game;
mod updater;

use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::{Manager, WebviewWindow, ipc::Channel};
use xivthecalamity::{dalamud, discord, game as game_service, news, platform::environment};

use super::{Desktop, ipc::Message, restart::restart_after_response};

fn ok(data: Value) -> Value {
    json!({"success":true,"data":data})
}

fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value[name]
        .as_str()
        .filter(|s| !s.is_empty())
        .with_context(|| format!("缺少欄位 {name}"))
}

fn game_path(config: &Value) -> Result<&Path> {
    Ok(Path::new(field(&config["game"], "gamePath")?))
}

fn unsupported(method: &str, path: &str) -> (u16, Value) {
    (
        501,
        json!({"success":false,"error":{"code":"NOT_IMPLEMENTED","message":format!("Rust 後端尚未移植 {method} {path}")}}),
    )
}

pub(super) fn dispatch_route(
    state: &Desktop,
    window: &WebviewWindow,
    message: &Message,
    channel: &Channel<Value>,
    cancel: &AtomicBool,
) -> Result<(u16, Value)> {
    let raw_path = message.path.as_deref().context("缺少命令路徑")?;
    anyhow::ensure!(raw_path.starts_with("/api/"), "無效的命令路徑");
    let url = reqwest::Url::parse(&format!("http://ipc.invalid{raw_path}"))?;
    let path = url.path().trim_end_matches('/');
    let method = message.method.as_deref().unwrap_or("GET");
    let body = &message.body;
    let root = &state.root;
    let mut event = |name: &str, data| message.send(channel, "event", 200, Some(name), data);
    if path == "/api/config"
        || path.starts_with("/api/config/")
        || path.starts_with("/api/storage/")
    {
        return config::dispatch(state, method, path, &url, body);
    }
    if (method, path) == ("POST", "/api/window/login-ready") {
        anyhow::ensure!(
            window.url()?.path() == "/login.html",
            "僅登入頁可顯示主視窗"
        );
        state.show_main_window(window)?;
        return Ok((200, ok(Value::Null)));
    }
    if path.starts_with("/api/app/")
        || path.starts_with("/api/window/")
        || path.starts_with("/api/shell/")
    {
        return app::dispatch(window, root, method, path, body);
    }
    if path.starts_with("/api/game/")
        || matches!(
            (method, path),
            ("GET", "/api/update/version" | "/api/update/install")
        )
    {
        return game::dispatch(state, window, method, &url, message, cancel, &mut event);
    }
    if path.starts_with("/api/update/") {
        return updater::dispatch(state, window, method, path);
    }

    let prerelease = || -> Result<bool> {
        let config = state.current_config()?;
        if config["launcher"]["developmentMode"].as_bool() != Some(true) {
            return Ok(false);
        }
        match url
            .query_pairs()
            .find(|(key, _)| key == "useLatestPreRelease")
        {
            Some((_, value)) => Ok(value.parse::<bool>()?),
            None => Ok(config["dalamud"]["useLatestPreRelease"]
                .as_bool()
                .unwrap_or(false)),
        }
    };
    let response = match (method, path) {
        ("POST", "/api/events/broadcast") => {
            state.broadcast(field(body, "eventName")?, body["data"].clone());
            Value::Null
        }
        ("GET", "/api/dalamud/status") => ok(dalamud::status(&state.http, root, prerelease()?)),
        ("GET", "/api/dalamud/paths") => ok(dalamud::paths(
            root,
            &xivthecalamity::config::active(root)?,
            prerelease()?,
        )?),
        ("GET", "/api/dalamud/update-stream") => {
            anyhow::ensure!(message.kind == "stream", "Dalamud 更新需要進度通道");
            let _guard = UpdateGuard::claim(&state.dalamud_updating, "Dalamud 更新正在執行")?;
            dalamud::install(&state.http, root, prerelease()?, cancel, event)?;
            Value::Null
        }
        ("GET", "/api/discord-rpc/status") => ok(discord::status(root)),
        ("POST", "/api/discord-rpc/install" | "/api/discord-rpc/remove") => {
            #[cfg(target_os = "macos")]
            let _guard = state.lock_ready_wine()?;
            if path.ends_with("/install") {
                ok(discord::install(root)?)
            } else {
                ok(discord::remove(root)?)
            }
        }
        ("GET", "/api/environment/initialize") => {
            anyhow::ensure!(message.kind == "stream", "環境初始化需要進度通道");
            #[cfg(target_os = "macos")]
            let guard = {
                let mut games = state.games.lock().unwrap();
                for game in games.values_mut() {
                    anyhow::ensure!(
                        game.exit_code()?.is_some(),
                        "請先關閉遊戲，再切換 Wine 版本。"
                    );
                }
                UpdateGuard::claim(&state.environment_preparing, "遊戲環境正在準備")?
            };
            #[cfg(not(target_os = "macos"))]
            let guard = UpdateGuard::claim(&state.environment_preparing, "遊戲環境正在準備")?;
            let result = environment::initialize(
                &state.http,
                root,
                &state.current_config()?,
                cancel,
                &mut event,
            );
            drop(guard);
            match result {
                Ok(key) => event(
                    "complete",
                    json!({"stage":"complete","messageKey":key,"percentage":100,"isComplete":true}),
                ),
                Err(_) if cancel.load(Ordering::Acquire) => {
                    event("cancelled", json!({"message":"已取消環境準備"}));
                }
                Err(error) => {
                    let Some(error) = error.downcast_ref::<environment::EnvironmentError>() else {
                        return Err(error);
                    };
                    event(
                        "error",
                        json!({"errorMessageKey":error.key,"code":error.code,"message":error.to_string()}),
                    );
                }
            }
            Value::Null
        }
        ("POST", "/api/environment/install-rosetta") => environment::install_rosetta()?,
        ("POST", "/api/environment/restart") => {
            anyhow::ensure!(environment::rosetta_available(), "Rosetta 尚未準備完成");
            restart_after_response(window.app_handle())?;
            ok(Value::Null)
        }
        ("POST", "/api/wine/apply-settings") => {
            let config = state.current_config()?;
            #[cfg(target_os = "macos")]
            {
                let _lock = state.games.lock().unwrap();
                if state.environment_preparing.load(Ordering::Acquire)
                    || environment::ensure_wine_ready(root, &config).is_err()
                {
                    return Ok((200, json!({"success":true,"wineRuntimePending":true})));
                }
                environment::apply_settings(root, &config)?
            }
            #[cfg(not(target_os = "macos"))]
            environment::apply_settings(root, &config)?
        }
        ("POST", route)
            if route.starts_with("/api/wine/launch/")
                || route.starts_with("/api/environment/launch-tool/") =>
        {
            #[cfg(target_os = "macos")]
            let _guard = state.lock_ready_wine()?;
            environment::launch_tool(
                root,
                &state.current_config()?,
                route.rsplit('/').next().unwrap(),
            )?
        }
        ("GET", "/api/news") => ok(news::fetch(&state.http)?),
        ("POST", "/api/auth/login") => {
            ok(game_service::login(&game_service::login_client()?, body)?)
        }
        _ => return Ok(unsupported(method, path)),
    };
    Ok((200, response))
}

#[cfg(target_os = "macos")]
impl Desktop {
    fn lock_ready_wine(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, std::collections::HashMap<String, super::TrackedGame>>>
    {
        let games = self.games.lock().unwrap();
        anyhow::ensure!(
            !self.environment_preparing.load(Ordering::Acquire),
            "遊戲環境正在準備"
        );
        environment::ensure_wine_ready(&self.root, &self.current_config()?)?;
        Ok(games)
    }
}

struct UpdateGuard<'a>(&'a AtomicBool);

impl<'a> UpdateGuard<'a> {
    fn claim(flag: &'a AtomicBool, reason: &str) -> Result<Self> {
        anyhow::ensure!(
            flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok(),
            "{reason}"
        );
        Ok(Self(flag))
    }
}
impl Drop for UpdateGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
