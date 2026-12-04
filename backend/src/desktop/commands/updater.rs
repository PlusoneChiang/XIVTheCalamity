use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tauri::{Manager, WebviewWindow};
use tauri_plugin_updater::UpdaterExt;
use xivthecalamity::{config, game::process::ffxiv_pid};

use super::{Desktop, UpdateGuard, ok, unsupported};

fn update_endpoint<'a>(
    stable: Option<&'a str>,
    preview: Option<&'a str>,
    enable_pre_release: bool,
) -> Option<&'a str> {
    preview
        .filter(|url| enable_pre_release && !url.is_empty())
        .or_else(|| stable.filter(|url| !url.is_empty()))
}

pub(super) fn dispatch(
    state: &Desktop,
    window: &WebviewWindow,
    method: &str,
    path: &str,
) -> Result<(u16, Value)> {
    let response = match (method, path) {
        ("GET", "/api/update/check") => {
            let mut pending = state.launcher_update.lock().unwrap();
            *pending = None;
            if let Some(pubkey) =
                option_env!("XIVTC_RUST_UPDATE_PUBKEY").filter(|value| !value.is_empty())
                && let Some(endpoint) = update_endpoint(
                    option_env!("XIVTC_RUST_UPDATE_ENDPOINT"),
                    option_env!("XIVTC_RUST_UPDATE_PRE_RELEASE_ENDPOINT"),
                    config::global(&state.root)?["enablePreRelease"].as_bool() == Some(true),
                )
            {
                let updater = window
                    .updater_builder()
                    .endpoints(vec![endpoint.parse()?])?
                    .pubkey(pubkey)
                    .timeout(Duration::from_secs(30))
                    .build()?;
                *pending =
                    tauri::async_runtime::block_on(updater.check())?.map(|update| (update, None));
            }
            ok(match pending.as_ref() {
                Some((update, _)) => {
                    json!({"updateAvailable":true,"version":update.version,"releaseNotes":update.body})
                }
                None => json!({"updateAvailable":false}),
            })
        }
        ("POST", "/api/update/download") => {
            let mut pending = state.launcher_update.lock().unwrap();
            let (update, bytes) = pending.as_mut().context("請先檢查啟動器更新。")?;
            if bytes.is_none() {
                let started = Instant::now();
                let mut received = 0u64;
                *bytes = Some(tauri::async_runtime::block_on(update.download(|chunk, total| {
                    received += chunk as u64;
                    let percent = total.filter(|total| *total > 0)
                        .map_or(0., |total| (received as f64 / total as f64 * 100.).min(99.));
                    state.broadcast("app-update:download-progress", json!({
                        "percent":percent,"bytesPerSecond":received as f64 / started.elapsed().as_secs_f64().max(0.001)
                    }));
                }, || {}))?);
            }
            state.broadcast(
                "app-update:download-progress",
                json!({"percent":100,"bytesPerSecond":0}),
            );
            ok(Value::Null)
        }
        ("POST", "/api/update/install") => {
            let pending = state.launcher_update.lock().unwrap();
            let (update, bytes) = pending.as_ref().context("請先檢查啟動器更新。")?;
            let bytes = bytes.as_ref().context("請先下載啟動器更新。")?;
            let mut child = state.child.lock().unwrap();
            if let Some(existing) = child.as_mut() {
                anyhow::ensure!(existing.try_wait()?.is_some(), "請先關閉執行中的 FFXIV");
            }
            anyhow::ensure!(ffxiv_pid().is_none(), "請先關閉執行中的 FFXIV");
            let _guard = UpdateGuard::claim(&state.updating, "遊戲更新正在執行")?;
            update.install(bytes)?;
            let app = window.app_handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                app.restart();
            });
            ok(Value::Null)
        }
        _ => return Ok(unsupported(method, path)),
    };
    Ok((200, response))
}

#[cfg(test)]
mod tests {
    use super::update_endpoint;

    #[test]
    fn update_channel_follows_the_saved_preference() {
        let stable = Some("https://example.invalid/release.json");
        let preview = Some("https://example.invalid/pre-release.json");

        assert_eq!(update_endpoint(stable, preview, true), preview);
        assert_eq!(update_endpoint(stable, preview, false), stable);
        assert_eq!(update_endpoint(stable, Some(""), true), stable);
        assert_eq!(update_endpoint(None, preview, false), None);
    }
}
