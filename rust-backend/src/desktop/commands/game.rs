use anyhow::Result;
use reqwest::Url;
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use xivthecalamity::{
    config, discord,
    game::{
        self,
        process::{ffxiv_pid, find_ffxiv_pid},
        update,
    },
};

use super::{Desktop, Message, UpdateGuard, game_path, ok, unsupported};

pub(super) fn dispatch(
    state: &Desktop,
    method: &str,
    path: &str,
    url: &Url,
    message: &Message,
    cancel: &AtomicBool,
    event: &mut dyn FnMut(&str, Value),
) -> Result<(u16, Value)> {
    let root = &state.root;
    let body = &message.body;
    let response = match (method, path) {
        ("GET", "/api/update/version") => {
            ok(update::versions(game_path(&state.current_config()?)?)?)
        }
        ("GET", "/api/update/install") => {
            anyhow::ensure!(message.kind == "stream", "遊戲更新需要進度通道");
            let selected = state.current_config()?;
            let game = game_path(&selected)?;
            if let Some((_, path)) = url.query_pairs().find(|(k, _)| k == "gamePath") {
                anyhow::ensure!(Path::new(path.as_ref()) == game, "遊戲目錄已變更");
            }
            let mut child = state.child.lock().unwrap();
            if let Some(existing) = child.as_mut() {
                anyhow::ensure!(existing.try_wait()?.is_some(), "遊戲仍在執行");
            }
            anyhow::ensure!(ffxiv_pid().is_none(), "請先關閉執行中的 FFXIV");
            let _guard = UpdateGuard::claim(&state.updating, "遊戲更新正在執行")?;
            drop(child);
            let result = update::install(&state.http, game, cancel, &mut *event);
            if let Err(error) = result {
                if cancel.load(Ordering::Acquire) {
                    event("cancelled", json!({"message":"已取消更新"}));
                } else {
                    return Err(error);
                }
            }
            Value::Null
        }
        ("POST", "/api/game/launch" | "/api/game/fake-launch") => {
            let mut child = state.child.lock().unwrap();
            anyhow::ensure!(!state.updating.load(Ordering::Acquire), "遊戲更新正在執行");
            if let Some(existing) = child.as_mut() {
                anyhow::ensure!(existing.try_wait()?.is_some(), "遊戲已在執行中");
            }
            anyhow::ensure!(ffxiv_pid().is_none(), "遊戲已在執行中");
            let config = state.current_config()?;
            let profile = config::active(root)?;
            let mut launch_config = config.clone();
            launch_config["activeProfile"] = json!(profile);
            let request = if path.ends_with("fake-launch") {
                json!({"sessionId":"0"})
            } else {
                body.clone()
            };
            if cfg!(target_os = "macos")
                && launch_config["discordRpc"]["enabled"].as_bool() == Some(true)
            {
                let _ = discord::refresh_ipc_path(root);
            }
            let mut launched = game::launch(game_path(&config)?, root, &launch_config, &request)?;
            *child = None;
            state.external_game_pid.store(0, Ordering::Release);
            let entrypoint = launch_config["dalamud"]["enabled"].as_bool() == Some(true)
                && launch_config["dalamud"]["useEntryPoint"]
                    .as_bool()
                    .unwrap_or(true);
            if entrypoint && cfg!(any(target_os = "macos", target_os = "windows")) {
                let deadline = Instant::now() + Duration::from_secs(30);
                let mut status = launched.try_wait()?;
                while status.is_none()
                    && Instant::now() < deadline
                    && !cancel.load(Ordering::Acquire)
                {
                    std::thread::sleep(Duration::from_millis(100));
                    status = launched.try_wait()?;
                }
                if status.is_none() {
                    std::thread::spawn(move || {
                        let _ = launched.wait();
                    });
                }
                anyhow::ensure!(!cancel.load(Ordering::Acquire), "已取消等待 Dalamud 啟動");
                if cfg!(windows) {
                    anyhow::ensure!(
                        status.is_some_and(|status| status.success()),
                        "Dalamud Injector 啟動失敗或逾時"
                    );
                }
                for _ in 0..10 {
                    anyhow::ensure!(!cancel.load(Ordering::Acquire), "已取消等待遊戲程序");
                    if let Some(pid) = ffxiv_pid() {
                        state.external_game_pid.store(pid, Ordering::Release);
                        return Ok((200, ok(json!({"processId":pid}))));
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                anyhow::ensure!(!cfg!(windows), "找不到 Dalamud 啟動的遊戲程序");
                return Ok((200, ok(json!({"processId":0}))));
            }
            let pid = launched.id();
            *child = Some(launched);
            ok(json!({"processId":pid}))
        }
        ("GET", "/api/game/status") => {
            let mut child = state.child.lock().unwrap();
            let tracked = if let Some(child) = child.as_mut() {
                child.try_wait()?.is_none().then(|| child.id())
            } else {
                None
            };
            let expected = state.external_game_pid.load(Ordering::Acquire);
            let process = tracked.or_else(|| find_ffxiv_pid(expected));
            ok(json!({"isRunning":process.is_some(),"processId":process}))
        }
        ("GET", "/api/game/wait-exit") => {
            let mut exit = None;
            let expected = state.external_game_pid.load(Ordering::Acquire);
            loop {
                anyhow::ensure!(!cancel.load(Ordering::Acquire), "已取消等待遊戲結束");
                let has_child = {
                    let mut child = state.child.lock().unwrap();
                    if let Some(existing) = child.as_mut()
                        && let Some(status) = existing.try_wait()?
                    {
                        exit = Some(status.code().unwrap_or(-1));
                        *child = None;
                    }
                    child.is_some()
                };
                if !has_child && find_ffxiv_pid(expected).is_none() {
                    if expected != 0 {
                        let _ = state.external_game_pid.compare_exchange(
                            expected,
                            0,
                            Ordering::AcqRel,
                            Ordering::Relaxed,
                        );
                    }
                    break ok(json!({"exitCode":exit.unwrap_or(0)}));
                }
                std::thread::sleep(Duration::from_millis(400));
            }
        }
        _ => return Ok(unsupported(method, path)),
    };
    Ok((200, response))
}
