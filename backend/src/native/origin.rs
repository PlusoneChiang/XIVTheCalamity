use anyhow::Result;
use wry::{WebView, WebViewBuilder};

pub(super) const CSP: &str = concat!(
    "default-src 'none'; script-src 'unsafe-inline' https://www.google.com/recaptcha/ https://www.gstatic.com/recaptcha/; ",
    "style-src 'unsafe-inline'; frame-src https://www.google.com/recaptcha/ https://recaptcha.google.com/recaptcha/; ",
    "connect-src https://www.google.com/recaptcha/; img-src data: https://www.gstatic.com; form-action 'none'; base-uri 'none'"
);

#[cfg(target_os = "windows")]
#[path = "windows_origin.rs"]
mod windows;

#[cfg(target_os = "windows")]
pub(super) const PAGE: &str = "https://xivthecalamity.ffxiv.com.tw/login.html";
#[cfg(not(target_os = "windows"))]
pub(super) const PAGE: &str = "xivtc://xivthecalamity.ffxiv.com.tw/login.html";

pub(super) fn builder<'a>(builder: WebViewBuilder<'a>, html: &'static str) -> WebViewBuilder<'a> {
    #[cfg(target_os = "windows")]
    {
        let _ = html;
        builder.with_url("about:blank")
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::borrow::Cow;
        use wry::http::Response;
        builder
            .with_custom_protocol("xivtc".into(), move |_, request| {
                if request.method() != "GET" || *request.uri() != PAGE {
                    return Response::builder()
                        .status(403)
                        .body(Cow::Borrowed(&[][..]))
                        .unwrap();
                }
                Response::builder()
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Cache-Control", "no-store")
                    .header("Content-Security-Policy", CSP)
                    .body(Cow::Borrowed(html.as_bytes()))
                    .unwrap()
            })
            .with_url(PAGE)
    }
}

pub(super) fn finish(view: &WebView, html: &'static str) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use wry::WebViewExtWindows;
        static HEADERS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let headers = HEADERS.get_or_init(|| format!(
            "Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: {CSP}"
        ));
        windows::register(
            view.controller(),
            view.environment(),
            html.as_bytes().to_vec(),
            headers,
        )?;
        view.load_url(PAGE)?;
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (view, html);
    Ok(())
}

pub(super) fn init(window: &impl cpui::raw_window_handle::HasWindowHandle) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        use cpui::raw_window_handle::RawWindowHandle;
        anyhow::ensure!(
            matches!(window.window_handle()?.as_raw(), RawWindowHandle::Xlib(_)),
            "目前 Linux 登入視窗需要 X11。請使用 X11 工作階段。"
        );
        gtk::init()?;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = window;
    Ok(())
}

pub(super) fn pump() {
    #[cfg(target_os = "linux")]
    {
        let context = gtk::glib::MainContext::default();
        for _ in 0..16 {
            if !context.iteration(false) {
                break;
            }
        }
    }
}
