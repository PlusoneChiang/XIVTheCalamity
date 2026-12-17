use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::Command,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    webview::{NewWindowResponse, PageLoadEvent},
};
use xivthecalamity::news;

use super::{field, unsupported};
use crate::desktop::{ipc::results_url, window::LOCAL_UI_HOST};

fn validate_game_directory(path: &Path) -> Result<(), &'static str> {
    fn directory(path: &Path) -> Result<bool, &'static str> {
        match fs::metadata(path) {
            Ok(metadata) if metadata.is_dir() => Ok(true),
            Ok(_) => Err("invalid"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err("inaccessible"),
        }
    }

    if !path.is_absolute() {
        return Err("invalid");
    }
    if !directory(path)? {
        return Err("not_found");
    }
    match (
        directory(&path.join("boot"))?,
        directory(&path.join("game"))?,
    ) {
        (true, true) => Ok(()),
        (false, false) => Err("missing_subdirs"),
        _ => Err("partial"),
    }
}

fn allowed_external(url: &reqwest::Url) -> bool {
    news::official_web(url)
        || matches!(
            url.as_str(),
            "https://github.com/PlusoneChiang/XIVTheCalamity"
                | "https://plusone.bobaboba.me/"
                | "https://www.apple.com/legal/sla/"
        )
}

fn allowed_news_window(url: &reqwest::Url) -> bool {
    news::official_web(url) && !matches!(url.host_str(), Some(LOCAL_UI_HOST | "user.ffxiv.com.tw"))
}

fn stays_in_news_window(url: &reqwest::Url) -> bool {
    allowed_news_window(url) && !looks_like_redirect(url)
}

fn looks_like_redirect(url: &reqwest::Url) -> bool {
    let redirect_route = url.path_segments().into_iter().flatten().any(|segment| {
        let route = segment.split('.').next().unwrap_or_default();
        ["redirect", "redirectto", "linkout", "outbound", "forward"]
            .iter()
            .any(|name| route.eq_ignore_ascii_case(name))
    });
    redirect_route
        || url.query_pairs().any(|(key, destination)| {
            let key = key.to_ascii_lowercase();
            let web_destination = reqwest::Url::parse(&destination)
                .is_ok_and(|target| allowed_browser_target(&target));
            matches!(
                key.as_str(),
                "redirect"
                    | "redirect_uri"
                    | "redirect_url"
                    | "redirecturl"
                    | "returnurl"
                    | "return_url"
                    | "return_to"
                    | "continue"
                    | "next"
            ) && (destination.starts_with('/') || web_destination)
                || matches!(key.as_str(), "url" | "target" | "destination") && web_destination
        })
}

fn allowed_browser_target(url: &reqwest::Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|host| host != LOCAL_UI_HOST)
        && url.username().is_empty()
        && url.password().is_none()
}

fn news_browser_target(request: &reqwest::Url, bridge_path: &str) -> Option<reqwest::Url> {
    if request.scheme() != "https"
        || request.host_str() != Some(LOCAL_UI_HOST)
        || request.port().is_some()
        || !request.username().is_empty()
        || request.password().is_some()
        || request.path() != bridge_path
    {
        return None;
    }
    let mut query = request.query_pairs();
    let (key, value) = query.next()?;
    let target = reqwest::Url::parse(&value).ok()?;
    (key == "url" && query.next().is_none() && allowed_browser_target(&target)).then_some(target)
}

fn open_browser(url: &reqwest::Url) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use windows::{
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            core::{HSTRING, PCWSTR, w},
        };
        let target = HSTRING::from(url.as_str());
        // SAFETY: ShellExecuteW reads null-terminated strings kept alive for this call.
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &target,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        anyhow::ensure!(result.0 as isize > 32, "無法開啟預設瀏覽器。");
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    open(url.as_str())
}

struct NewsNavigation {
    requested: reqwest::Url,
    started: Instant,
    seen_initial: bool,
}

static NEWS_NAVIGATION: Mutex<Option<NewsNavigation>> = Mutex::new(None);

fn expect_news_navigation(url: &reqwest::Url) {
    *NEWS_NAVIGATION.lock().unwrap() = Some(NewsNavigation {
        requested: url.clone(),
        started: Instant::now(),
        seen_initial: false,
    });
}

fn open_news_in_browser(target: reqwest::Url) {
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = open_browser(&target) {
            eprintln!("無法在瀏覽器開啟新聞連結：{error}");
        }
    });
}

fn handle_news_navigation(url: &reqwest::Url) -> bool {
    let mut pending = NEWS_NAVIGATION.lock().unwrap();
    if let Some(navigation) = pending.as_mut() {
        if navigation.started.elapsed() >= Duration::from_secs(15) {
            pending.take();
        } else if navigation.requested == *url {
            navigation.seen_initial = true;
        } else if navigation.seen_initial {
            pending.take();
            if allowed_browser_target(url) {
                open_news_in_browser(url.clone());
            }
            return false;
        }
    }
    allowed_news_window(url)
}

fn open_news_window(main: &WebviewWindow, url: reqwest::Url) -> Result<()> {
    // IPC requests run on blocking workers. Serialize lookup and creation to reuse one window.
    static NEWS_WINDOW: Mutex<()> = Mutex::new(());
    let _guard = NEWS_WINDOW
        .lock()
        .map_err(|_| anyhow::anyhow!("無法取得新聞視窗。"))?;
    let app = main.app_handle();
    if let Some(window) = app.get_webview_window("news") {
        expect_news_navigation(&url);
        window.navigate(url)?;
        window.show()?;
        window.unminimize()?;
        window.set_focus()?;
    } else {
        // Only the document-start click handler knows this window's private handoff path.
        let mut nonce = [0; 16];
        getrandom::fill(&mut nonce)
            .map_err(|error| anyhow::anyhow!("無法建立新聞連結識別碼：{error}"))?;
        let bridge_path = format!("/news-browser/{}", URL_SAFE_NO_PAD.encode(nonce));
        let same_window_path = format!("{bridge_path}/same");
        let bridge_url = format!("https://{LOCAL_UI_HOST}{bridge_path}");
        let link_handler = format!(
            "(() => {{ {}\ninstallNewsLinks({}); }})();",
            include_str!("../../../../frontend/dist/news_links.js"),
            json!(bridge_url)
        );
        let news_app = app.clone();
        expect_news_navigation(&url);
        // This window has no capabilities and is created without a JavaScript opener.
        WebviewWindowBuilder::new(app, "news", WebviewUrl::External(url))
            .title("XIVTheCalamity · FFXIV News")
            .inner_size(760., 640.)
            .resizable(true)
            .center()
            .parent(main)?
            .incognito(true)
            .devtools(false)
            .initialization_script(link_handler)
            .on_navigation(handle_news_navigation)
            .on_page_load(|_, payload| {
                // The page has committed. Later script or frame navigation is not a redirect
                // from the original user action.
                if payload.event() == PageLoadEvent::Started {
                    let mut pending = NEWS_NAVIGATION.lock().unwrap();
                    if pending
                        .as_ref()
                        .is_some_and(|navigation| navigation.seen_initial)
                    {
                        pending.take();
                    }
                }
            })
            .on_new_window(move |request, _| {
                if let Some(target) = news_browser_target(&request, &bridge_path) {
                    open_news_in_browser(target);
                } else if let Some(target) = news_browser_target(&request, &same_window_path) {
                    if stays_in_news_window(&target) {
                        let app = news_app.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            if let Some(window) = app.get_webview_window("news") {
                                expect_news_navigation(&target);
                                let _ = window.navigate(target);
                            }
                        });
                    } else {
                        open_news_in_browser(target);
                    }
                }
                NewWindowResponse::Deny
            })
            .on_download(|_, _| false)
            .build()?;
    }
    Ok(())
}

fn open(target: &str) -> Result<()> {
    let mut command = if cfg!(target_os = "windows") {
        let mut command = Command::new("explorer.exe");
        command.arg(target);
        command
    } else {
        let mut command = Command::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        });
        command.arg(target);
        command
    };
    command.spawn()?;
    Ok(())
}

pub(super) fn dispatch(
    window: &WebviewWindow,
    root: &Path,
    method: &str,
    path: &str,
    body: &Value,
) -> Result<(u16, Value)> {
    let response = match (method, path) {
        ("GET", "/api/app/get-version") => {
            json!({"version":env!("CARGO_PKG_VERSION"),"appName":"XIVTheCalamity"})
        }
        ("POST", "/api/window/benchmark-results") => {
            let script = format!(
                "window.dispatchEvent(new CustomEvent('benchmark-open', {{detail:{body}}}))"
            );
            if let Some(results) = window.get_webview_window("benchmark-results") {
                anyhow::ensure!(results_url(&results.url()?), "無效的結果頁來源");
                results.eval(&script)?;
                results.unminimize()?;
                results.show()?;
                results.set_focus()?;
            } else {
                WebviewWindowBuilder::new(window.app_handle(), "benchmark-results", WebviewUrl::App("benchmark.html".into()))
                    .title("XIVTheCalamity · Benchmark")
                    .inner_size(1000., 720.)
                    .min_inner_size(720., 480.)
                    .resizable(true)
                    .center()
                    .on_navigation(|url| results_url(url) || url.as_str() == "about:blank")
                    .on_new_window(|_, _| NewWindowResponse::Deny)
                    .initialization_script(format!("window.addEventListener('DOMContentLoaded', () => {{ {script} }}, {{once:true}})"))
                    .build()?;
            }
            json!({"success":true})
        }
        ("POST", "/api/window/start-drag") => {
            window.start_dragging()?;
            json!({"success":true})
        }
        ("POST", "/api/window/close") => {
            window.close()?;
            json!({"success":true})
        }
        ("POST", "/api/window/minimize") => {
            window.minimize()?;
            json!({"success":true})
        }
        ("POST", "/api/app/select-directory") => {
            let mut dialog = rfd::FileDialog::new();
            if let Some(title) = body["title"].as_str() {
                dialog = dialog.set_title(title);
            }
            if let Some(path) = body["defaultPath"].as_str() {
                dialog = dialog.set_directory(path);
            }
            match dialog.pick_folder() {
                Some(path) => json!({"success":true,"path":path}),
                None => json!({"success":false,"canceled":true}),
            }
        }
        ("POST", "/api/app/benchmark-report/save") => {
            let report = field(body, "report")?;
            anyhow::ensure!(report.len() <= 128 * 1024, "Benchmark 報告超出大小限制。");
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name("evercold-benchmark.txt")
                .add_filter("Text", &["txt"])
                .save_file()
            {
                let mut staged = tempfile::NamedTempFile::new_in(
                    path.parent().context("找不到報告儲存目錄。")?,
                )?;
                staged.write_all(report.as_bytes())?;
                staged.as_file().sync_all()?;
                staged.persist(path)?;
            }
            json!({"success":true})
        }
        ("POST", "/api/shell/open-external") => {
            let url = reqwest::Url::parse(field(body, "url")?)?;
            if !allowed_external(&url) {
                return Ok((
                    400,
                    json!({"success":false,"message":"此連結不在啟動器支援的 HTTPS 網址中。"}),
                ));
            }
            open(url.as_str())?;
            json!({"success":true})
        }
        ("POST", "/api/app/open-news") => {
            let url = reqwest::Url::parse(field(body, "url")?)?;
            if !allowed_news_window(&url) {
                return Ok((
                    400,
                    json!({"success":false,"message":"新聞視窗只允許官方公告網址。"}),
                ));
            }
            if stays_in_news_window(&url) {
                open_news_window(window, url)?;
            } else {
                open_browser(&url)?;
            }
            json!({"success":true})
        }
        ("POST", "/api/app/open-log-folder") => {
            let logs = root.join("logs");
            fs::create_dir_all(&logs)?;
            open(logs.to_str().context("資料路徑無效")?)?;
            json!({"success":true})
        }
        ("POST", "/api/app/create-directory") => {
            let path = Path::new(field(body, "url")?);
            anyhow::ensure!(path.is_absolute(), "遊戲目錄必須是絕對路徑");
            fs::create_dir_all(path.join("game"))?;
            fs::create_dir_all(path.join("boot"))?;
            json!({"success":true,"path":path})
        }
        ("POST", "/api/app/validate-game-directory") => {
            let path = Path::new(field(body, "url")?);
            match validate_game_directory(path) {
                Ok(()) => json!({"valid":true}),
                Err(reason) => json!({"valid":false,"reason":reason}),
            }
        }
        _ => return Ok(unsupported(method, path)),
    };
    Ok((200, response))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_directory_distinguishes_incomplete_and_invalid_installations() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        assert_eq!(
            validate_game_directory(Path::new("relative")),
            Err("invalid")
        );
        assert_eq!(
            validate_game_directory(&root.join("absent")),
            Err("not_found")
        );
        assert_eq!(validate_game_directory(root), Err("missing_subdirs"));
        fs::create_dir(root.join("boot")).unwrap();
        assert_eq!(validate_game_directory(root), Err("partial"));
        fs::write(root.join("game"), "").unwrap();
        assert_eq!(validate_game_directory(root), Err("invalid"));
        fs::remove_file(root.join("game")).unwrap();
        fs::create_dir(root.join("game")).unwrap();
        assert_eq!(validate_game_directory(root), Ok(()));
    }

    #[test]
    fn identifies_explicit_redirect_routes_and_destination_parameters() {
        for url in [
            "https://www.ffxiv.com.tw/web/member/redirect.aspx?type=1&bp=https%3a%2f%2fwww.ffxiv.com.tw%2fweb%2fnews%2fnews_content.aspx%3fid%3dLENEEYbBA&suid=",
            "https://www.ffxiv.com.tw/web/Redirect.aspx?type=1",
            "https://event.ffxiv.com.tw/linkout/123",
            "https://www.ffxiv.com.tw/sign-in?returnUrl=%2Fweb%2Fnews",
            "https://www.ffxiv.com.tw/sign-in?redirect_uri=https%3A%2F%2Fexample.org",
            "https://www.ffxiv.com.tw/go?url=https%3A%2F%2Fexample.org",
        ] {
            assert!(!stays_in_news_window(&url.parse().unwrap()), "{url}");
        }
        for url in [
            "https://www.ffxiv.com.tw/web/news/news_content.aspx?id=abc",
            "https://www.ffxiv.com.tw/web/news/redirect-guide.html",
            "https://www.ffxiv.com.tw/web/news?next=2",
        ] {
            assert!(stays_in_news_window(&url.parse().unwrap()), "{url}");
        }
    }

    #[test]
    fn news_browser_handoff_accepts_web_links_only_on_its_private_path() {
        let path = "/news-browser/test";
        let handoff = |target: &str| {
            let mut url = reqwest::Url::parse(&format!("https://{LOCAL_UI_HOST}{path}")).unwrap();
            url.query_pairs_mut().append_pair("url", target);
            url
        };
        let target = "https://example.org/article?id=1&lang=zh#details";
        assert_eq!(
            news_browser_target(&handoff(target), path)
                .unwrap()
                .as_str(),
            target
        );
        assert!(news_browser_target(&handoff(target), "/news-browser/another").is_none());
        for target in [
            "file:///test.exe",
            "javascript:void(0)",
            "custom-protocol:open",
            "https://user:secret@example.org/",
            "https://xivthecalamity.ffxiv.com.tw/login.html",
        ] {
            assert!(
                news_browser_target(&handoff(target), path).is_none(),
                "{target}"
            );
        }
    }

    #[test]
    fn news_window_limits_navigation_to_official_web_outside_the_launcher_origin() {
        for url in [
            "https://www.ffxiv.com.tw/web/news/news_content.aspx?id=abc",
            "https://event.ffxiv.com.tw/announcement/",
        ] {
            assert!(allowed_news_window(&url.parse().unwrap()), "{url}");
        }
        for url in [
            "https://user.ffxiv.com.tw/login.html",
            "https://xivthecalamity.ffxiv.com.tw/login.html",
            "https://xivthecalamity.ffxiv.com.tw/settings.html",
            "https://www.ffxiv.com.tw.example.org/",
            "https://www.ffxiv.com.tw:444/",
            "http://www.ffxiv.com.tw/",
            "file:///news.html",
            "xivtc://xivthecalamity.ffxiv.com.tw/settings.html",
        ] {
            assert!(!allowed_news_window(&url.parse().unwrap()), "{url}");
        }
    }

    #[test]
    fn allows_frontend_links_without_widening_the_news_policy() {
        for value in [
            "https://www.ffxiv.com.tw/news",
            "https://github.com/PlusoneChiang/XIVTheCalamity",
            "https://plusone.bobaboba.me",
            "https://www.apple.com/legal/sla/",
        ] {
            assert!(allowed_external(&value.parse().unwrap()));
        }
        for value in [
            "http://www.ffxiv.com.tw/news",
            "https://foo.ffxiv.com.tw.invalid/",
            "https://github.com/another/repository",
            "https://plusone.bobaboba.me/?redirect=elsewhere",
        ] {
            assert!(!allowed_external(&value.parse().unwrap()));
        }
    }
}
