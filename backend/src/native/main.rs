#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]
mod accounts;
mod benchmark;
#[cfg(target_os = "macos")]
#[path = "../bootstrap.rs"]
mod bootstrap;
mod game_progress;
mod konami;
mod log;
mod login;
#[cfg(target_os = "macos")]
mod mac;
mod news;
mod notice;
mod origin;
mod progress;
#[cfg(target_os = "macos")]
mod relaunch;
mod runtime;
mod settings;
mod setup;
mod theme;
mod updater;
mod wine_progress;

use cpui::{App, Bitmap, Color, ColorStop, Font, GradientShape, Options, Rect, Sizing, Ui};
use runtime::{Action, DalamudCheck, Job, Outcome, Stage};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};
use theme::{background, mask, palette};
use wry::{
    WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};
use xivthecalamity::config;

const RADIUS: f32 = 16.;
const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);
// AppKit uses points, while Windows and Linux use 96 logical pixels per inch.
const TITLE_FONT: Font = Font::ui(14.);
const APP_TITLE: &str = concat!("XIVTheCalamity v", env!("CARGO_PKG_VERSION"));

// Noto Sans TC at 14px: center the visible strokes in the 30px capsule.
// The descenders in the app name and "Settings" extend below the baseline.
fn title_y(label: &str) -> f32 {
    match label {
        APP_TITLE | "Settings" => 9.5,
        _ => 11.,
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    News,
    Settings,
}

fn countdown(seconds: i64, english: bool) -> String {
    if seconds < 0 {
        return if english {
            "Less than 1 hour"
        } else {
            "不足 1 小時"
        }
        .into();
    }
    let units = if english {
        ["days", "hours", "min", "sec"]
    } else {
        ["天", "小時", "分", "秒"]
    };
    [
        seconds / 86400,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60,
    ]
    .into_iter()
    .zip(units)
    .filter(|(n, unit)| *n > 0 || (seconds == 0 && *unit == units[3]))
    .map(|(n, unit)| format!("{n} {unit}"))
    .collect::<Vec<_>>()
    .join(" ")
}

fn card_bounds(compact: bool, scale: f32) -> wry::Rect {
    let bounds = wry::Rect {
        position: LogicalPosition::new(568., 50.).into(),
        size: LogicalSize::new(324., if compact { 574. } else { 614. }).into(),
    };
    // X11 and GTK can infer a different DPI from the CPUI parent.
    if cfg!(target_os = "linux") {
        wry::Rect {
            position: bounds.position.to_physical::<i32>(scale.into()).into(),
            size: bounds.size.to_physical::<u32>(scale.into()).into(),
        }
    } else {
        bounds
    }
}

struct Launcher {
    setup: setup::Setup,
    game_path: String,
    show_dalamud: bool,
    dalamud_check: DalamudCheck,
    konami: konami::Konami,
    card_hidden: bool,
    card_compact: bool,
    #[cfg(target_os = "linux")]
    card_scale: (f32, i32),
    news: news::News,
    page: Page,
    english: bool,
    benchmark: benchmark::Benchmark,
    updater: updater::Updater,
    debug: bool,
    previous_game: Option<Job>,
    auto_prepare: bool,
    game_update_failed: bool,
    wine_update_failed: bool,
    progress_completion: Option<(progress::Completion, Instant)>,
    settings: settings::Settings,
    root: std::path::PathBuf,
    login: login::Login,
    subscription: Option<login::Subscription>,
    first_frame: bool,
    #[cfg(target_os = "macos")]
    blur: mac::Blur,
    start: Instant,
    theme: usize,
    masks: [Option<Bitmap>; 4],
    view: Option<WebView>,
    ready: Rc<Cell<bool>>,
    visible: bool,
    error: Option<(&'static str, &'static str)>,
    job: Option<Job>,
    status: String,
    closing: bool,
    transition: Instant,
    opening: bool,
    from: f32,
}
const TRANSITION: f32 = 0.9;
fn expansion(from: f32, opening: bool, t: f32) -> f32 {
    let target = if opening { 1. } else { 0. };
    target + (from - target) * (1. - (t / TRANSITION).clamp(0., 1.)).powi(4)
}
impl Launcher {
    fn busy(&self) -> bool {
        self.job.is_some() || self.benchmark.busy() || self.settings.busy() || self.updater.busy()
    }
    fn reload(&mut self, ui: &mut Ui<'_>) {
        let result = config::active(&self.root).and_then(|name| config::load(&self.root, &name));
        match result {
            Ok(cfg) => {
                self.debug = cfg["launcher"]["developmentMode"] == true;
                self.updater.configure(&cfg["launcher"]);
                log::debug(&self.root, self.debug, "Configuration reloaded");
                let path = cfg["game"]["gamePath"].as_str().unwrap_or_default();
                if path != self.game_path {
                    self.game_path = path.to_owned();
                    self.auto_prepare = !path.is_empty();
                    self.game_update_failed = false;
                }
                self.dalamud_check.reload(
                    &cfg,
                    self.previous_game
                        .as_ref()
                        .is_some_and(|game| !game.handle.is_finished()),
                );
                self.show_dalamud = cfg["launcher"]["showDalamudTab"] == true;
                self.english = cfg["launcher"]["language"] == "en-US";
                let theme = theme::theme_index(cfg["launcher"]["theme"].as_str().unwrap_or(""));
                if self.theme != theme {
                    self.theme = theme;
                    ui.set_theme(palette(theme));
                    if self.masks[theme].is_none() {
                        self.masks[theme] = mask(theme);
                    }
                }
                if self.visible
                    && let Err(e) = self.sync_theme()
                {
                    eprintln!("{e}");
                }
            }
            Err(err) => self.status = err.to_string(),
        }
        ui.request_repaint();
    }
    fn dalamud_pending(&self) -> bool {
        self.dalamud_check.pending
            && !self.game_path.is_empty()
            && !self.game_update_failed
            && !self.wine_update_failed
    }
    fn launch_blocked(&self) -> bool {
        self.game_update_failed || self.wine_update_failed
    }
    fn start_job(&mut self, action: Action, ui: &mut Ui<'_>) {
        if self.busy() || self.setup.is_open() {
            return;
        }
        if matches!(action, Action::Play(..) | Action::Test) && self.launch_blocked() {
            self.settings.notice(
                ui,
                notice::Kind::Error,
                if self.english {
                    "Update failed. Launch disabled."
                } else {
                    "更新失敗，無法啟動遊戲。"
                }
                .into(),
            );
            return;
        }
        self.auto_prepare = false;
        if matches!(action, Action::Prepare | Action::Wine | Action::Dalamud) {
            self.progress_completion = None;
        }
        let testing = matches!(action, Action::Test);
        if self.game_path.is_empty() && testing {
            self.settings.notice(
                ui,
                notice::Kind::Warning,
                if self.english {
                    "No game installation directory configured"
                } else {
                    "尚未設定遊戲安裝目錄"
                }
                .into(),
            );
            return;
        }
        if self.game_path.is_empty() && !matches!(action, Action::Wine) {
            self.setup.open();
            ui.request_repaint();
            return;
        }
        // Only a successful automatic update can release its launch guard.
        match action {
            Action::Prepare => self.game_update_failed = true,
            Action::Wine => self.wine_update_failed = true,
            Action::Dalamud => self.dalamud_check.begin(),
            _ => {}
        }
        match Job::start(action, self.dalamud_check) {
            Ok(job) => {
                self.job = Some(job);
                self.status.clear();
            }
            Err(err) => self
                .settings
                .notice(ui, notice::Kind::Error, err.to_string()),
        }
        ui.request_repaint();
    }
    fn overlays(&mut self, ui: &mut Ui, editable: bool) {
        let english = self.english;
        let tr = |zh: &'static str, en: &'static str| if english { en } else { zh };
        let remind = self.game_path.is_empty()
            && !self.setup.is_open()
            && !self.updater.modal()
            && self.subscription.is_none();
        if remind && setup::reminder(ui, english, self.theme, self.updater.minimized()) {
            self.setup.open();
            ui.request_repaint();
        }
        if self.setup.is_open() {
            match self.setup.show(ui, &self.root, english, self.theme) {
                setup::Outcome::None => {}
                choice => {
                    self.settings.refresh();
                    self.reload(ui);
                    self.auto_prepare = choice == setup::Outcome::Installed;
                }
            }
        } else if ui.is_dialog_open("konami") {
            if let Some(enabled) = konami::dialog(ui, english, self.theme) {
                match config::set_dalamud_enabled(&self.root, enabled) {
                    Ok(_) => {
                        self.settings.konami_saved();
                        self.reload(ui);
                        self.settings.notice(
                            ui,
                            notice::Kind::Info,
                            tr("設定已儲存", "Setting saved").into(),
                        );
                    }
                    Err(e) => self.settings.notice(
                        ui,
                        notice::Kind::Error,
                        format!("{}: {e}", tr("無法儲存設定", "Unable to save setting")),
                    ),
                }
                ui.request_repaint();
            }
        } else if !self.settings.modal(ui) {
            self.updater
                .overlay(ui, self.theme, editable, english, remind);
        }
    }
    fn masked_form(&self, p: &mut cpui::Painter, ink: Color) {
        let white = Color::hex(0xffffff);
        let tr = |zh: &'static str, en: &'static str| if self.english { en } else { zh };
        // A native child cannot be composited under the scrim. Keep the empty form visible without mirroring credentials.
        for (y, label) in [
            (75., tr("帳號 (Email)", "Account (Email)")),
            (168., tr("密碼", "Password")),
            (261., tr("OTP 驗證碼", "OTP Code")),
        ] {
            p.text(Font::ui(14.), (593., y), label, ink.alpha(0.9));
            p.rounded(Rect::new(593., y + 25., 274., 44.), 8., ink.alpha(0.1));
        }
        for (y, label) in [
            (354., tr("記住帳號密碼", "Remember Account & Password")),
            (380., tr("自動填入 OTP", "Auto-fill OTP")),
        ] {
            p.rounded(Rect::new(593., y, 18., 18.), 5., ink.alpha(0.3));
            p.text(Font::ui(14.), (619., y), label, ink);
        }
        p.rounded(
            Rect::new(593., 422., 274., 46.),
            8.,
            Color::hex(if self.theme == 2 { 0x1b668c } else { 0xe94560 }),
        );
        let label = tr("登入遊戲", "Login to Game");
        let font = Font::ui(16.).bold();
        p.text(
            font,
            (730. - p.measure(font, label) / 2., 435.),
            label,
            white,
        );
    }
    fn session_card(&mut self, ui: &mut Ui, stage: Option<&Stage>, ink: Color) {
        let english = self.english;
        let white = Color::hex(0xffffff);
        let tr = |zh: &'static str, en: &'static str| if english { en } else { zh };
        if let Some(info) = self.subscription.as_ref() {
            let mut reset = false;
            let mut play = None;
            let expired = tr(
                "⚠️ Session 已超過 3 小時，請重新登入以避免無法啟動遊戲",
                "⚠️ Session has exceeded 3 hours, please re-login to avoid launch failure",
            );
            ui.column().pl(593).pt(75).children(|ui| {
                ui.scroll().w(282).h(564).children(|ui| {
                    ui.column()
                        .w(274)
                        .gap(16)
                        .items_center()
                        .text_color(ink)
                        .children(|ui| {
                            ui.canvas(80., 80.).paint(|p| {
                                p.fill_gradient(
                                    Rect::new(0., 0., 80., 80.),
                                    40.,
                                    GradientShape::Linear(135.),
                                    &[
                                        ColorStop::new(Color::hex(0x10b981), 0.),
                                        ColorStop::new(Color::hex(0x059669), 1.),
                                    ],
                                );
                                let font = Font::ui(48.);
                                p.text(font, ((80. - p.measure(font, "✓")) / 2., 10.), "✓", white);
                            });
                            ui.heading(tr("登入成功！", "Login Successful!"))
                                .text_size(16)
                                .text_color(Color::hex(0x10b981));
                            let remaining = info.expires.saturating_duration_since(Instant::now());
                            let elapsed = login::SESSION_TTL.saturating_sub(remaining).as_secs();
                            let kind = match info.kind {
                                0 => tr("免費試玩", "Free Trial"),
                                1 => tr("水晶訂閱", "Crystal Subscription"),
                                2 => tr("信用卡訂閱", "Credit Card Subscription"),
                                _ => tr("未知", "Unknown"),
                            };
                            let subscription = if info.kind == 0 && info.remain == 0 {
                                tr("無限制", "Unlimited").into()
                            } else {
                                countdown(info.remain.saturating_sub(elapsed as i64), english)
                            };
                            ui.column().w(274).gap(7).text_size(14).children(|ui| {
                                for (name, value) in [
                                    (tr("訂閱方式：", "Subscription Type: "), kind.to_owned()),
                                    (tr("剩餘時間：", "Remaining Time: "), subscription),
                                    (
                                        tr("Session 已建立：", "Session Obtained: "),
                                        countdown(elapsed as i64, english),
                                    ),
                                ] {
                                    ui.text(name).text_color(ink.alpha(0.68));
                                    ui.row().pl(14).children(|ui| {
                                        ui.text(value).font_semibold().w(255);
                                    });
                                }
                            });
                            if !remaining.is_zero() {
                                ui.request_repaint_after(Duration::from_secs(1));
                            }
                            if info.storage_warning {
                                ui.text(tr(
                                    "登入成功，無法儲存帳號偏好。",
                                    "Signed in, but could not save account preferences.",
                                ))
                                .w(268);
                            }
                            let updating = stage.is_some_and(Stage::is_update)
                                || self.settings.wine_pending
                                || self.auto_prepare
                                || self.dalamud_pending();
                            let starting = matches!(stage, Some(Stage::Starting));
                            let running = matches!(stage, Some(Stage::Running));
                            let label = if running {
                                tr("遊戲已啟動", "Game launched")
                            } else if starting {
                                tr("啟動中...", "Launching...")
                            } else if updating {
                                tr("更新中", "Updating")
                            } else if self.launch_blocked() {
                                tr("更新失敗", "Update failed")
                            } else if self.game_path.is_empty() {
                                tr("安裝遊戲", "Install Game")
                            } else {
                                tr("🎮 啟動遊戲", "🎮 Launch Game")
                            };
                            if ui
                                .button(label)
                                .danger()
                                .large()
                                .w_fill()
                                .disabled(
                                    self.busy()
                                        || updating
                                        || self.launch_blocked()
                                        || remaining.is_zero(),
                                )
                                .clicked()
                            {
                                play = Some(Action::Play(info.session.clone(), info.expires));
                            }
                            reset = ui
                                .button(tr("🔄 重新登入", "🔄 Re-login"))
                                .w_fill()
                                .disabled(updating || starting)
                                .clicked();
                            if remaining.is_zero() && !running && !starting {
                                ui.text(expired).w(274);
                            }
                            if !self.status.is_empty() {
                                ui.text(&self.status).w(272);
                            }
                        });
                });
            });
            if let Some(action) = play {
                self.start_job(action, ui);
            }
            if reset && matches!(stage, None | Some(Stage::Running)) {
                if let Some(game) = self.job.take() {
                    self.previous_game = Some(game);
                }
                self.subscription = None;
                self.status.clear();
                self.reset_card(ui);
            }
        } else if self.error.is_some() {
            ui.column().pl(681).pt(370).children(|ui| {
                if ui.button(tr("重新載入", "Reload")).clicked() {
                    self.reset_card(ui);
                }
            });
        }
    }
    fn dismiss_card(&mut self, ui: &mut Ui<'_>) {
        origin::dismiss(self.view.take());
        self.visible = false;
        ui.request_repaint();
    }
    fn reset_card(&mut self, ui: &mut Ui<'_>) {
        self.settings.select_account(String::new());
        self.start = Instant::now();
        self.dismiss_card(ui);
        self.ready = Rc::default();
        self.error = None;
        self.login = Default::default();
    }
    fn sync_theme(&self) -> wry::Result<()> {
        if let Some(view) = &self.view {
            #[cfg(target_os = "linux")]
            if let Err(e) = origin::sync_backdrop(view, self.theme, self.card_scale.0) {
                eprintln!("Login backdrop: {e}");
            }
            view.evaluate_script(&format!(
                "document.documentElement.lang='{}';document.documentElement.dataset.theme='{}';document.body.classList.toggle('light',{})",
                if self.english { "en" } else { "zh-TW" },
                theme::THEME_NAMES[self.theme],
                self.theme == 1
            ))?;
        }
        Ok(())
    }
    fn load(&mut self, ui: &Ui<'_>) -> anyhow::Result<()> {
        origin::init(ui)?;
        let ready = self.ready.clone();
        #[cfg(windows)]
        let mut context = {
            let local = dirs::data_local_dir()
                .ok_or_else(|| anyhow::anyhow!("LOCALAPPDATA unavailable"))?;
            wry::WebContext::new(Some(local.join("XIVTheCalamity").join("WebView2")))
        };
        #[cfg(windows)]
        let builder = WebViewBuilder::new_with_web_context(&mut context);
        #[cfg(not(windows))]
        let builder = WebViewBuilder::new();
        let builder = builder
            .with_bounds(card_bounds(self.card_compact, ui.scale_factor()))
            .with_visible(false)
            .with_focused(false)
            .with_transparent(true);
        let view = self.login.build(ui, builder, ready, &self.root)?;
        #[cfg(target_os = "linux")]
        {
            self.card_scale = (ui.scale_factor(), origin::gtk_scale(&view));
            origin::zoom_card(&view, self.card_scale)?;
        }
        self.view = Some(view);
        Ok(())
    }
}
impl App for Launcher {
    fn close_requested(&mut self, window: cpui::Window) -> bool {
        if window != cpui::Window::MAIN {
            return window != benchmark::run_window() || !self.benchmark.busy();
        }
        if self.updater.busy() || self.settings.busy() || self.benchmark.busy() {
            return false;
        }
        if let Some(job) = &self.job
            && !matches!(job.stage(), Stage::Running)
        {
            job.cancel();
            self.closing = true;
            return false;
        }
        true
    }
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.benchmark.poll(ui);
        if ui.window() != cpui::Window::MAIN {
            let editable = !self.busy()
                && !self.login.busy.get()
                && !self.setup.is_open()
                && !self.updater.modal();
            self.benchmark
                .show(ui, &self.root, self.theme, editable, self.english);
            return;
        }
        if self.view.is_some() {
            origin::pump();
            #[cfg(target_os = "linux")]
            if ui.input().pressed
                && let Some(view) = &self.view
            {
                origin::focus_parent(view, ui);
            }
            #[cfg(target_os = "linux")]
            ui.request_repaint_after(Duration::from_millis(33));
        }
        self.settings.poll();
        if self.settings.busy() {
            ui.request_repaint_after(Duration::from_millis(200));
        }
        let settings_modal = self.settings.modal(ui);
        self.login.locked.set(
            self.busy()
                || settings_modal
                || self.setup.is_open()
                || self.updater.modal()
                || ui.is_dialog_open("konami"),
        );
        if let Some(email) = self.login.selection.take() {
            self.settings.select_account(email);
        }
        if self.login.poll(self.view.as_ref()) {
            self.settings.refresh();
            self.reload(ui);
        }
        if (self.auto_prepare || self.settings.wine_pending || self.dalamud_pending())
            && !self.setup.is_open()
            && !self.updater.modal()
            && !self.busy()
            && (self.settings.wine_pending
                || self.login.accounts_ready.get()
                || self.error.is_some()
                || self.subscription.is_some())
        {
            let wine = std::mem::take(&mut self.settings.wine_pending);
            let action = if self.auto_prepare {
                Action::Prepare
            } else if wine {
                Action::Wine
            } else {
                Action::Dalamud
            };
            self.start_job(action, ui);
        }
        let checking = self.updater.checking();
        self.updater.poll(ui);
        if checking && !self.updater.checking() {
            log::debug(
                &self.root,
                self.debug,
                format_args!(
                    "Launcher update check completed: update_available={}",
                    self.updater.modal()
                ),
            );
        }
        self.konami.listen(
            ui,
            self.page == Page::Settings
                && !settings_modal
                && !self.setup.is_open()
                && !self.updater.modal()
                && !self.busy()
                && !self.login.busy.get(),
        );
        let elapsed = self.start.elapsed();
        if let Some(result) = self.login.result.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.login.busy.set(false);
            log::debug(
                &self.root,
                self.debug,
                format_args!("Login completed: success={}", result.is_ok()),
            );
            match result {
                Ok(info) => {
                    self.settings.select_account(info.email.clone());
                    self.subscription = Some(info);
                    self.dismiss_card(ui);
                    self.login = Default::default();
                }
                Err(message) => {
                    if let Some(view) = &self.view
                        && view
                            .evaluate_script(&format!("loginError({message})"))
                            .is_err()
                    {
                        self.error =
                            Some(("登入失敗，請重新載入", "Sign-in failed. Please reload."));
                        self.dismiss_card(ui);
                    }
                }
            }
        }
        if !self.visible && self.error.is_none() && self.subscription.is_none() {
            if self.first_frame {
                self.first_frame = false;
                let _ = log::write(
                    &self.root,
                    "INFO",
                    concat!("XIVTheCalamity ", env!("CARGO_PKG_VERSION"), " started"),
                );
                log::debug(
                    &self.root,
                    self.debug,
                    format_args!(
                        "Launcher startup: os={} arch={} theme={} elapsed_ms={}",
                        std::env::consts::OS,
                        std::env::consts::ARCH,
                        theme::THEME_NAMES[self.theme],
                        elapsed.as_millis()
                    ),
                );
                self.updater.check(&self.root);
                self.start = Instant::now();
            } else if self.view.is_none() {
                if let Err(e) = self.load(ui) {
                    eprintln!("WebView: {e}");
                    self.error = Some(if cfg!(target_os = "linux") {
                        (
                            "登入卡片需要 X11 與 WebKitGTK",
                            "Sign-in requires X11 and WebKitGTK.",
                        )
                    } else {
                        ("無法載入登入卡片", "Could not load the sign-in form.")
                    })
                }
            } else if self.ready.get() {
                match self
                    .sync_theme()
                    .and_then(|_| self.view.as_ref().unwrap().set_visible(!self.card_hidden))
                {
                    Ok(()) => {
                        self.visible = true;
                        log::debug(
                            &self.root,
                            self.debug,
                            format_args!("Login card ready: elapsed_ms={}", elapsed.as_millis()),
                        );
                    }
                    Err(e) => {
                        eprintln!("WebView: {e}");
                        self.error = Some(("無法載入登入卡片", "Could not load the sign-in form."))
                    }
                }
            }
            if elapsed.as_secs() > 12 && !self.visible {
                self.error = Some(("登入卡片載入逾時", "Sign-in form timed out."))
            }
            ui.request_repaint_after(Duration::from_millis(30));
        }
        let finished = self
            .job
            .as_ref()
            .is_some_and(|job| job.handle.is_finished());
        let mut stage = self
            .job
            .as_ref()
            .map(|job| job.observe(&mut self.previous_game));
        if finished {
            let job = self.job.take().unwrap();
            let stage = stage.take().unwrap();
            let result = job
                .handle
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("遊戲啟動程序異常結束")));
            let prepared = matches!(result, Ok(Outcome::Prepared { .. }));
            match &result {
                Ok(Outcome::Exited(code)) => log::debug(
                    &self.root,
                    self.debug,
                    format_args!("Game exited: test={} code={code}", job.test_launch),
                ),
                Err(_) => log::debug(
                    &self.root,
                    self.debug,
                    format_args!(
                        "Game worker failed: test={} stage={stage:?}",
                        job.test_launch
                    ),
                ),
                _ => {}
            }
            if job.test_launch {
                if let Some((kind, message)) = test_feedback(result, self.english) {
                    self.settings.notice(ui, kind, message);
                }
            } else {
                self.status = match result {
                    Ok(Outcome::DalamudReady) => {
                        self.dalamud_check.complete();
                        if matches!(&stage, Stage::Dalamud(data) if data["isComplete"] == true) {
                            self.progress_completion =
                                Some((progress::Completion::Dalamud, Instant::now()));
                        }
                        String::new()
                    }
                    Ok(Outcome::Prepared {
                        game_updated,
                        completion,
                    }) => {
                        self.wine_update_failed = false;
                        if game_updated {
                            self.game_update_failed = false;
                        }
                        if self.dalamud_pending() {
                            ui.request_repaint();
                        }
                        let done = if game_updated {
                            Some(progress::Completion::Game)
                        } else {
                            completion.map(progress::Completion::Environment)
                        };
                        self.progress_completion = done.map(|kind| (kind, Instant::now()));
                        String::new()
                    }
                    Ok(Outcome::Exited(code)) => {
                        let cfg = config::active(&self.root)
                            .and_then(|name| config::load(&self.root, &name))
                            .unwrap_or_default();
                        if code != 0 && cfg["launcher"]["nonZeroExitError"] != false {
                            if self.english {
                                format!("Game exited abnormally (Exit Code: {code})")
                            } else {
                                format!("遊戲異常結束 (Exit Code: {code})")
                            }
                        } else {
                            if cfg["launcher"]["exitWithGame"] == true
                                && self.subscription.is_some()
                            {
                                ui.close_window();
                            }
                            "遊戲已結束".into()
                        }
                    }
                    Err(err) if self.subscription.is_none() => {
                        self.settings
                            .notice(ui, notice::Kind::Error, err.to_string());
                        String::new()
                    }
                    Err(err) => err.to_string(),
                };
            }
            let _ = log::write(
                &self.root,
                "INFO",
                if prepared {
                    "Environment ready"
                } else {
                    "Game worker finished"
                },
            );
        }
        if self.closing && matches!(stage, None | Some(Stage::Running)) {
            ui.close_window();
            return;
        }
        if self
            .progress_completion
            .is_some_and(|(kind, at)| at.elapsed() >= kind.duration())
            || self.updater.busy()
        {
            self.progress_completion = None;
        }
        let english = self.english;
        let title = progress::title(
            stage.as_ref(),
            self.updater.progress(english),
            self.updater.checking(),
            self.progress_completion.map(|(kind, _)| kind),
            english,
        );
        let active = title.is_some();
        let (label, pct) = title.unwrap_or_else(|| (APP_TITLE.into(), 0.));
        let t = self.transition.elapsed().as_secs_f32();
        let expand = expansion(self.from, self.opening, t);
        if active != self.opening {
            self.from = expand;
            self.transition = Instant::now();
            self.opening = active;
        }
        if active || expand > 0. {
            ui.request_repaint_after(FRAME_INTERVAL);
        } else if matches!(stage, Some(Stage::Starting)) {
            ui.request_repaint_after(Duration::from_millis(50));
        } else if self.job.is_some() {
            ui.request_repaint_after(Duration::from_millis(500));
        }
        let tr = |zh: &'static str, en: &'static str| if english { en } else { zh };
        let ink = Color::hex(if self.theme == 1 { 0x1a1a2e } else { 0xffffff });
        let mut testing = self.job.as_ref().is_some_and(|job| job.test_launch);
        ui.stack()
            .fill()
            .disabled(testing)
            .rounded(RADIUS)
            .overflow_hidden()
            .children(|ui| {
                launcher_background(ui, self.theme, self.masks[self.theme].as_ref());
                let menu_label = if self.page == Page::News {
                    tr("設定", "Settings")
                } else {
                    tr("返回公告", "News")
                };
                let menu_w = if matches!(menu_label, "Settings" | "返回公告") {
                    86.
                } else {
                    64.
                };
                let menu_x = if cfg!(target_os = "macos") {
                    900. - menu_w
                } else {
                    10.
                };
                ui.canvas(Sizing::FILL, Sizing::FILL).paint(|p| {
                    let rect = Rect::new;
                    if self.card_hidden && self.subscription.is_none() {
                        self.masked_form(p, ink);
                    } else if !self.visible && self.subscription.is_none() {
                        let font = Font::ui(14.);
                        let message = self
                            .error
                            .map(|(zh, en)| tr(zh, en))
                            .unwrap_or(tr("正在載入登入卡片…", "Loading sign-in form…"));
                        p.text(
                            font,
                            (730. - p.measure(font, message) / 2., 330.),
                            message,
                            ink,
                        );
                    }

                    let mut font = TITLE_FONT;
                    let mut label = label;
                    if p.measure(font, &label) > 658. {
                        match stage {
                            Some(Stage::Wine(_)) => {
                                label =
                                    wine_progress::shorten(&label, |s| p.measure(font, s) <= 658.);
                            }
                            Some(Stage::GameUpdate(_) | Stage::Dalamud(_)) => {
                                font = Font::ui(12.);
                                label = game_progress::fit(&label, |s| p.measure(font, s) <= 658.);
                            }
                            _ => {}
                        }
                    }
                    let text_width = p.measure(font, &label);
                    let width = (176. + 506. * expand).max(text_width + 24.).min(682.);
                    let x = (910. - width) / 2.;
                    glass_capsule(p, x, width, 0.);
                    if expand > 0. && pct > 0. {
                        let w = (width - 6.) * pct;
                        let mut stops = Vec::new();
                        for n in 0..=64 {
                            let u = n as f32 / 64.;
                            let glow = 0.05
                                * (1. + ((u * w / 40. - t / 6.) * std::f32::consts::TAU).cos());
                            stops.push(ColorStop::new(
                                Color {
                                    r: 0.204 - 0.141 * u + glow,
                                    g: 0.827 - 0.102 * u + glow,
                                    b: 0.6 - 0.094 * u + glow,
                                    a: 0.7 * expand,
                                },
                                u,
                            ));
                        }
                        p.fill_gradient(
                            rect(x + 3., 9., w, 24.),
                            12.,
                            GradientShape::Linear(90.),
                            &stops,
                        );
                    }
                    let left = 455. - text_width / 2.;
                    let y = title_y(&label) + (TITLE_FONT.size - font.size) * 0.7;
                    if expand > 0. {
                        p.text(
                            font,
                            (left, y + 1.),
                            &label,
                            Color::hex(0).alpha(0.5 * expand),
                        );
                    }
                    p.text(font, (left, y), label, ink.alpha(0.92 + 0.08 * expand));
                });
                title_bar(ui, ink, cfg!(target_os = "macos"));
                self.session_card(ui, stage.as_ref(), ink);
                if menu_button(ui, menu_x, menu_w, menu_label, ink, self.benchmark.busy()) {
                    if self.page == Page::Settings {
                        self.settings.refresh();
                    }
                    #[cfg(not(target_os = "linux"))]
                    if self.page == Page::News
                        && let Some(view) = &self.view
                    {
                        let _ = view.focus_parent();
                    }
                    self.page = if self.page == Page::News {
                        Page::Settings
                    } else {
                        Page::News
                    };
                    ui.request_repaint();
                }
                #[cfg(target_os = "macos")]
                self.blur
                    .sync_mask(ui, self.theme, self.masks[self.theme].as_ref());
                let editable = !self.busy() && !self.login.busy.get();
                left_panel(ui, |ui| match self.page {
                    Page::News => {
                        self.news.show(ui, self.theme, self.english);
                    }
                    Page::Settings => {
                        if self
                            .settings
                            .show(ui, &self.root, self.theme, editable, self.show_dalamud)
                            .is_some()
                        {
                            self.reload(ui);
                        }
                        if std::mem::take(&mut self.settings.close_requested) {
                            self.page = Page::News;
                            ui.request_repaint();
                        }
                        if std::mem::take(&mut self.settings.benchmark) {
                            benchmark::open(ui);
                        }
                        if std::mem::take(&mut self.settings.test_launch) {
                            self.start_job(Action::Test, ui);
                            testing = self.job.as_ref().is_some_and(|job| job.test_launch);
                        }
                    }
                });
                ui.canvas(Sizing::FILL, Sizing::FILL)
                    .pointer_events_none()
                    .paint(|p| highlight(p, LEFT_CARD));
                if testing {
                    test_overlay(ui, english, elapsed);
                    return;
                }
                self.settings.show_feedback(ui, self.theme, english);
                self.overlays(ui, editable);
                if self.setup.is_open() {
                    notice::backdrop(ui, 0.8);
                } else if ui.is_dialog_open("konami") || self.settings.modal(ui) {
                    notice::backdrop(ui, 0.5);
                }
            });
        // Native child views sit above CPUI dialogs, including their scrims.
        let hidden = testing
            || self.setup.is_open()
            || self.updater.modal()
            || ui.is_dialog_open("konami")
            || self.settings.modal(ui);
        let compact = self.game_path.is_empty() || self.updater.minimized();
        if let Some(view) = &self.view {
            #[cfg(target_os = "linux")]
            let scale = (ui.scale_factor(), origin::gtk_scale(view));
            #[cfg(target_os = "linux")]
            let resized = scale != self.card_scale;
            #[cfg(not(target_os = "linux"))]
            let resized = false;
            if (self.card_compact != compact || resized)
                && let Err(e) = view.set_bounds(card_bounds(compact, ui.scale_factor()))
            {
                eprintln!("Login bounds: {e}");
            }
            #[cfg(target_os = "linux")]
            if resized {
                self.card_scale = scale;
                if let Err(e) = origin::zoom_card(view, scale) {
                    eprintln!("Login zoom: {e}");
                }
                if self.visible
                    && let Err(e) = origin::sync_backdrop(view, self.theme, scale.0)
                {
                    eprintln!("Login backdrop: {e}");
                }
            }
            if self.visible
                && self.card_hidden != hidden
                && let Err(e) = view.set_visible(!hidden)
            {
                eprintln!("Login visibility: {e}");
            }
        }
        self.card_compact = compact;
        if self.card_hidden != hidden {
            ui.request_repaint();
        }
        self.card_hidden = hidden;
    }
}

fn test_feedback(result: anyhow::Result<Outcome>, english: bool) -> Option<(notice::Kind, String)> {
    match result {
        Ok(Outcome::Exited(0 | 1) | Outcome::Prepared { .. } | Outcome::DalamudReady) => None,
        Ok(Outcome::Exited(code)) => Some((
            notice::Kind::Warning,
            if english {
                format!("Game exited abnormally, Exit Code: {code}")
            } else {
                format!("遊戲異常結束，Exit Code: {code}")
            },
        )),
        Err(err) => Some((
            notice::Kind::Error,
            if english {
                format!("Test Failed: {err}")
            } else {
                format!("測試失敗：{err}")
            },
        )),
    }
}

fn test_overlay(ui: &mut Ui, english: bool, elapsed: Duration) {
    ui.request_repaint_after(FRAME_INTERVAL);
    notice::backdrop(ui, 0.72);
    ui.column()
        .fill()
        .items_center()
        .justify_center()
        .gap(14)
        .text_color(Color::hex(0xffffff))
        .children(|ui| {
            ui.canvas(36., 36.).paint(|p| {
                let white = Color::hex(0xffffff);
                p.circle((18., 18.), 16., 3., white.alpha(0.25));
                let angle = (elapsed.as_secs_f32() % 1.) * std::f32::consts::TAU;
                let mut arc = cpui::Path::new();
                arc.arc((18., 18.), 16., angle, angle + std::f32::consts::FRAC_PI_2);
                p.stroke_path(&arc, cpui::StrokeStyle::new(3.), white);
            });
            ui.text(if english {
                "Game Running..."
            } else {
                "遊戲執行中..."
            })
            .text_size(16)
            .font_semibold();
        });
}

fn button(
    ui: &mut Ui<'_>,
    w: f32,
    h: f32,
    label: &str,
    paint: impl FnOnce(&mut cpui::Painter<'_>),
) -> (bool, cpui::Response) {
    use cpui::{CursorIcon, Key, accesskit::Role};
    let r = ui
        .canvas(w, h)
        .keys(&[Key::Enter, Key::Space])
        .aria_role(Role::Button)
        .aria_label(label)
        .paint(|p| {
            paint(p);
            if p.response().focus_ring() > 0. {
                for y in [1., h - 1.] {
                    p.line((1., y), (w - 1., y), 1.5, Color::hex(0xdfbf85));
                }
            }
        });
    if r.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    (
        r.clicked() || ui.key_pressed_on(&r, Key::Enter) || ui.key_pressed_on(&r, Key::Space),
        r,
    )
}

// Offset the outer contours towards the lower right. Cutting out the original
// silhouette keeps every shadow outside the translucent control.
fn soft_shadow(p: &mut cpui::Painter, bounds: Rect, radius: f32, spread: f32) {
    for (step, alpha) in [
        (1., 0.050),
        (2., 0.042),
        (3., 0.033),
        (4., 0.022),
        (5., 0.013),
        (6., 0.006),
    ] {
        let d = step * spread;
        let outer = Rect::new(
            bounds.x - 0.56 * d,
            bounds.y - 0.44 * d,
            bounds.w + 2. * d,
            bounds.h + 2. * d,
        );
        let mut ring = cpui::Path::new();
        ring.rounded_rect(outer, radius + d)
            .rounded_rect(bounds, radius);
        p.fill_path(&ring, cpui::FillRule::EvenOdd, Color::hex(0).alpha(alpha));
    }
}

fn highlight(p: &mut cpui::Painter, bounds: Rect) {
    let white = Color::hex(0xffffff);
    for (width, start, end) in [(3., 0.08, 0.032), (1., 0.25, 0.10)] {
        let mut rim = cpui::Path::new();
        rim.rounded_rect(bounds, RADIUS)
            .rounded_rect(bounds.inset(width, width), RADIUS - width);
        p.fill_path_gradient(
            &rim,
            cpui::FillRule::EvenOdd,
            GradientShape::Linear(155.),
            &[
                ColorStop::new(white.alpha(start), 0.),
                ColorStop::new(white.alpha(end), 1.),
            ],
            bounds,
        );
    }
}

const WINDOW_RIM: Rect = Rect::new(0., 0., 910., 682.);
const RIGHT_CARD: Rect = Rect::new(560., 42., 340., 630.);
const LEFT_CARD: Rect = Rect::new(10., 42., 540., 630.);

fn left_panel(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.column().pl(LEFT_CARD.x).pt(LEFT_CARD.y).children(|ui| {
        ui.column()
            .w(LEFT_CARD.w)
            .h(LEFT_CARD.h)
            .rounded(RADIUS)
            .overflow_hidden()
            .gap(0)
            .children(content);
    });
}

fn launcher_background(ui: &mut Ui<'_>, theme: usize, mask: Option<&Bitmap>) {
    ui.canvas(Sizing::FILL, Sizing::FILL).paint(|p| {
        background(p, theme);
    });
    if let Some(mask) = mask {
        let (w, h) = mask.size();
        let scale = (910. / w as f32).min(682. / h as f32);
        let (w, h) = (w as f32 * scale, h as f32 * scale);
        ui.column()
            .opacity(0.6)
            .pl((910. - w) / 2.)
            .pt((682. - h) / 2.)
            .children(|ui| {
                ui.image(mask).size(w, h);
            });
    }
    ui.canvas(Sizing::FILL, Sizing::FILL).paint(|p| {
        card_surfaces(p, theme);
        highlight(p, WINDOW_RIM);
    });
}

fn card_surfaces(p: &mut cpui::Painter, theme: usize) {
    soft_shadow(p, LEFT_CARD, RADIUS, 1.);
    soft_shadow(p, RIGHT_CARD, RADIUS, 1.);
    let bg = match theme {
        0 => Color::hex(0x595959).alpha(0.4),
        2 => Color::hex(0x0e243e).alpha(0.5),
        _ => Color::hex(0xbfbfbf).alpha(0.4),
    };
    p.rounded(RIGHT_CARD, RADIUS, bg);
    highlight(p, RIGHT_CARD);
}

fn button_shift(response: &cpui::Response, disabled: bool) -> f32 {
    if disabled {
        0.
    } else if response.pressed() {
        1.
    } else if response.hovered() {
        -1.
    } else {
        0.
    }
}

fn menu_button(ui: &mut Ui, x: f32, width: f32, label: &str, ink: Color, busy: bool) -> bool {
    // Keep the hit area fixed while the glass moves under the pointer.
    let (click, response) = ui
        .row()
        .pl(x)
        .pt(6)
        .children(|ui| button(ui, width, 30., label, |_| {}));
    let shift = button_shift(&response, busy);
    ui.canvas(Sizing::FILL, 42)
        .pointer_events_none()
        .paint(|p| {
            glass_capsule(p, x, width, shift);
            let font = TITLE_FONT;
            p.text(
                font,
                (
                    x + shift + (width - p.measure(font, label)) / 2.,
                    title_y(label) + shift,
                ),
                label,
                ink.alpha(if busy { 0.4 } else { 0.95 }),
            );
        });
    click && !busy
}

fn glass_capsule(p: &mut cpui::Painter<'_>, x: f32, width: f32, shift: f32) {
    let x = x + shift;
    let y = 6. + shift;
    let bounds = Rect::new(x, y, width, 30.);
    let white = Color::hex(0xffffff);
    use std::f32::consts::{FRAC_PI_2, PI};
    soft_shadow(p, bounds, 15., 0.58 - shift * 0.14);
    let silver = Color::hex(0xbfbfbf);
    p.fill_gradient(
        bounds,
        15.,
        GradientShape::Linear(180.),
        &[
            ColorStop::new(white.alpha(0.34), 0.),
            ColorStop::new(silver.alpha(0.20), 0.07),
            ColorStop::new(silver.alpha(0.08), 0.5),
            ColorStop::new(silver.alpha(0.12), 0.93),
            ColorStop::new(Color::hex(0).alpha(0.20), 1.),
        ],
    );
    for (angle, color) in [
        (-FRAC_PI_2, white.alpha(0.36)),
        (FRAC_PI_2, white.alpha(0.12)),
    ] {
        let mut path = cpui::Path::new();
        path.arc((x + 15., y + 15.), 14.5, angle.signum() * PI, angle)
            .arc((x + width - 15., y + 15.), 14.5, angle, 0.);
        p.stroke_path(&path, cpui::StrokeStyle::new(1.), color);
    }
}
fn title_bar(ui: &mut Ui<'_>, ink: Color, mac: bool) {
    use cpui::{Key, accesskit::Role};
    let (left, top, width, height, gap) = if mac {
        (12, 9, 23, 24, 0)
    } else {
        (802, 6, 30, 30, 4)
    };
    let hover = ui
        .pointer()
        .is_some_and(|(x, y)| (12.0..81.).contains(&x) && (9.0..33.).contains(&y));
    ui.row().pl(if mac { 81 } else { 106 }).children(|ui| {
        // Container::drag_window also maximizes on double-click, even for fixed windows.
        let (_, handle) = ui
            .row()
            .w(if mac { 720 } else { 696 })
            .h(42)
            .children_with_response(|_| {});
        if handle.pressed() {
            ui.drag_window();
        }
        if handle.secondary_clicked()
            && let Some((x, y)) = ui.pointer()
        {
            ui.show_window_menu(x, y);
        }
    });
    let order = if mac { [0, 1, 2] } else { [1, 2, 0] };
    let controls = ui.row().pl(left).pt(top).gap(gap).children(|ui| {
        order.map(|i| {
            let button = ui
                .canvas(width, height)
                .aria_label(["關閉", "最小化", "最大化（已停用）"][i]);
            let button = if i == 2 {
                button.aria_role(Role::Image)
            } else {
                button
                    .aria_role(Role::Button)
                    .keys(&[Key::Enter, Key::Space])
            };
            let response = button.paint(|_| {});
            if response.clicked()
                || ui.key_pressed_on(&response, Key::Enter)
                || ui.key_pressed_on(&response, Key::Space)
            {
                match i {
                    0 => ui.request_close(),
                    1 => ui.minimize_window(),
                    _ => {}
                }
            }
            (i, response)
        })
    });
    // Draw outside the fixed hit boxes so the moving edges and shadows aren't clipped.
    ui.canvas(Sizing::FILL, 42)
        .pointer_events_none()
        .paint(|p| {
            for (index, (i, response)) in controls.into_iter().enumerate() {
                let shift = button_shift(&response, i == 2);
                let x =
                    left as f32 + index as f32 * (width + gap) as f32 + width as f32 / 2. + shift;
                let y = top as f32 + height as f32 / 2. + shift;
                let (half, radius) = if mac { (7., 7.) } else { (15., 8.) };
                let bounds = Rect::new(x - half, y - half, 2. * half, 2. * half);
                let fill = if mac || i == 0 {
                    Color::hex([0xff5f57, 0xffbd2e, 0x8e8e93][i])
                } else {
                    ink.alpha(0.1)
                };
                soft_shadow(
                    p,
                    bounds,
                    radius,
                    (0.58 - shift * 0.14) * if mac { 0.65 } else { 1. },
                );
                p.rounded(bounds, radius, fill);
                let mut edge = cpui::Path::new();
                use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
                let k = half - radius;
                let r = radius - 0.5;
                edge.arc((x - k, y + k), r, 3. * FRAC_PI_4, PI)
                    .arc((x - k, y - k), r, PI, 3. * FRAC_PI_2)
                    .arc((x + k, y - k), r, 3. * FRAC_PI_2, 7. * FRAC_PI_4);
                p.stroke_path(
                    &edge,
                    cpui::StrokeStyle::new(1.),
                    Color::hex(0xffffff).alpha(0.48),
                );
                if response.focus_ring() > 0. && i != 2 {
                    let mut outline = cpui::Path::new();
                    outline.rounded_rect(bounds, radius);
                    p.stroke_path(&outline, cpui::StrokeStyle::new(1.5), Color::hex(0xdfbf85));
                }
                let color = if mac {
                    if i == 2 || !(hover || response.focused()) {
                        continue;
                    }
                    Color::hex(0).alpha(0.72)
                } else if i == 2 {
                    ink.alpha(0.4)
                } else {
                    ink
                };
                let d = if mac { 3. } else { 4.5 };
                match i {
                    0 => {
                        p.line((x - d, y - d), (x + d, y + d), 1.4, color);
                        p.line((x + d, y - d), (x - d, y + d), 1.4, color);
                    }
                    1 => p.line((x - d, y), (x + d, y), 1.4, color),
                    _ => {
                        for offset in [-d, d] {
                            p.line((x + offset, y - d), (x + offset, y + d), 1., color);
                            p.line((x - d, y + offset), (x + d, y + offset), 1., color);
                        }
                    }
                }
            }
        });
}

fn main() -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some() {
        // Wry embeds in an Xlib parent. Select X11 before starting any threads.
        unsafe {
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::remove_var("WAYLAND_SOCKET");
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }
    // Never run an old isolated-preview command against the real profile.
    anyhow::ensure!(
        !std::env::args_os().any(|arg| arg == "--preview"),
        "此版本已移除預覽模式"
    );
    #[cfg(target_os = "macos")]
    bootstrap::prepare_home();
    let root = config::root()?;
    let config = config::load(&root, &config::active(&root)?)?;
    let theme = theme::theme_index(config["launcher"]["theme"].as_str().unwrap_or(""));
    let mut masks: [Option<Bitmap>; 4] = Default::default();
    masks[theme] = mask(theme);

    let setup = setup::Setup::new(&root)?;
    let game_path = config["game"]["gamePath"].as_str().unwrap_or_default();
    let mut updater = updater::Updater::default();
    updater.configure(&config["launcher"]);
    let mut dalamud_check = DalamudCheck::default();
    dalamud_check.reload(&config, false);
    let app = Launcher {
        dalamud_check,
        card_hidden: setup.is_open(),
        card_compact: false,
        #[cfg(target_os = "linux")]
        card_scale: (1., 1),
        game_path: game_path.to_owned(),
        show_dalamud: config["launcher"]["showDalamudTab"] == true,
        konami: Default::default(),
        setup,
        root,
        theme,
        masks,
        news: Default::default(),
        page: Page::News,
        english: config["launcher"]["language"] == "en-US",
        auto_prepare: !game_path.is_empty(),
        game_update_failed: false,
        wine_update_failed: false,
        previous_game: None,
        progress_completion: None,
        benchmark: Default::default(),
        updater,
        debug: config["launcher"]["developmentMode"] == true,
        settings: Default::default(),
        login: Default::default(),
        subscription: None,
        first_frame: true,
        #[cfg(target_os = "macos")]
        blur: Default::default(),
        start: Instant::now(),
        view: None,
        ready: Rc::default(),
        visible: false,
        error: None,
        job: None,
        status: String::new(),
        closing: false,
        transition: Instant::now(),
        opening: false,
        from: 0.,
    };
    let mut fonts = cpui::FontSet::default();
    fonts.ui.push(cpui::FontSpec::Bytes(theme::noto_sans_tc()));
    fonts.weights.ui = cpui::FontWeight(500);
    fonts.cjk_language = Some("zh-TW".into());
    cpui::run(
        Options::new("XIVTheCalamity")
            .fonts(fonts)
            .size(910, 682)
            .min_size(910, 682)
            .max_size(910, 682)
            .theme(palette(theme))
            .decorations(false)
            .resizable(false)
            .transparent(true),
        app,
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
#[test]
fn both_transitions_move_quickly_then_settle() {
    assert_eq!(expansion(0., true, TRANSITION), 1.);
    assert_eq!(expansion(1., false, TRANSITION), 0.);
    for t in [0.1, 0.4, 0.7] {
        let fraction = expansion(0., true, t);
        assert!((fraction + expansion(1., false, t) - 1.).abs() < 0.00001);
        assert_eq!(fraction, expansion(fraction, false, 0.));
    }
    assert!((0.37..0.39).contains(&expansion(0., true, 0.1)));
    assert!((0.90..0.91).contains(&expansion(0., true, 0.4)));
}

#[test]
fn session_time_uses_original_units() {
    assert_eq!(countdown(90061, false), "1 天 1 小時 1 分 1 秒");
    assert_eq!(countdown(3603, true), "1 hours 3 sec");
    assert_eq!(countdown(0, false), "0 秒");
}

#[test]
fn panels_and_window_share_the_same_highlight() {
    struct Frame;
    impl App for Frame {
        fn ui(&mut self, ui: &mut Ui) {
            ui.canvas(910., 682.).paint(|p| {
                for bounds in [WINDOW_RIM, LEFT_CARD, RIGHT_CARD] {
                    highlight(p, bounds);
                }
            });
        }
    }
    for theme in 0..theme::THEME_NAMES.len() {
        let mut ctx = cpui::Context::new(palette(theme));
        for scale in [1, 2] {
            let mut target = cpui::Offscreen::new_transparent(910., 682., scale as f32).unwrap();
            ctx.frame(&mut target, &mut Frame);
            let image = target.snapshot();
            let alpha = |x: usize, y: usize| image.pixels[(y * 910 * scale + x) * scale] >> 24;
            for (x, y, right, bottom) in [(0, 0, 909, 681), (10, 42, 549, 671), (560, 42, 899, 671)]
            {
                let mid = (x + right) / 2;
                assert!(alpha(mid, y) > alpha(mid, bottom));
                assert!(alpha(x, 341) > alpha(right, 341));
                assert!(alpha(mid, bottom) > 0);
                assert!(alpha(mid, y) > alpha(mid, y + 1));
                assert!(alpha(mid, y + 2) > alpha(mid, bottom - 2));
                assert!(alpha(mid, bottom - 2) > 0);
                assert_eq!(alpha(mid, y + 3), 0);
                assert_eq!(alpha(x, y), 0);
            }
        }
    }
}

#[test]
fn shadows_stay_outside_the_glass_and_fall_to_the_lower_right() {
    struct Cards;
    impl App for Cards {
        fn ui(&mut self, ui: &mut Ui) {
            ui.canvas(910., 682.).paint(|p| {
                card_surfaces(p, 1);
                glass_capsule(p, 367., 176., 0.);
                glass_capsule(p, 836., 64., 0.);
            });
        }
    }
    let mut ctx = cpui::Context::new(palette(1));
    for scale in [1, 2] {
        let mut target = cpui::Offscreen::new_transparent(910., 682., scale as f32).unwrap();
        ctx.frame(&mut target, &mut Cards);
        let pixels = &target.snapshot().pixels;
        let alpha = |x: usize, y: usize| pixels[(y * 910 * scale + x) * scale] >> 24;
        for (x, y) in [(569, 51), (891, 51), (569, 663), (891, 663)] {
            assert_eq!(alpha(x, y), alpha(730, 320));
        }
        assert_eq!(alpha(280, 300), 0);
        assert!(alpha(902, 320) > alpha(557, 320));
        assert!(alpha(730, 674) > alpha(730, 39));
        assert!(alpha(455, 37) > alpha(455, 4));
    }
}

#[test]
fn menu_moves_without_changing_its_hit_area() {
    struct Menu(bool);
    impl App for Menu {
        fn ui(&mut self, ui: &mut Ui) {
            ui.stack().fill().children(|ui| {
                self.0 |= menu_button(ui, 10., 64., "Settings", Color::hex(0), false);
            });
        }
    }
    let mut ctx = cpui::Context::new(palette(1));
    let mut target = cpui::Offscreen::new_transparent(100., 46., 1.).unwrap();
    let mut menu = Menu(false);
    let first_opaque = |surface: &cpui::Offscreen| {
        surface
            .snapshot()
            .pixels
            .iter()
            .position(|pixel| pixel >> 24 > 150)
            .unwrap()
    };
    ctx.frame(&mut target, &mut menu);
    let rest = first_opaque(&target);
    ctx.input.pointer = Some((73.5, 21.));
    ctx.frame(&mut target, &mut menu);
    assert_eq!(first_opaque(&target), rest - 101);
    ctx.input.down = true;
    ctx.input.pressed = true;
    ctx.frame(&mut target, &mut menu);
    ctx.frame(&mut target, &mut menu);
    assert_eq!(first_opaque(&target), rest + 101);
    ctx.input.down = false;
    ctx.input.released = true;
    ctx.frame(&mut target, &mut menu);
    assert!(menu.0);
    assert_eq!(first_opaque(&target), rest - 101);
}

#[cfg(test)]
struct TestTitleBar(bool);

#[cfg(test)]
impl App for TestTitleBar {
    fn ui(&mut self, ui: &mut Ui) {
        ui.stack()
            .fill()
            .children(|ui| title_bar(ui, Color::hex(0xffffff), self.0));
    }
}

#[test]
fn title_bar_drags_without_maximizing_on_double_click() {
    for mac in [false, true] {
        let mut ctx = cpui::Context::new(palette(0));
        let mut target = cpui::Offscreen::new_transparent(910., 42., 1.).unwrap();
        let mut bar = TestTitleBar(mac);
        ctx.frame(&mut target, &mut bar);
        ctx.input.pointer = Some((455., 21.));
        for _ in 0..2 {
            ctx.input.pressed = true;
            ctx.input.down = true;
            assert!(!ctx.frame(&mut target, &mut bar).title_bar_double_click);
            ctx.input.released = true;
            ctx.input.down = false;
            assert!(!ctx.frame(&mut target, &mut bar).title_bar_double_click);
        }
        ctx.input.pointer = Some((200., 21.));
        ctx.input.pressed = true;
        ctx.input.down = true;
        assert!(!ctx.frame(&mut target, &mut bar).drag_window);
        ctx.input.pointer = Some((230., 21.));
        assert!(ctx.frame(&mut target, &mut bar).drag_window);
    }
}

#[test]
fn window_controls_float_on_both_layouts_except_disabled_maximize() {
    for (mac, centers) in [(true, [23, 46, 69]), (false, [885, 817, 851])] {
        for (index, x) in centers.into_iter().enumerate() {
            let mut ctx = cpui::Context::new(palette(0));
            let mut target = cpui::Offscreen::new_transparent(910., 42., 1.).unwrap();
            let mut app = TestTitleBar(mac);
            let top = |surface: &cpui::Offscreen| {
                let image = surface.snapshot();
                (0..42)
                    .find(|y| image.pixels[y * 910 + x] >> 24 > 80)
                    .unwrap()
            };
            ctx.frame(&mut target, &mut app);
            let rest = top(&target);
            let movement = usize::from(index != 2);
            ctx.input.pointer = Some((x as f32, 21.));
            ctx.frame(&mut target, &mut app);
            assert_eq!(top(&target), rest - movement);
            ctx.input.pressed = true;
            ctx.input.down = true;
            ctx.frame(&mut target, &mut app);
            assert_eq!(top(&target), rest + movement);
            ctx.input.down = false;
            ctx.input.released = true;
            let output = ctx.frame(&mut target, &mut app);
            assert_eq!(output.request_close, index == 0);
            assert_eq!(output.minimize_window, index == 1);
            assert!(!output.drag_window);
        }
    }
}

#[test]
fn test_launch_reports_only_errors_and_abnormal_exits() {
    for code in [0, 1] {
        assert!(test_feedback(Ok(Outcome::Exited(code)), false).is_none());
    }
    assert!(
        matches!(test_feedback(Ok(Outcome::Exited(2)),false),Some((notice::Kind::Warning, text)) if text.contains("Exit Code: 2"))
    );
    assert!(
        matches!(test_feedback(Err(anyhow::anyhow!("failure")),false),Some((notice::Kind::Error, text)) if text.contains("failure"))
    );
}
