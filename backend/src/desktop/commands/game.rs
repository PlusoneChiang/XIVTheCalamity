use anyhow::{Context, Result};
use reqwest::Url;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tauri::WebviewWindow;
use xivthecalamity::{
    config, discord,
    game::{
        self,
        benchmark::Resolution,
        process::{ffxiv_uses_installation, find_launched_game, launch_id},
        update,
    },
};

use super::{Desktop, Message, UpdateGuard, field, game_path, ok, unsupported};
use crate::desktop::TrackedGame;

fn benchmark_desktop_size(window: &WebviewWindow, config: &Value) -> Option<Resolution> {
    let monitor = window.primary_monitor().ok().flatten()?;
    let size = monitor.size();
    let scale = if cfg!(target_os = "macos")
        && config["wine"]["nativeResolution"].as_bool() != Some(true)
    {
        monitor.scale_factor()
    } else {
        1.0
    };
    let width = (f64::from(size.width) / scale).round() as u32;
    let height = (f64::from(size.height) / scale).round() as u32;
    (width > 0 && height > 0).then_some(Resolution { width, height })
}

fn ensure_benchmark_idle(games: &mut HashMap<String, TrackedGame>) -> Result<()> {
    for game in games.values_mut() {
        if matches!(game, TrackedGame::Benchmark(_)) {
            anyhow::ensure!(game.exit_code()?.is_some(), "Benchmark 正在執行。");
        }
    }
    Ok(())
}

pub(super) fn dispatch(
    state: &Desktop,
    window: &WebviewWindow,
    method: &str,
    url: &Url,
    message: &Message,
    cancel: &AtomicBool,
    event: &mut dyn FnMut(&str, Value),
) -> Result<(u16, Value)> {
    let root = &state.root;
    let path = url.path().trim_end_matches('/');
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
            let _guard = {
                let _games = state.games.lock().unwrap();
                UpdateGuard::claim(&state.updating, "遊戲更新正在執行")?
            };
            let result = update::install(
                &state.http,
                game,
                cancel,
                |installation| {
                    anyhow::ensure!(
                        !ffxiv_uses_installation(installation)?,
                        "請先關閉正在使用這個遊戲目錄的 FFXIV"
                    );
                    Ok(())
                },
                &mut *event,
            );
            if let Err(error) = result {
                if cancel.load(Ordering::Acquire) {
                    event("cancelled", json!({"message":"已取消更新"}));
                } else {
                    return Err(error);
                }
            }
            Value::Null
        }
        ("GET", "/api/game/benchmark/history") => ok(json!(game::benchmark::history::list(root)?)),
        ("POST", "/api/game/benchmark/options") => {
            let benchmark = Path::new(field(body, "benchmarkPath")?);
            ok(game::benchmark::options(benchmark)?)
        }
        ("POST", "/api/game/benchmark/graphics" | "/api/game/benchmark/graphics/save") => {
            let benchmark = Path::new(field(body, "benchmarkPath")?);
            let desktop_size = benchmark_desktop_size(window, &state.current_config()?);
            if path.ends_with("/save") {
                let mut games = state.games.lock().unwrap();
                ensure_benchmark_idle(&mut games)?;
                ok(game::benchmark::graphics(
                    benchmark,
                    desktop_size,
                    Some(&body["settings"]),
                )?)
            } else {
                ok(game::benchmark::graphics(benchmark, desktop_size, None)?)
            }
        }
        ("POST", "/api/game/launch" | "/api/game/fake-launch" | "/api/game/benchmark") => {
            let mut games = state.games.lock().unwrap();
            anyhow::ensure!(!state.updating.load(Ordering::Acquire), "遊戲更新正在執行");
            anyhow::ensure!(
                !state.environment_preparing.load(Ordering::Acquire),
                "遊戲環境正在準備"
            );
            let config = state.current_config()?;
            #[cfg(target_os = "macos")]
            xivthecalamity::platform::environment::ensure_wine_ready(root, &config)?;
            let launch_id = launch_id();
            if path == "/api/game/benchmark" {
                ensure_benchmark_idle(&mut games)?;
                let request =
                    serde_json::from_value(body.clone()).context("Benchmark 選項格式無效。")?;
                let run = game::benchmark::launch(
                    &request,
                    root,
                    &config,
                    &launch_id,
                    benchmark_desktop_size(window, &config),
                )?;
                let result = ok(json!({"processId":run.child.id(),"launchId":launch_id}));
                games.insert(launch_id, TrackedGame::Benchmark(run));
                return Ok((200, result));
            }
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
            let mut launched = game::launch(
                game_path(&config)?,
                root,
                &launch_config,
                &request,
                &launch_id,
            )?;
            let entrypoint = launch_config["dalamud"]["enabled"].as_bool() == Some(true)
                && launch_config["dalamud"]["useEntryPoint"]
                    .as_bool()
                    .unwrap_or(true);
            if entrypoint && cfg!(any(target_os = "macos", target_os = "windows")) {
                let launcher_pid = launched.id();
                let deadline = Instant::now() + Duration::from_secs(30);
                let mut status = launched.try_wait()?;
                let mut tracked = None;
                while status.is_none()
                    && Instant::now() < deadline
                    && !cancel.load(Ordering::Acquire)
                {
                    if tracked.is_none() {
                        tracked = find_launched_game(launcher_pid, &launch_id);
                    }
                    std::thread::sleep(Duration::from_millis(250));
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
                    if let Some(process) =
                        tracked.or_else(|| find_launched_game(launcher_pid, &launch_id))
                    {
                        let result = ok(json!({"processId":process.pid,"launchId":launch_id}));
                        games.insert(launch_id, TrackedGame::External(process));
                        return Ok((200, result));
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                anyhow::bail!("無法辨認此次 Dalamud 啟動的遊戲程序");
            }
            let pid = launched.id();
            let result = ok(json!({"processId":pid,"launchId":launch_id}));
            games.insert(launch_id, TrackedGame::Child(launched));
            result
        }
        ("GET", "/api/game/status") => {
            let mut games = state.games.lock().unwrap();
            let process = games.values_mut().try_fold(None, |highest, game| {
                let running = game.exit_code()?.is_none().then(|| game.pid());
                Ok::<_, std::io::Error>(highest.max(running))
            })?;
            ok(json!({"isRunning":process.is_some(),"processId":process}))
        }
        ("GET", "/api/game/wait-exit") => {
            let launch_id = url
                .query_pairs()
                .find_map(|(key, value)| (key == "launchId").then_some(value))
                .context("缺少遊戲啟動識別碼")?;
            loop {
                anyhow::ensure!(!cancel.load(Ordering::Acquire), "已取消等待遊戲結束");
                {
                    let mut games = state.games.lock().unwrap();
                    let tracked = games
                        .get_mut(launch_id.as_ref())
                        .context("找不到指定的遊戲啟動紀錄")?;
                    if let Some(exit_code) = tracked.exit_code()? {
                        let mut response = json!({"exitCode": exit_code});
                        if let Some(TrackedGame::Benchmark(run)) = games.remove(launch_id.as_ref())
                        {
                            response["benchmarkResult"] = run.result.unwrap_or(Value::Null);
                        }
                        break ok(response);
                    }
                }
                std::thread::sleep(Duration::from_millis(400));
            }
        }
        _ => return Ok(unsupported(method, path)),
    };
    Ok((200, response))
}
