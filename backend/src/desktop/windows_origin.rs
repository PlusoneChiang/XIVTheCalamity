use std::sync::mpsc;

use anyhow::{Context, Result};
use tauri::{Url, WebviewWindow, webview::PlatformWebview};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        ICoreWebView2_22, ICoreWebView2Environment, ICoreWebView2WebResourceRequestedEventArgs,
        ICoreWebView2WebResourceResponse,
    },
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::Win32::{Foundation::E_OUTOFMEMORY, UI::Shell::SHCreateMemStream};
use windows::core::{HSTRING, Interface, PWSTR};

use super::window::LOCAL_UI_HOST;

const HTML_HEADERS: &str = "Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff";

fn has_local_origin(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some(LOCAL_UI_HOST) && url.port().is_none()
}

pub(super) fn is_local_page(url: &Url) -> bool {
    has_local_origin(url)
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.path(), "/login.html" | "/settings.html")
}

/// 必須由 Tauri setup 的 UI 執行緒呼叫，且視窗一開始只載入 about:blank。
pub(super) fn open(window: &WebviewWindow, login: Vec<u8>, settings: Vec<u8>) -> Result<()> {
    let (registered, result) = mpsc::channel();
    window.with_webview(move |webview| {
        let _ = registered.send(register(&webview, login, settings).map_err(|e| e.to_string()));
    })?;
    // Wry 在 UI 執行緒同步呼叫 with_webview；若未完成註冊就不要導航。
    result
        .try_recv()
        .context("WebView2 尚未完成內建頁面註冊。")?
        .map_err(anyhow::Error::msg)
        .context("無法註冊 Windows 內建頁面，請確認 WebView2 Runtime 已更新。")?;
    window.navigate(format!("https://{LOCAL_UI_HOST}/login.html?platform=win32").parse()?)?;
    Ok(())
}

fn register(
    webview: &PlatformWebview,
    login: Vec<u8>,
    settings: Vec<u8>,
) -> windows::core::Result<()> {
    let environment = webview.environment();
    page_response(&environment, &login)?;
    page_response(&environment, &settings)?;
    let denied = missing_response(&environment)?;
    let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args
            && serve(&environment, &args, &login, &settings, &denied).is_err()
        {
            reply(&args, &denied)?;
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: Tauri 在 WebView2 的 UI 執行緒呼叫本函式，且持有有效的 controller。
    unsafe {
        let core = webview.controller().CoreWebView2()?;
        core.cast::<ICoreWebView2_22>()?
            .AddWebResourceRequestedFilterWithRequestSourceKinds(
                &HSTRING::from(format!("https://{LOCAL_UI_HOST}/*")),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;
        core.add_WebResourceRequested(&handler, &mut token)?;
    }
    Ok(())
}

fn serve(
    environment: &ICoreWebView2Environment,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    login: &[u8],
    settings: &[u8],
    denied: &ICoreWebView2WebResourceResponse,
) -> windows::core::Result<()> {
    let mut uri = PWSTR::null();
    // SAFETY: COM 事件參數在目前的 UI 執行緒內有效；take_pwstr 接管並釋放字串。
    let request = unsafe { args.Request()? };
    unsafe { request.Uri(&mut uri)? };
    let uri = take_pwstr(uri);
    let Ok(url) = Url::parse(&uri) else {
        return reply(args, denied);
    };
    // WebView2 會把其他已註冊的篩選器事件一併交給本處理器，例如 Tauri IPC。
    if !has_local_origin(&url) {
        return Ok(());
    }
    let mut method = PWSTR::null();
    // SAFETY: request 仍在當前 COM 事件的 UI 執行緒內有效。
    if unsafe { request.Method(&mut method) }.is_err() {
        return reply(args, denied);
    }
    let method = take_pwstr(method);
    let html = if method != "GET" || !is_local_page(&url) {
        None
    } else {
        match url.path() {
            "/login.html" => Some(login),
            "/settings.html" => Some(settings),
            _ => None,
        }
    };
    match html {
        Some(html) => reply(args, &page_response(environment, html)?),
        None => reply(args, denied),
    }
}

fn reply(
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    response: &ICoreWebView2WebResourceResponse,
) -> windows::core::Result<()> {
    // SAFETY: 請求與回應都在當前 WebView2 UI 事件中有效。
    unsafe { args.SetResponse(response) }
}

fn page_response(
    environment: &ICoreWebView2Environment,
    html: &[u8],
) -> windows::core::Result<ICoreWebView2WebResourceResponse> {
    // SAFETY: SHCreateMemStream 複製輸入位元組，回應會保留它所需的 COM 參考。
    unsafe {
        let stream = SHCreateMemStream(Some(html))
            .ok_or_else(|| windows::core::Error::from_hresult(E_OUTOFMEMORY))?;
        environment.CreateWebResourceResponse(
            &stream,
            200,
            &HSTRING::from("OK"),
            &HSTRING::from(HTML_HEADERS),
        )
    }
}

fn missing_response(
    environment: &ICoreWebView2Environment,
) -> windows::core::Result<ICoreWebView2WebResourceResponse> {
    // SAFETY: environment 由 WebView2 持有，並在目前 UI 執行緒使用。
    unsafe {
        environment.CreateWebResourceResponse(
            None,
            404,
            &HSTRING::from("Not Found"),
            &HSTRING::from("Cache-Control: no-store"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_exact_https_origin_and_packaged_routes() {
        for url in [
            "https://xivthecalamity.ffxiv.com.tw/login.html?platform=win32",
            "https://xivthecalamity.ffxiv.com.tw/settings.html?platform=win32",
        ] {
            assert!(is_local_page(&url.parse().unwrap()));
        }
        for url in [
            "https://user.ffxiv.com.tw/login.html",
            "https://xivthecalamity.ffxiv.com.tw/",
            "https://xivthecalamity.ffxiv.com.tw/profile",
            "https://xivthecalamity.ffxiv.com.tw:444/login.html",
            "https://a@xivthecalamity.ffxiv.com.tw/login.html",
            "https://xivthecalamity.ffxiv.com.tw.example/login.html",
            "http://xivthecalamity.ffxiv.com.tw/login.html",
        ] {
            assert!(!is_local_page(&url.parse().unwrap()));
        }
    }
}
