use std::{fs, sync::Arc, thread, time::Duration};
use tauri::{
    Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, webview::PageLoadEvent,
};

use super::{Desktop, ipc};
#[cfg(target_os = "windows")]
use {super::windows_origin, anyhow::Context};

pub(super) const LOCAL_UI_HOST: &str = "xivthecalamity.ffxiv.com.tw";

pub(super) fn trusted_url(url: &reqwest::Url) -> bool {
    if !matches!(url.path(), "/login.html" | "/settings.html")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return false;
    }
    #[cfg(target_os = "windows")]
    return windows_origin::is_local_page(url);
    #[cfg(not(target_os = "windows"))]
    matches!(
        (url.scheme(), url.host_str()),
        ("xivtc", Some(LOCAL_UI_HOST))
    )
}

fn allowed_navigation(url: &reqwest::Url) -> bool {
    // WebKit 的導航回呼也包含子框架，需放行驗證用 iframe。
    // 桌面 IPC 仍由 trusted_url 單獨檢查，Google 頁面不持有執行權限。
    url.as_str() == "about:blank"
        || trusted_url(url)
        || (url.scheme() == "https"
            && url.host_str() == Some("www.google.com")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && matches!(
                url.path(),
                "/recaptcha/enterprise/anchor" | "/recaptcha/enterprise/bframe"
            ))
}

fn update_focus_style(window: &WebviewWindow, focused: bool) {
    if let Err(error) = window.eval(format!(
        "document.documentElement?.toggleAttribute('data-inactive', {})",
        !focused
    )) {
        eprintln!("無法更新視窗焦點樣式：{error}");
    }
}

impl Desktop {
    pub(super) fn show_main_window(&self, window: &WebviewWindow) -> tauri::Result<()> {
        let mut shown = self.main_window_shown.lock().unwrap();
        if !*shown {
            window.show()?;
            *shown = true;
            if let Err(error) = window.set_focus() {
                eprintln!("Failed to focus the main window: {error}");
            }
        }
        Ok(())
    }
}

pub(crate) fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol("xivtc", |context, request| {
            use tauri::http::{Response, StatusCode, header};
            if let Ok(url) = reqwest::Url::parse(&request.uri().to_string())
                && url.scheme() == "xivtc"
                && url.host_str() == Some(LOCAL_UI_HOST)
                && matches!(url.path(), "/login.html" | "/settings.html")
                && let Some(asset) = context
                    .app_handle()
                    .asset_resolver()
                    .get(url.path().trim_start_matches('/').into())
            {
                return Response::builder()
                    .header(header::CONTENT_TYPE, asset.mime_type)
                    .body(asset.bytes)
                    .unwrap();
            }
            Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Vec::<u8>::new())
                .unwrap()
        })
        .invoke_handler(tauri::generate_handler![ipc::dispatch])
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let app = window.app_handle().clone();
                // Launch may need the UI thread while holding the games lock.
                tauri::async_runtime::spawn_blocking(move || {
                    let state = app.state::<Arc<Desktop>>();
                    // Finish any score write, including exits since the last status poll.
                    if let Ok(mut games) = state.games.lock() {
                        for game in games.values_mut() {
                            if let super::TrackedGame::Benchmark(run) = game
                                && let Err(error) = run.exit_code()
                            {
                                eprintln!("無法取得 Benchmark 結束狀態：{error}");
                            }
                        }
                    }
                    app.exit(0);
                });
                return;
            }
            if let WindowEvent::Focused(focused) = event
                && let Some(main) = window.get_webview_window("main")
            {
                update_focus_style(&main, *focused);
            }
        })
        .setup(|app| {
            let state = Arc::new(Desktop::new()?);
            fs::create_dir_all(&state.root)?;
            if state
                .current_config()
                .is_ok_and(|config| config["launcher"]["developmentMode"].as_bool() == Some(true))
                && let Err(error) =
                    state.write_log("INF", concat!("啟動器版本 ", env!("CARGO_PKG_VERSION")))
            {
                eprintln!("無法寫入後端日誌：{error}");
            }
            if let Err(error) = state.prune_logs() {
                eprintln!("無法清理舊版後端日誌：{error}");
            }
            app.manage(state.clone());
            let os = if cfg!(target_os = "macos") {
                "darwin"
            } else if cfg!(target_os = "windows") {
                "win32"
            } else {
                "linux"
            };
            let page = if cfg!(target_os = "windows") {
                WebviewUrl::External("about:blank".parse()?)
            } else {
                WebviewUrl::CustomProtocol(
                    format!("xivtc://{LOCAL_UI_HOST}/login.html?platform={os}").parse()?,
                )
            };
            let window = WebviewWindowBuilder::new(app, "main", page)
                .title("XIV The Calamity")
                .inner_size(910., 682.)
                .center()
                .visible(false)
                .transparent(true)
                .shadow(false)
                .resizable(false)
                .maximizable(false)
                .decorations(false)
                .on_page_load(|window, payload| {
                    if payload.event() == PageLoadEvent::Finished
                        && let Ok(focused) = window.is_focused()
                    {
                        update_focus_style(&window, focused);
                    }
                })
                .on_navigation(allowed_navigation)
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                .build()?;
            #[cfg(target_os = "windows")]
            {
                let assets = app.asset_resolver();
                let login = assets.get("login.html".into()).context("缺少登入頁資源")?;
                let settings = assets
                    .get("settings.html".into())
                    .context("缺少設定頁資源")?;
                windows_origin::open(&window, login.bytes, settings.bytes)?;
            }
            // Reveal the window even if the WebView cannot run the login module.
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(8));
                if let Err(error) = state.show_main_window(&window) {
                    eprintln!("Failed to show the main window: {error}");
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("無法啟動 XIVTheCalamity");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captcha_frames_can_navigate_without_desktop_ipc_access() {
        for path in ["anchor", "bframe"] {
            let frame = format!("https://www.google.com/recaptcha/enterprise/{path}?k=site");
            let url = frame.parse().unwrap();
            assert!(allowed_navigation(&url));
            assert!(!trusted_url(&url));
        }
        for url in [
            "http://www.google.com/recaptcha/enterprise/anchor",
            "https://www.google.com:444/recaptcha/enterprise/anchor",
            "https://www.google.com.invalid/recaptcha/enterprise/anchor",
            "https://user@www.google.com/recaptcha/enterprise/anchor",
            "https://www.google.com/search",
        ] {
            assert!(!allowed_navigation(&url.parse().unwrap()));
        }
    }
}
