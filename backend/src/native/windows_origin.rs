use reqwest::Url;
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        ICoreWebView2_22, ICoreWebView2Controller, ICoreWebView2Environment,
        ICoreWebView2WebResourceRequestedEventArgs, ICoreWebView2WebResourceResponse,
    },
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::Win32::{Foundation::E_OUTOFMEMORY, UI::Shell::SHCreateMemStream};
use windows::core::{HSTRING, Interface, PWSTR};

const LOCAL_UI_HOST: &str = "xivthecalamity.ffxiv.com.tw";

fn has_local_origin(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some(LOCAL_UI_HOST) && url.port().is_none()
}

fn is_local_page(url: &Url) -> bool {
    has_local_origin(url)
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str() == super::PAGE
}

pub(crate) fn register(
    controller: ICoreWebView2Controller,
    environment: ICoreWebView2Environment,
    login: Vec<u8>,
    headers: &'static str,
) -> windows::core::Result<()> {
    resource_response(&environment, &login, headers)?;
    let denied = missing_response(&environment)?;
    let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args
            && serve(&environment, &args, &login, &denied, headers).is_err()
        {
            reply(&args, &denied)?;
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: 呼叫方位於 WebView2 的 UI 執行緒，且持有有效的 controller。
    unsafe {
        let core = controller.CoreWebView2()?;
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
    denied: &ICoreWebView2WebResourceResponse,
    headers: &str,
) -> windows::core::Result<()> {
    let mut uri = PWSTR::null();
    // SAFETY: COM 事件參數在目前的 UI 執行緒內有效；take_pwstr 接管並釋放字串。
    let request = unsafe { args.Request()? };
    unsafe { request.Uri(&mut uri)? };
    let uri = take_pwstr(uri);
    let Ok(url) = Url::parse(&uri) else {
        return reply(args, denied);
    };
    // WebView2 會把其他已註冊的篩選器事件一併交給本處理器。
    if !has_local_origin(&url) {
        return Ok(());
    }
    let mut method = PWSTR::null();
    // SAFETY: request 仍在當前 COM 事件的 UI 執行緒內有效。
    if unsafe { request.Method(&mut method) }.is_err() {
        return reply(args, denied);
    }
    let method = take_pwstr(method);
    if method == "GET" && is_local_page(&url) {
        reply(args, &resource_response(environment, login, headers)?)
    } else if method == "GET" && url.as_str() == super::FONT_URL {
        let font = resource_response(
            environment,
            crate::theme::noto_sans_tc(),
            "Content-Type: font/ttf\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff",
        )?;
        reply(args, &font)
    } else {
        reply(args, denied)
    }
}

fn reply(
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    response: &ICoreWebView2WebResourceResponse,
) -> windows::core::Result<()> {
    // SAFETY: 請求與回應都在當前 WebView2 UI 事件中有效。
    unsafe { args.SetResponse(response) }
}

fn resource_response(
    environment: &ICoreWebView2Environment,
    bytes: &[u8],
    headers: &str,
) -> windows::core::Result<ICoreWebView2WebResourceResponse> {
    // SAFETY: SHCreateMemStream 複製輸入位元組，回應會保留它所需的 COM 參考。
    unsafe {
        let stream = SHCreateMemStream(Some(bytes))
            .ok_or_else(|| windows::core::Error::from_hresult(E_OUTOFMEMORY))?;
        environment.CreateWebResourceResponse(
            &stream,
            200,
            &HSTRING::from("OK"),
            &HSTRING::from(headers),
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
        assert!(is_local_page(&super::super::PAGE.parse().unwrap()));
        for url in [
            "https://xivthecalamity.ffxiv.com.tw/settings.html",
            "https://xivthecalamity.ffxiv.com.tw/login.html?other",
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
