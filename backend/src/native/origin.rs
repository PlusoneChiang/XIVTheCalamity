use anyhow::Result;
use wry::{WebView, WebViewBuilder};

pub(super) const CSP: &str = concat!(
    "default-src 'none'; script-src 'unsafe-inline' https://www.google.com/recaptcha/ https://www.gstatic.com/recaptcha/; ",
    "style-src 'unsafe-inline'; font-src 'self'; frame-src https://www.google.com/recaptcha/ https://recaptcha.google.com/recaptcha/; ",
    "connect-src https://www.google.com/recaptcha/; img-src data: https://www.gstatic.com; form-action 'none'; base-uri 'none'"
);

#[cfg(target_os = "windows")]
#[path = "windows_origin.rs"]
mod windows;

#[cfg(target_os = "windows")]
pub(super) const PAGE: &str = "https://xivthecalamity.ffxiv.com.tw/login.html";
#[cfg(not(target_os = "windows"))]
pub(super) const PAGE: &str = "xivtc://xivthecalamity.ffxiv.com.tw/login.html";

#[cfg(target_os = "windows")]
const FONT_URL: &str = "https://xivthecalamity.ffxiv.com.tw/NotoSansTC-Regular.ttf";
#[cfg(not(target_os = "windows"))]
const FONT_URL: &str = "xivtc://xivthecalamity.ffxiv.com.tw/NotoSansTC-Regular.ttf";

#[test]
fn login_font_resolves_to_packaged_resource() {
    let html = include_str!("card.html");
    let (_, src) = html.split_once("src: url('").unwrap();
    let (path, _) = src.split_once("')").unwrap();
    let page = reqwest::Url::parse(PAGE).unwrap();
    assert_eq!(page.join(path).unwrap().as_str(), FONT_URL);
    assert!(CSP.contains("font-src 'self'"));
}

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
                if request.method() == "GET" && *request.uri() == FONT_URL {
                    return Response::builder()
                        .header("Content-Type", "font/ttf")
                        .body(Cow::Borrowed(crate::theme::noto_sans_tc()))
                        .unwrap();
                }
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
    #[cfg(target_os = "linux")]
    configure_linux_card(view);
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

pub(super) fn dismiss(view: Option<WebView>) {
    let Some(view) = view else { return };
    #[cfg(target_os = "linux")]
    let display = {
        use gtk::prelude::*;
        use wry::WebViewExtUnix;
        let display = view.webview().display();
        if let Err(error) = view.set_visible(false) {
            eprintln!("Hide login card: {error}");
        }
        display.sync();
        display
    };
    drop(view);
    #[cfg(target_os = "linux")]
    {
        // CPUI stops pumping GTK once the last WebView is gone. Flush Wry's
        // XDestroyWindow on the GTK connection before CPUI repaints the parent.
        display.sync();
        pump();
        display.flush();
    }
}

#[cfg(target_os = "linux")]
fn configure_linux_card(view: &WebView) {
    use gtk::prelude::*;
    use wry::WebViewExtUnix;
    let widget = view.webview();
    if let Some(window) = widget.toplevel() {
        window.set_app_paintable(true);
    }
    widget.connect_button_press_event(|webview, event| {
        // Target WebKit's own window. The foreign Wry container only routes
        // keystrokes while the pointer is over the form.
        if let Some(child) = webview.window().and_downcast::<gdkx11::X11Window>() {
            set_card_focus(webview, child.xid(), event.time(), true);
        }
        gtk::glib::Propagation::Proceed
    });
    // Wry realizes even a hidden X11 child during construction. Its WebKit
    // widget can inherit a 24-bit visual, discarding the card's alpha. GTK
    // only accepts a new visual before realization, so reset it before showing.
    if let Some(visual) = widget.screen().and_then(|screen| screen.rgba_visual())
        && widget.visual().as_ref() != Some(&visual)
    {
        widget.unrealize();
        widget.set_visual(Some(&visual));
    }
}

#[cfg(target_os = "linux")]
fn set_card_focus(
    widget: &impl gtk::prelude::IsA<gtk::Widget>,
    target: x11::xlib::Window,
    time: u32,
    focused: bool,
) {
    use gtk::{gdk, prelude::*};
    use x11::xlib;
    let Ok(display) = widget.display().downcast::<gdkx11::X11Display>() else {
        return;
    };
    // SAFETY: the button press identifies a mapped window on this GTK thread's X display.
    unsafe {
        xlib::XSetInputFocus(
            display.xdisplay(),
            target,
            xlib::RevertToParent,
            time.into(),
        );
    }
    if focused {
        widget.grab_focus();
    }
    // The embedded GTK toplevel doesn't receive normal window-manager focus events.
    if widget.has_focus() != focused {
        let mut event = gdk::Event::new(gdk::EventType::FocusChange);
        if let Some(focus) = event.downcast_mut::<gdk::EventFocus>() {
            focus.as_mut().in_ = focused.into();
            widget.send_focus_change(&event);
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) fn focus_parent(view: &WebView, ui: &cpui::Ui<'_>) {
    use cpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use gtk::prelude::*;
    use wry::WebViewExtUnix;
    let widget = view.webview();
    if widget.has_focus()
        && let Ok(handle) = ui.window_handle()
        && let RawWindowHandle::Xlib(parent) = handle.as_raw()
    {
        set_card_focus(&widget, parent.window, 0, false);
    }
}

#[cfg(target_os = "linux")]
pub(super) fn gtk_scale(view: &WebView) -> i32 {
    use gtk::prelude::*;
    use wry::WebViewExtUnix;
    view.webview().scale_factor()
}

#[cfg(target_os = "linux")]
pub(super) fn zoom_card(view: &WebView, (scale, gtk): (f32, i32)) -> wry::Result<()> {
    // WebKit already applies GTK's integer device scale.
    view.zoom(f64::from(scale) / f64::from(gtk))
}

#[cfg(target_os = "linux")]
pub(super) fn sync_backdrop(view: &WebView, theme: usize, scale: f32) -> Result<()> {
    use base64::Engine;
    // X11 child windows replace their parent's pixels. Composite the same
    // translucent card inside WebKit so its surface retains the desktop alpha.
    let image = backdrop(theme, scale)?;
    let png = image.save_to_bufferv("png", &[])?;
    let data = base64::engine::general_purpose::STANDARD.encode(png);
    view.evaluate_script(&format!(
        "document.documentElement.style.background = 'url(data:image/png;base64,{data}) left top / 324px 614px no-repeat'"
    ))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn backdrop(theme: usize, scale: f32) -> Result<gtk::gdk_pixbuf::Pixbuf> {
    use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
    struct Frame(usize, Option<cpui::Bitmap>);
    impl cpui::App for Frame {
        fn ui(&mut self, ui: &mut cpui::Ui) {
            ui.stack()
                .fill()
                .children(|ui| super::launcher_background(ui, self.0, self.1.as_ref()));
        }
    }
    let mut target = cpui::Offscreen::new_transparent(910., 682., scale)?;
    let mut ctx = cpui::Context::new(super::palette(theme));
    ctx.frame(&mut target, &mut Frame(theme, super::mask(theme)));
    let image = target.snapshot();
    let bounds = super::card_bounds(false, scale);
    let (x, y): (i32, i32) = bounds.position.to_physical::<i32>(1.).into();
    let (width, height): (u32, u32) = bounds.size.to_physical::<u32>(1.).into();
    let (x, width, height) = (x as usize, width as usize, height as usize);
    let mut rgba = Vec::with_capacity(width * height * 4);
    // CPUI stores premultiplied ARGB. PNG uses straight RGBA.
    for row in image
        .pixels
        .chunks_exact(image.width as usize)
        .skip(y as usize)
        .take(height)
    {
        for pixel in &row[x..x + width] {
            let [a, r, g, b] = pixel.to_be_bytes();
            let straight =
                |c: u8| ((c as u32 * 255 + a as u32 / 2) / a.max(1) as u32).min(255) as u8;
            rgba.extend([straight(r), straight(g), straight(b), a]);
        }
    }
    Ok(Pixbuf::from_mut_slice(
        rgba,
        Colorspace::Rgb,
        true,
        8,
        width as i32,
        height as i32,
        (width * 4) as i32,
    ))
}

#[cfg(target_os = "linux")]
#[test]
fn login_backdrop_keeps_glass_alpha_across_themes() {
    for theme in 0..super::theme::THEME_NAMES.len() {
        let image = backdrop(theme, 1.).unwrap();
        assert_eq!((image.width(), image.height()), (324, 614));
        let bytes = image.read_pixel_bytes();
        assert!(
            (1..255).contains(&bytes[(300 * 324 + 162) * 4 + 3]),
            "theme {theme}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn login_card_tracks_fractional_parent_scale() {
    for (compact, height) in [(false, 768), (true, 718)] {
        let bounds = super::card_bounds(compact, 1.25);
        assert_eq!(
            bounds.position.to_physical::<i32>(2.),
            wry::dpi::PhysicalPosition::new(710, 63)
        );
        assert_eq!(
            bounds.size.to_physical::<u32>(2.),
            wry::dpi::PhysicalSize::new(405, height)
        );
    }
    let image = backdrop(0, 1.25).unwrap();
    assert_eq!((image.width(), image.height()), (405, 768));
}
