use std::path::Path;

use super::notice::{Choice, Kind, Notice};
use super::theme::{THEME_NAMES, theme_index};
use anyhow::{Context, Result, ensure};
use cpui::{ButtonVariant, Color, ColorStop, Font, GradientShape, Rect, Sizing, Ui};

const CONTENT: f32 = 492.;
const HALF: f32 = (CONTENT - 16.) / 2.;
use serde_json::{Value, json};
use xivthecalamity::config;

fn section(ui: &mut Ui<'_>, title: &str) {
    let ink = ui.theme().foreground;
    ui.canvas(CONTENT, 22.).paint(|p| {
        p.text(Font::ui(14.).bold(), (0., 2.), title, ink.alpha(0.85));
        p.line((0., 21.), (CONTENT, 21.), 1., ink.alpha(0.15));
    });
}

enum ProfileAction {
    Apply(String, Option<String>),
    Delete(String),
}

pub(super) struct Settings {
    data: Option<(Value, Value)>,
    message: Option<String>,
    feedback: Option<(Kind, String)>,
    tab: usize,
    profile_action: Option<ProfileAction>,
    edit_profile: Option<(String, String)>,
    selected_email: String,
    profile_accounts: Option<Value>,
    pending: Value,
    new_profile: String,
    new_description: String,
    copy_default: bool,
    #[cfg(any(target_os = "linux", all(test, target_os = "macos")))]
    environment: Option<String>,
    job: Option<std::sync::mpsc::Receiver<Result<String>>>,
    confirm_otp: Option<String>,
    pub(super) wine_pending: bool,
    pub(super) test_launch: bool,
    pub(super) benchmark: bool,
    pub(super) close_requested: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            data: None,
            message: None,
            feedback: None,
            tab: 0,
            profile_action: None,
            edit_profile: None,
            selected_email: String::new(),
            profile_accounts: None,
            pending: json!({}),
            new_profile: String::new(),
            new_description: String::new(),
            copy_default: true,
            #[cfg(any(target_os = "linux", all(test, target_os = "macos")))]
            environment: None,
            job: None,
            confirm_otp: None,
            wine_pending: false,
            test_launch: false,
            benchmark: false,
            close_requested: false,
        }
    }
}

pub(super) fn pick_game_path(current: &str, english: bool) -> Result<Option<std::path::PathBuf>> {
    let tr = |zh, en| if english { en } else { zh };
    let mut dialog = rfd::FileDialog::new()
        .set_title(tr("選擇遊戲安裝目錄", "Choose Game Installation Directory"))
        .set_can_create_directories(true);
    if Path::new(current).is_dir() {
        dialog = dialog.set_directory(current);
    }
    let path = dialog.pick_folder();
    if let Some(path) = &path {
        path.to_str().context(tr(
            "路徑或目錄結構無效",
            "The path or directory structure is invalid",
        ))?;
    }
    Ok(path)
}

pub(super) fn prepare_game_path(path: &Path, english: bool) -> Result<bool> {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult};

    let tr = |zh, en| if english { en } else { zh };
    path.to_str().context(tr(
        "路徑或目錄結構無效",
        "The path or directory structure is invalid",
    ))?;
    let (title, description) = match xivthecalamity::game::validate_game_directory(path) {
        Ok(()) => return Ok(true),
        Err("missing_subdirs") => (
            tr("尚未安裝遊戲", "Game Not Installed"),
            tr(
                "在以下位置找不到遊戲。要在這裡安裝嗎？",
                "No game installation was found at this location. Install it here?",
            ),
        ),
        Err("partial") => (
            tr("遊戲安裝可能未完成", "Game Installation May Be Incomplete"),
            tr(
                "以下位置缺少部分遊戲目錄。要保留現有檔案並繼續安裝嗎？",
                "Some game directories are missing. Keep the existing files and continue installation?",
            ),
        ),
        Err(reason) => {
            let detail = match reason {
                "not_found" => tr("目錄不存在", "Directory does not exist"),
                "inaccessible" => tr("無法存取目錄", "Cannot access the directory"),
                _ => tr(
                    "路徑或目錄結構無效",
                    "The path or directory structure is invalid",
                ),
            };
            anyhow::bail!(
                "{}: {detail}",
                tr("無效的遊戲目錄", "Invalid game directory")
            );
        }
    };
    let install = tr("安裝遊戲", "Install Game");
    // Win32 rfd without common-controls-v6 supplies the system Yes/No buttons.
    let buttons = if cfg!(target_os = "windows") {
        MessageButtons::YesNo
    } else {
        MessageButtons::OkCancelCustom(install.into(), tr("重新選擇", "Choose Again").into())
    };
    let response = MessageDialog::new()
        .set_title(title)
        .set_description(format!("{description}\n{}", path.display()))
        .set_buttons(buttons)
        .show();
    let confirmed = response == MessageDialogResult::Yes
        || response == MessageDialogResult::Custom(install.into());
    if confirmed {
        for name in ["boot", "game"] {
            std::fs::create_dir_all(path.join(name))
                .context(tr("無法建立遊戲目錄", "Failed to create game directory"))?;
        }
    }
    Ok(confirmed)
}

pub(super) fn choose_game_path(root: &Path, current: &str, english: bool) -> Result<bool> {
    while let Some(path) = pick_game_path(current, english)? {
        if prepare_game_path(&path, english)? {
            save_game_path(root, &path)?;
            return Ok(true);
        }
    }
    Ok(false)
}

fn save_game_path(root: &Path, path: &Path) -> Result<()> {
    xivthecalamity::game::validate_game_directory(path)
        .map_err(|_| anyhow::anyhow!("請選擇同時包含 boot 與 game 資料夾的 FFXIV 遊戲目錄"))?;
    let mut global = config::global(root)?;
    global["gamePath"] = json!(path.to_str().context("遊戲目錄不是有效的文字路徑")?);
    config::validate_global_update(&global)?;
    config::save_global_update(root, global)?;
    Ok(())
}

impl Settings {
    fn load(&mut self, root: &Path) -> Result<()> {
        let profiles = config::profiles(root)?;
        let active = profiles["active"]
            .as_str()
            .context("找不到使用中的設定檔")?;
        self.data = Some((config::load(root, active)?, profiles));
        Ok(())
    }

    pub(super) fn select_account(&mut self, email: String) {
        self.selected_email = email;
        self.profile_accounts = None;
    }

    fn current_account<'a>(&self, accounts: &'a Value) -> Option<&'a Value> {
        accounts["accounts"]
            .as_array()?
            .iter()
            .find(|entry| entry["email"] == self.selected_email)
    }

    pub(super) fn refresh(&mut self) {
        self.data = None;
        self.profile_action = None;
        self.edit_profile = None;
        self.profile_accounts = None;
        self.pending = json!({});
        #[cfg(target_os = "linux")]
        {
            self.environment = None;
        }
        self.confirm_otp = None;
        self.message = None;
    }

    pub(super) fn konami_saved(&mut self) {
        self.data = None;
        if let Some(fields) = self
            .pending
            .get_mut("dalamud")
            .and_then(Value::as_object_mut)
        {
            fields.remove("enabled");
        }
    }

    pub(super) fn notice(&mut self, ui: &mut Ui, kind: Kind, text: String) {
        self.feedback = Some((kind, text));
        ui.open_dialog("feedback");
        ui.request_repaint();
    }

    pub(super) fn show_feedback(&mut self, ui: &mut Ui, current_theme: usize, english: bool) {
        let label = translate(english);
        if let Some((kind, message)) = &self.feedback {
            let title = match kind {
                Kind::Info => label("通知", "Notice"),
                Kind::Warning => label("警告", "Warning"),
                Kind::Error => label("錯誤", "Error"),
            };
            let answer = Notice {
                kind: *kind,
                title,
                message,
                actions: &[(Choice::Confirm, label("確定", "OK"), ButtonVariant::Primary)],
            }
            .show(ui, "feedback", current_theme);
            if answer.is_some() {
                self.feedback = None;
            }
        }
    }

    fn tabs(
        &mut self,
        ui: &mut Ui,
        show_dalamud: bool,
        theme: usize,
        label: Label,
        ink: Color,
    ) -> (u32, u32) {
        let tabs = [
            (0, label("全域", "Global")),
            #[cfg(target_os = "macos")]
            (4, "Wine"),
            #[cfg(target_os = "linux")]
            (4, "GE-Proton"),
            (1, label("設定檔", "Profiles")),
            (2, label("一般", "General")),
            (3, "Dalamud"),
            (5, label("關於", "About")),
        ];
        let (inactive, active_tab, body, accent) = match theme {
            1 => (0xd7dce5, 0xf3f6fc, 0xf5f7fc, 0x245e9b),
            2 => (0x10263f, 0x234863, 0x0c1d34, 0xa5e3ff),
            3 => (0x996f77, 0x835461, 0x8d7277, 0xffd6df),
            _ => (0x222222, 0x424247, 0x383838, 0xffda9e),
        };
        let tab_count = tabs.len() - usize::from(!show_dalamud);
        let w = 540. / tab_count as f32;
        ui.row().gap(0).children(|ui| {
            for (tab, name) in tabs {
                if tab == 3 && !show_dalamud {
                    continue;
                }
                let selected = self.tab == tab;
                let (clicked, _) = super::button(ui, w, 38., name, |p| {
                    let hover = p.response().hovered();
                    let pressed = p.response().pressed();
                    let area = Rect::new(0., 0., w, 38.);
                    let white = Color::hex(0xffffff);
                    let black = Color::hex(0);
                    let accent = Color::hex(accent);
                    let shine = if theme == 1 {
                        0.75
                    } else if hover {
                        0.24
                    } else {
                        0.14
                    };
                    p.rect(
                        area,
                        Color::hex(if selected { active_tab } else { inactive }),
                    );
                    p.fill_gradient(
                        area,
                        0.,
                        GradientShape::Linear(180.),
                        &[
                            ColorStop::new(white.alpha(shine), 0.),
                            ColorStop::new(white.alpha(shine * 0.24), 0.48),
                            ColorStop::new(black.alpha(if selected { 0.02 } else { 0.10 }), 1.),
                        ],
                    );
                    let light = white.alpha(if theme == 1 { 0.9 } else { 0.32 });
                    let shade = black.alpha(if theme == 1 { 0.17 } else { 0.4 });
                    let (upper, lower) = if pressed {
                        (shade, light)
                    } else {
                        (light, shade)
                    };
                    p.rect(Rect::new(0., 0., w, 1.), upper);
                    p.rect(Rect::new(0., 1., 1., 36.), upper.alpha(upper.a * 0.6));
                    p.rect(Rect::new(w - 1., 1., 1., 36.), lower);
                    p.rect(Rect::new(0., 37., w, 1.), lower);
                    if selected {
                        p.rounded(Rect::new((w - 32.) / 2., 33., 32., 3.), 1.5, accent);
                    }
                    let font = if selected {
                        Font::ui(14.).bold()
                    } else {
                        Font::ui(14.)
                    };
                    let color = if selected {
                        accent
                    } else {
                        ink.alpha(if hover { 1. } else { 0.85 })
                    };
                    let y = if selected { 9. } else { 11. };
                    p.text(
                        font,
                        (
                            (w - p.measure(font, name)) / 2.,
                            y + if pressed { 1. } else { 0. },
                        ),
                        name,
                        color,
                    );
                });
                if clicked {
                    self.tab = tab;
                    ui.request_repaint();
                }
            }
        });
        (body, inactive)
    }

    pub(super) fn modal(&self, ui: &Ui<'_>) -> bool {
        [
            "clear-otp",
            "profile-action",
            "new-profile",
            "edit-profile",
            "license",
            "feedback",
        ]
        .into_iter()
        .any(|key| ui.is_dialog_open(key))
    }

    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn poll(&mut self) {
        if let Some(job) = &self.job {
            match job.try_recv() {
                Ok(result) => {
                    self.job = None;
                    self.message = Some(result.unwrap_or_else(|error| error.to_string()));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.job = None;
                    self.message = Some("作業中斷".into());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        root: &Path,
        current_theme: usize,
        editable: bool,
        show_dalamud: bool,
    ) -> Option<usize> {
        if self.data.is_none()
            && let Err(error) = self.load(root)
        {
            self.message = Some(error.to_string());
        }
        self.poll();
        if !show_dalamud && self.tab == 3 {
            self.tab = 2;
        }
        let mut result = None;
        let ink = Color::hex(if current_theme == 1 {
            0x252537
        } else {
            0xffffff
        });
        ui.column().fill().gap(0).text_color(ink).children(|ui| {
            let Some((mut effective, profiles)) = self.data.clone() else {
                ui.text(self.message.as_deref().unwrap_or("無法載入設定"));
                if ui.button("重試").clicked() {
                    self.message = None;
                    ui.request_repaint();
                }
                return;
            };
            let enabled = editable && self.job.is_none();
            config::merge(&mut effective, self.pending.clone());
            if effective["launcher"]["developmentMode"] != true {
                effective["launcher"]["enablePreRelease"] = json!(false);
                effective["dalamud"]["useLatestPreRelease"] = json!(false);
            }
            let english = effective["launcher"]["language"] == "en-US";
            let label = translate(english);
            let active = profiles["active"].as_str().unwrap_or("default");
            let mut change = Ok(false);
            let mut saved = None;
            let (body, inactive) = self.tabs(ui, show_dalamud, current_theme, label, ink);
            ui.column().w(540).h(540).bg(Color::hex(body)).pl(20).pt(16).children(|ui| {
                    ui.key(self.tab, |ui| {
                        ui.scroll().w(504).h(508).children(|ui| {
                            ui.column().w(CONTENT).gap(20).children(|ui| match self.tab {
                                0 => self.global(
                                    ui,
                                    root,
                                    &effective,
                                    enabled,
                                    label,
                                    &mut change,
                                ),
                                1 => {
                                    change = self.profiles(ui, root, &profiles, enabled, label, current_theme)
                                }
                                2 => {
                                    change = self.general(ui, root, &effective, enabled, label, current_theme)
                                }
                                3 => self.dalamud(ui, root, active, &effective, enabled),
                                4 => self.compatibility(ui, root, &effective, enabled),
                                _ => change = self.about(ui, label),
                            });
                        });
                    });
            });
            ui.row()
                .w(540).h(52).px(20).bg(Color::hex(inactive))
                .gap(12)
                .items_center()
                .children(|ui| {
                    ui.column().w(Sizing::FILL).children(|ui| {
                        if let Some(message) = &self.message {
                            ui.text(message).text_size(12).line_clamp(2);
                        }
                    });
                    if ui
                        .button(label("取消", "Cancel"))
                        .outline()
                        .disabled(self.busy())
                        .clicked()
                    {
                        self.refresh();
                        self.close_requested = true;
                        ui.request_repaint();
                        return;
                    }
                    let apply = ui
                        .button(label("套用", "Apply"))
                        .outline()
                        .disabled(!enabled)
                        .clicked();
                    let save = ui
                        .button(label("儲存", "Save"))
                        .primary()
                        .disabled(!enabled)
                        .clicked();
                    if apply || save {
                        #[cfg(target_os = "macos")]
                        let updates_wine = self.pending.get("wine").is_some();
                        match self.apply(root, active, english) {
                            Ok(true) => {
                                change = Ok(true);
                                saved = Some(save);
                                self.close_requested = save;
                                #[cfg(target_os = "macos")]
                                if updates_wine && !self.wine_pending {
                                    let root = root.to_owned();
                                    let active = active.to_owned();
                                    self.spawn(ui, move || {
                                        let cfg = config::load(&root, &active)?;
                                        if xivthecalamity::platform::environment::ensure_wine_ready(&root, &cfg).is_err() {
                                            return Ok(label("已儲存，將在準備 Wine 環境時套用", "Saved. Changes will apply when Wine is prepared.").into());
                                        }
                                        xivthecalamity::platform::environment::apply_settings(&root,&cfg)
                                            .context(label("Wine 設定套用失敗","Failed to apply Wine settings"))?;
                                        Ok(label("設定已套用", "Settings applied").into())
                                    });
                                }
                            }
                            Ok(false) => {}
                            Err(error) => change = Err(error),
                        }
                    }
                });
            match change {
                Ok(true) => {
                    self.data = None;
                    self.profile_accounts = None;
                    result = Some(current_theme);
                    if !self.busy() {
                        self.message = Some(if saved == Some(false) {
                            label("設定已套用", "Settings applied")
                        } else {
                            label("設定已儲存", "Settings saved")
                        }.into());
                    }
                    ui.request_repaint();
                }
                Ok(false) => {}
                Err(error) => {
                    self.notice(ui, Kind::Error, error.to_string());
                }
            }
        });
        result
    }
}

#[test]
fn selecting_game_path_preserves_global_flags() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    config::save_global_update(
        root,
        json!({"gamePath": "", "gameSetupDeferred": true, "developmentMode": true, "enablePreRelease": true}),
    )
    .unwrap();
    let game = root.join("ffxiv");
    assert!(save_game_path(root, &game).is_err());
    std::fs::create_dir_all(game.join("boot")).unwrap();
    std::fs::create_dir_all(game.join("game")).unwrap();
    save_game_path(root, &game).unwrap();
    let saved = config::global(root).unwrap();
    assert_eq!(saved["gamePath"], json!(game));
    assert_eq!(saved["gameSetupDeferred"], false);
    assert_eq!(saved["developmentMode"], true);
    assert_eq!(saved["enablePreRelease"], true);
}

fn save_field(root: &Path, profile: &str, section: &str, name: &str, value: Value) -> Result<()> {
    if matches!(section, "" | "wine" | "protonGe") {
        let mut global = config::global(root)?;
        if section.is_empty() {
            global[name] = value;
        } else {
            global[section][name] = value;
        }
        config::validate_global_update(&global)?;
        config::save_global_update(root, global)?;
    } else {
        let patch = config::validate_profile_update(&json!({section: {name: value}}), true)?;
        config::save_profile_update(root, profile, patch, true)?;
    }
    Ok(())
}

struct Fields<'a> {
    section: &'static str,
    values: &'a Value,
    enabled: bool,
    pending: &'a mut Value,
}

impl Fields<'_> {
    fn set(&mut self, name: &str, value: Value) {
        self.pending[self.section][name] = value;
    }

    fn toggle(&mut self, ui: &mut Ui<'_>, name: &str, label: &str) {
        let mut value = self.values[name].as_bool().unwrap_or(false);
        if ui
            .checkbox(&mut value, label)
            .disabled(!self.enabled)
            .changed()
        {
            self.set(name, json!(value));
        }
    }

    fn number(
        &mut self,
        ui: &mut Ui<'_>,
        name: &str,
        label: &str,
        default: i64,
        range: std::ops::RangeInclusive<i64>,
        step: i64,
    ) {
        ui.text(label);
        let mut number = self.values[name].as_i64().unwrap_or(default);
        if ui
            .number_input(&mut number, range)
            .step(step)
            .aria_label(label)
            .w(Sizing::FILL)
            .disabled(!self.enabled)
            .changed()
        {
            self.set(name, json!(number));
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn text(&mut self, ui: &mut Ui<'_>, name: &str, label: &str, placeholder: &str) {
        let mut draft = self.values[name].as_str().unwrap_or("").to_owned();
        ui.text(label);
        if ui
            .text_input(&mut draft)
            .aria_label(label)
            .placeholder(placeholder)
            .disabled(!self.enabled)
            .changed()
        {
            self.set(name, json!(draft));
        }
    }

    #[cfg(target_os = "macos")]
    fn slider(
        &mut self,
        ui: &mut Ui<'_>,
        name: &str,
        label: &str,
        range: std::ops::RangeInclusive<f64>,
        step: f64,
        enabled: bool,
    ) {
        let mut value = self.values[name].as_f64().unwrap_or(1.);
        ui.text(label);
        ui.row().gap(8).items_center().children(|ui| {
            if ui
                .slider(&mut value, range)
                .step(step)
                .w(170.)
                .disabled(!self.enabled || !enabled)
                .changed()
            {
                self.set(name, json!(value));
            }
            ui.text(format!("{value:.1}x"));
        });
    }
}

type Label = fn(&'static str, &'static str) -> &'static str;

fn translate(english: bool) -> Label {
    if english { |_, en| en } else { |zh, _| zh }
}

fn help(ui: &mut Ui<'_>, text: &str) {
    let ink = ui.theme().foreground;
    ui.text(text).text_size(12).text_color(ink.alpha(0.6));
}

fn two_columns(ui: &mut Ui<'_>, left: impl FnOnce(&mut Ui<'_>), right: impl FnOnce(&mut Ui<'_>)) {
    ui.row().gap(16).items_start().children(|ui| {
        ui.column().w(HALF).gap(4).children(left);
        ui.column().w(HALF).gap(4).children(right);
    });
}

fn open_path(path: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    let binary = "open";
    #[cfg(target_os = "windows")]
    let binary = "explorer.exe";
    #[cfg(target_os = "linux")]
    let binary = "xdg-open";
    std::process::Command::new(binary).arg(path).spawn()?;
    Ok(())
}

impl Settings {
    fn apply(&mut self, root: &Path, active: &str, english: bool) -> Result<bool> {
        let mut global = config::global(root)?;
        let mut profile_patch = self.pending.clone();
        let previous = global.clone();
        for field in ["developmentMode", "enablePreRelease"] {
            if let Some(value) = profile_patch
                .get_mut("launcher")
                .and_then(Value::as_object_mut)
                .and_then(|m| m.remove(field))
            {
                global[field] = value;
            }
        }
        for section in ["wine", "protonGe"] {
            if let Some(value) = profile_patch
                .as_object_mut()
                .and_then(|m| m.remove(section))
            {
                config::merge(&mut global[section], value);
            }
        }
        if let Some(value) = profile_patch.as_object_mut().and_then(|m| m.remove("game")) {
            global["gamePath"] = json!(
                value["gamePath"]
                    .as_str()
                    .context("遊戲目錄格式無效")?
                    .trim()
            );
        }
        #[cfg(target_os = "linux")]
        if let Some(env) = &self.environment {
            global["protonGe"]["extraEnvironmentVariables"] = parse_environment(env)?;
        }
        if global["developmentMode"] != true && profile_patch["dalamud"].is_object() {
            profile_patch["dalamud"]["useLatestPreRelease"] = json!(false);
        }
        let profile_patch = config::validate_profile_update(&profile_patch, true)?;
        config::validate_global_update(&global)?;
        if global["gamePath"] != previous["gamePath"] {
            let path = global["gamePath"].as_str().unwrap_or_default();
            if !path.is_empty() && !prepare_game_path(Path::new(path), english)? {
                return Ok(false);
            }
        }
        if global != previous {
            #[cfg(target_os = "macos")]
            let switch_runtime = self.pending["wine"]["runtime"].is_string()
                && config::load(root, active)?["wine"]["runtime"] != global["wine"]["runtime"];
            config::save_global_update(root, global)?;
            #[cfg(target_os = "macos")]
            {
                self.wine_pending |= switch_runtime;
            }
        }
        if profile_patch.as_object().is_some_and(|m| {
            m.values()
                .any(|v| v.as_object().is_some_and(|m| !m.is_empty()))
        }) {
            config::save_profile_update(root, active, profile_patch, true)?;
        }
        self.pending = json!({});
        #[cfg(target_os = "linux")]
        {
            self.environment = None;
        }
        Ok(true)
    }

    fn global(
        &mut self,
        ui: &mut Ui<'_>,
        root: &Path,
        effective: &Value,
        enabled: bool,
        label: Label,
        change: &mut Result<bool>,
    ) {
        let english = label("zh-TW", "en-US") == "en-US";
        ui.column().gap(12).children(|ui| {
            section(ui, label("全域設定", "Global Settings"));
            let mut fields = Fields {
                section: "launcher",
                values: &effective["launcher"],
                enabled,
                pending: &mut self.pending,
            };
            ui.row().gap(16).items_start().children(|ui| {
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(ui, "developmentMode", label("測試模式", "Test Mode"));
                    if ui
                        .button(label("開啟記錄資料夾", "Open Log Folder"))
                        .outline()
                        .small()
                        .clicked()
                    {
                        *change = std::fs::create_dir_all(root.join("logs"))
                            .map_err(Into::into)
                            .and_then(|_| open_path(&root.join("logs")))
                            .map(|_| false);
                    }
                });
                fields.enabled &= effective["launcher"]["developmentMode"] == true;
                fields.toggle(
                    ui,
                    "enablePreRelease",
                    label("接收測試通道更新", "Receive Pre-Release Updates"),
                );
            });
            help(ui, label(
                "測試模式會記錄詳細除錯日誌，並可分別啟用啟動器與 Dalamud 的測試版更新。",
                "Test Mode enables debug logs and lets you opt into launcher and Dalamud pre-releases separately.",
            ));
        });
        ui.column().gap(12).children(|ui| {
            section(ui, label("遊戲設定", "Game Settings"));
            ui.column().gap(4).children(|ui| {
                let mut path = effective["game"]["gamePath"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
                ui.text(label("遊戲路徑", "Game Path"));
                ui.row().w(CONTENT).gap(8).items_center().children(|ui| {
                    if ui
                        .text_input(&mut path)
                        .w(Sizing::FILL)
                        .aria_label(label("遊戲路徑", "Game Path"))
                        .placeholder(label(
                            "尚未設定遊戲安裝目錄",
                            "No game installation directory configured",
                        ))
                        .disabled(!enabled)
                        .changed()
                    {
                        self.pending["game"]["gamePath"] = json!(path);
                    }
                    if ui
                        .button(label("瀏覽", "Browse"))
                        .outline()
                        .disabled(!enabled)
                        .clicked()
                    {
                        match pick_game_path(&path, english) {
                            Ok(Some(path)) => match path.to_str() {
                                Some(path) => self.pending["game"]["gamePath"] = json!(path),
                                None => {
                                    *change = Err(anyhow::anyhow!("遊戲目錄不是有效的文字路徑"))
                                }
                            },
                            Ok(None) => {}
                            Err(error) => *change = Err(error),
                        }
                    }
                });
                help(
                    ui,
                    label("指定遊戲安裝目錄", "Specify game installation directory"),
                );
            });
        });
        ui.column().gap(12).children(|ui| {
            section(ui, label("測試功能", "Test Features"));
            ui.column().gap(4).children(|ui| {
                if ui
                    .button(label("測試啟動遊戲", "Test Launch Game"))
                    .outline()
                    .disabled(!enabled)
                    .clicked()
                {
                    self.test_launch = true;
                }
                help(
                    ui,
                    label(
                        "不需登入即可測試遊戲啟動，無法連線至伺服器",
                        "Test game launch without login, cannot connect to server",
                    ),
                );
            });
        });
        ui.column().gap(12).children(|ui| {
            section(ui, "Benchmark");
            if ui
                .button(label("執行 Benchmark", "Run Benchmark"))
                .disabled(!enabled)
                .outline()
                .clicked()
            {
                self.benchmark = true;
            }
        });
    }

    fn general(
        &mut self,
        ui: &mut Ui<'_>,
        root: &Path,
        effective: &Value,
        enabled: bool,
        label: Label,
        theme: usize,
    ) -> Result<bool> {
        let mut change = Ok(false);
        ui.column().gap(12).children(|ui| {
            section(ui, label("基本設定", "Basic Settings"));
            ui.column().w(HALF).gap(4).children(|ui| {
                ui.text(label("語言", "Language"));
                let mut language = effective["launcher"]["language"]
                    .as_str()
                    .unwrap_or("zh-TW");
                if ui
                    .select(
                        &mut language,
                        &[("zh-TW", "繁體中文"), ("en-US", "English")],
                    )
                    .w(Sizing::FILL)
                    .disabled(!enabled)
                    .changed()
                {
                    self.pending["launcher"]["language"] = json!(language);
                }
                help(ui, label("選擇介面語言", "Select interface language"));
            });
        });
        ui.column().gap(12).children(|ui| {
            section(ui, label("主題設定", "Theme"));
            ui.column().gap(4).children(|ui| {
                let mut current =
                    theme_index(effective["launcher"]["theme"].as_str().unwrap_or(""));
                ui.row().gap(16).items_start().children(|ui| {
                    for (index, name) in [
                        (0, label("深色", "Dark")),
                        (1, label("淺色", "Light")),
                        (3, label("戀人節 💕", "Valentine's Day 💕")),
                        (2, label("星芒祭 ❄️", "Starlight Celebration ❄️")),
                    ] {
                        if ui
                            .radio(&mut current, index, name)
                            .disabled(!enabled)
                            .changed()
                        {
                            self.pending["launcher"]["theme"] = json!(THEME_NAMES[current]);
                        }
                    }
                });
                help(
                    ui,
                    label("選擇介面主題配色", "Select interface color theme"),
                );
            });
        });
        ui.column().gap(12).children(|ui| {
            section(ui,label("安全設定", "Security Settings"));
            ui.column().gap(4).children(|ui| {
                if ui.button(label("清除 OTP 金鑰", "Clear OTP Key")).danger().disabled(!enabled).clicked() {
                    change = super::accounts::dispatch(root,"list",&Value::Null).and_then(|data| {
                        self.confirm_otp = Some(self.current_account(&data).and_then(|a| a["email"].as_str())
                            .context(label("找不到帳號資訊", "No account information found"))?.to_owned());
                        ui.open_dialog("clear-otp");
                        Ok(false)
                    });
                }
                help(ui,label("清除已儲存的雙重驗證金鑰，下次登入需重新輸入", "Remove saved two-factor authentication key, requires re-entry on next login"));
            });
        });
        if let Some(email) = self.confirm_otp.as_ref() {
            let question = label(
                "確定要清除帳號 {email} 的 OTP 金鑰嗎？",
                "Are you sure you want to clear the OTP key for account {email}?",
            )
            .replace("{email}", email);
            let result = Notice {
                kind: Kind::Warning,
                title: label("清除 OTP 金鑰", "Clear OTP Key"),
                message: &question,
                actions: &[
                    (
                        Choice::Cancel,
                        label("取消", "Cancel"),
                        ButtonVariant::Outline,
                    ),
                    (
                        Choice::Confirm,
                        label("確認", "Confirm"),
                        ButtonVariant::Danger,
                    ),
                ],
            }
            .show(ui, "clear-otp", theme);
            if result == Some(Choice::Confirm) && enabled {
                change = super::accounts::dispatch(root, "removeOtp", &json!({"email":email}))
                    .map(|_| true);
            }
            if result.is_some() {
                self.confirm_otp = None;
            }
        }
        change
    }

    fn profiles(
        &mut self,
        ui: &mut Ui<'_>,
        root: &Path,
        profiles: &Value,
        enabled: bool,
        label: Label,
        theme: usize,
    ) -> Result<bool> {
        let active = profiles["active"]
            .as_str()
            .context("找不到使用中的設定檔")?;
        if self.profile_accounts.is_none() {
            self.profile_accounts = Some(super::accounts::dispatch(root, "list", &Value::Null)?);
        }
        let accounts = self.profile_accounts.clone().unwrap_or_default();
        let account_list = accounts["accounts"]
            .as_array()
            .context("帳號資料格式不正確")?;
        let current = self.current_account(&accounts);
        let current_email = current.and_then(|entry| entry["email"].as_str());
        let mut change = Ok(false);
        ui.column().gap(16).children(|ui| {
            ui.row().w(CONTENT).items_center().children(|ui| {
                ui.column().w(Sizing::FILL).children(|ui| { ui.text(label("設定檔管理", "Profile Management")); });
                if ui.button(label("新增", "Add")).primary().disabled(!enabled).clicked() {
                    self.new_profile.clear();
                    self.new_description.clear();
                    self.copy_default = true;
                    ui.open_dialog("new-profile");
                }
            });
            help(ui,label("切換設定檔會變更個別偏好與遊戲個人設定；全域設定不受影響。", "Switching profiles changes individual preferences and game configuration. Global settings are unchanged."));
            let ink = ui.theme().foreground;
            for entry in profiles["profiles"].as_array().into_iter().flatten() {
                let Some(name) = entry["name"].as_str() else { continue };
                let description = entry["description"].as_str().unwrap_or("");
                ui.key(name, |ui| {
                    ui.row().w(CONTENT).p(10).gap(6).items_center().rounded(8).bg(ink.alpha(0.06))
                        .border(1,ink.alpha(if name == active {0.28} else {0.12})).children(|ui| {
                            ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                                ui.text(if name == "default" {label("預設 (default)","Default (default)")} else {name});
                                if account_list.is_empty() && name == active {
                                    help(ui,label("使用中", "Active"));
                                }
                                for account in account_list.iter().filter(|entry| entry["profile"] == name) {
                                    if let Some(email) = account["email"].as_str() {
                                        ui.text(email).text_size(12)
                                            .text_color(if Some(email) == current_email {Color::hex(0x3cab72)} else {ink.alpha(0.72)});
                                    }
                                }
                                if !description.is_empty() {
                                    help(ui, description);
                                }
                            });
                            if ui.button(label("編輯說明", "Edit Description")).outline().small().disabled(!enabled).clicked() {
                                self.edit_profile = Some((name.to_owned(),description.to_owned()));
                                ui.open_dialog("edit-profile");
                            }
                            let applied = name == active && current.is_none_or(|entry| entry["profile"] == name);
                            if ui.button(label("應用", "Apply")).primary().small().disabled(!enabled || applied).clicked()
                            {
                                self.profile_action = Some(ProfileAction::Apply(name.to_owned(), current_email.map(str::to_owned)));
                                ui.open_dialog("profile-action");
                            }
                            if name != "default" && ui.button(label("刪除", "Delete")).danger().small().disabled(!enabled).clicked() {
                                self.profile_action = Some(ProfileAction::Delete(name.to_owned()));
                                ui.open_dialog("profile-action");
                            }
                        });
                });
            }
        });
        if let Some(action) = self.profile_action.take() {
            let (title, message, style) = match &action {
                ProfileAction::Apply(name, email) => (
                    label("應用", "Apply"),
                    apply_question(label, name, email.as_deref()),
                    ButtonVariant::Primary,
                ),
                ProfileAction::Delete(name) => (
                    label("刪除", "Delete"),
                    label(
                        "確定要刪除設定檔「{name}」嗎？\n這將會清除其專屬設定。",
                        "Are you sure you want to delete profile \"{name}\"?\nThis will erase its dedicated settings.",
                    ).replace("{name}", name),
                    ButtonVariant::Danger,
                ),
            };
            let choice = Notice {
                kind: Kind::Warning,
                title,
                message: &message,
                actions: &[
                    (
                        Choice::Cancel,
                        label("取消", "Cancel"),
                        ButtonVariant::Outline,
                    ),
                    (Choice::Confirm, title, style),
                ],
            }
            .show(ui, "profile-action", theme);
            if choice.is_none() {
                self.profile_action = Some(action);
            } else if choice == Some(Choice::Confirm) && enabled {
                match action {
                    ProfileAction::Apply(name, email) => {
                        ensure!(
                            email.as_deref() == current_email,
                            label(
                                "使用中的帳號已變更，請重新應用。",
                                "The current account changed. Apply again."
                            )
                        );
                        switch_profile(root, &name, current_email)?;
                        self.refresh();
                    }
                    ProfileAction::Delete(name) => {
                        if name == active {
                            config::switch(root, "default")?;
                            self.refresh();
                        }
                        for account in account_list.iter().filter(|entry| entry["profile"] == name)
                        {
                            super::accounts::dispatch(
                                root,
                                "bind",
                                &json!({"email":account["email"],"profile":""}),
                            )?;
                        }
                        std::fs::remove_dir_all(config::profile_dir(root, &name)?)?;
                    }
                }
                return Ok(true);
            }
        }
        ui.dialog("new-profile")
            .title(label("新增設定檔", "Add Profile"))
            .children(|ui| {
                ui.text(label(
                    "設定檔名稱 (僅限英數字)",
                    "Profile Name (letters/numbers only)",
                ));
                ui.text_input(&mut self.new_profile).autofocus();
                ui.text(label("設定檔說明", "Profile Description"));
                ui.text_input(&mut self.new_description).placeholder(label(
                    "例如：日常遊玩、高難度副本",
                    "e.g. Daily play, Savage raids",
                ));
                ui.checkbox(
                    &mut self.copy_default,
                    label("複製預設設定檔的設定", "Copy settings from default profile"),
                );
                ui.row().gap(12).children(|ui| {
                    if ui.button(label("取消", "Cancel")).outline().clicked() {
                        ui.close_dialog("new-profile");
                    }
                    if ui
                        .button(label("確認", "Confirm"))
                        .primary()
                        .disabled(!enabled || self.new_profile.trim().is_empty())
                        .clicked()
                    {
                        change = (|| {
                            let name = self.new_profile.trim().to_owned();
                            ensure!(
                                !config::profile_dir(root, &name)?.exists(),
                                "同名設定檔已存在"
                            );
                            if !self.apply(root, active, label("zh-TW", "en-US") == "en-US")? {
                                return Ok(false);
                            }
                            config::create_profile(root, &name, self.copy_default)?;
                            if !self.new_description.trim().is_empty() {
                                save_field(
                                    root,
                                    &name,
                                    "launcher",
                                    "description",
                                    json!(self.new_description.trim()),
                                )?;
                            }
                            switch_profile(root, &name, current_email)?;
                            self.refresh();
                            ui.close_dialog("new-profile");
                            Ok(true)
                        })();
                    }
                });
            });
        if let Some((name, draft)) = &mut self.edit_profile {
            ui.dialog("edit-profile")
                .title(label("編輯設定檔說明", "Edit Profile Description"))
                .children(|ui| {
                    ui.text_input(draft).autofocus();
                    ui.row().gap(12).children(|ui| {
                        if ui.button(label("取消", "Cancel")).outline().clicked() {
                            ui.close_dialog("edit-profile");
                        }
                        if ui
                            .button(label("儲存", "Save"))
                            .primary()
                            .disabled(!enabled)
                            .clicked()
                        {
                            change = save_field(
                                root,
                                name,
                                "launcher",
                                "description",
                                json!(draft.trim()),
                            )
                            .map(|_| {
                                ui.close_dialog("edit-profile");
                                true
                            });
                        }
                    });
                });
        }
        change
    }

    fn about(&mut self, ui: &mut Ui<'_>, label: Label) -> Result<bool> {
        let mut change = Ok(false);
        ui.row()
            .w(CONTENT)
            .py(16)
            .gap(16)
            .items_center()
            .justify_center()
            .children(|ui| {
                static ICON: std::sync::OnceLock<cpui::Bitmap> = std::sync::OnceLock::new();
                let icon = ICON.get_or_init(|| {
                    cpui::Bitmap::from_png(include_bytes!(
                        "../../../frontend/build/icons/128x128.png"
                    ))
                    .expect("bundled app icon")
                });
                ui.image(icon).size(64, 64);
                ui.text("XIVTheCalamity")
                    .text_size(16)
                    .text_color(Color::hex(0x3498db));
            });
        ui.column().gap(12).children(|ui| {
            section(ui, label("應用程式資訊", "Application Information"));
            ui.column().gap(4).children(|ui| {
                help(ui, label("版本", "Version"));
                ui.text(env!("CARGO_PKG_VERSION")).text_size(14);
            });
        });
        ui.column().gap(8).children(|ui| {
            section(ui, label("連結", "Links"));
            if ui
                .button(label("GitHub 儲存庫", "GitHub Repository"))
                .outline()
                .w_fill()
                .clicked()
            {
                change = open_path(Path::new("https://github.com/PlusoneChiang/XIVTheCalamity"))
                    .map(|_| false);
            }
            if ui
                .button(label("顯示授權條款", "Show License"))
                .outline()
                .w_fill()
                .clicked()
            {
                ui.open_dialog("license");
            }
            if ui
                .button(label("Give me a Boba!", "Give me a Boba!"))
                .outline()
                .w_fill()
                .clicked()
            {
                change = open_path(Path::new("https://plusone.bobaboba.me")).map(|_| false);
            }
        });
        ui.dialog("license")
            .title(label("授權條款", "License"))
            .children(|ui| {
                ui.text("GPL v3.0 License\n\nSee LICENSE file for details.");
                if ui.button(label("確認", "Confirm")).primary().clicked() {
                    ui.close_dialog("license");
                }
            });
        change
    }

    fn dalamud(
        &mut self,
        ui: &mut Ui<'_>,
        root: &Path,
        active: &str,
        effective: &Value,
        enabled: bool,
    ) {
        let label = translate(effective["launcher"]["language"] == "en-US");
        let values = &effective["dalamud"];
        let pre = effective["launcher"]["developmentMode"] == true
            && values["useLatestPreRelease"] == true;
        let installed = xivthecalamity::dalamud::paths(root, active, pre)
            .ok()
            .and_then(|paths| {
                let injector = Path::new(paths["injectorPath"].as_str()?);
                config::read(&injector.with_file_name("version.json"))
                    .ok()
                    .flatten()
            })
            .unwrap_or(Value::Null);
        ui.column().gap(12).children(|ui| {
            section(ui,"Dalamud");
            two_columns(ui, |ui| {
                ui.text(label("國際服上游版本", "Global Upstream Version"));
                readonly(ui,installed["upstreamVersion"].as_str().or(installed["assemblyVersion"].as_str()).unwrap_or(label("未安裝", "Not installed")));
            }, |ui| {
                ui.text(label("TC 修補版本", "TC Patch Revision"));
                readonly(ui,&installed["tcRevision"].as_u64().map(|v|v.to_string()).unwrap_or("—".into()));
            });
            let mut fields = Fields { section:"dalamud", values, enabled, pending:&mut self.pending };
            two_columns(ui, |ui| {
                fields.toggle(ui,"enabled",label("啟用 Dalamud", "Enable Dalamud"));
                help(ui,label("載入遊戲插件框架", "Load game plugin framework"));
            }, |_| {});
            ui.row().gap(16).items_start().children(|ui| {
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(ui,"useEntryPoint",label("EntryPoint 模式", "EntryPoint Mode"));
                    help(ui,label("由注入器直接啟動遊戲，無需等待延遲", "Dalamud.Injector starts the game directly, no delay needed"));
                });
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(ui,"safeMode",label("安全模式", "Safe Mode"));
                    help(ui,label("停用所有第三方插件", "Disable all third-party plugins"));
                });
            });
            ui.column().w(HALF).gap(4).children(|ui| {
                fields.number(ui,"injectDelay",label("注入延遲", "Inject Delay"),5000,0..=30_000,100);
                help(ui,label("遊戲啟動後等待時間（毫秒）", "Wait time after game starts (milliseconds)"));
            });
            ui.column().w(CONTENT).gap(4).children(|ui| {
                ui.text(label("插件倉庫 URL", "Plugin Repository URL"));
                let mut repos = values["pluginRepoUrl"].as_str().unwrap_or("").replace(';', "\n");
                ui.textarea(&mut repos).w_fill().h(124).read_only();
                help(ui,label("自訂插件來源", "Custom plugin source"));
            });
            fields.enabled &= effective["launcher"]["developmentMode"] == true;
            ui.column().gap(4).children(|ui| {
                fields.toggle(ui,"useLatestPreRelease",label("使用最新 Pre-release 版本", "Use Latest Pre-release Version"));
                help(ui,label("從 GitHub Releases 自動取得最新 pre-release 版本，無 pre-release 時 fallback 至最新 stable", "Automatically fetch the latest pre-release from GitHub Releases; falls back to the latest stable release if none is available"));
            });
            if pre {
                ui.column().w(HALF).gap(4).children(|ui| {
                    ui.text(label("Pre-release 版次", "Pre-release Revision"));
                    readonly(ui,installed["preReleaseRevision"].as_str().unwrap_or("—"));
                });
            }
        });
    }

    fn compatibility(&mut self, ui: &mut Ui<'_>, root: &Path, effective: &Value, enabled: bool) {
        #[cfg(target_os = "macos")]
        self.wine(ui, root, effective, enabled);
        #[cfg(target_os = "linux")]
        self.proton(ui, effective, enabled);
        let _ = (ui, root, effective, enabled);
    }

    #[cfg(target_os = "macos")]
    fn wine(&mut self, ui: &mut Ui<'_>, root: &Path, effective: &Value, enabled: bool) {
        let label = translate(effective["launcher"]["language"] == "en-US");
        let values = &effective["wine"];
        let mut fields = Fields {
            section: "wine",
            values,
            enabled,
            pending: &mut self.pending,
        };
        ui.column().gap(12).children(|ui| {
            section(ui,label("環境設定", "Environment"));
            let platforms = [
                ("ffxiv-wine-12.0-rc3-x86_64",label("ffxiv-wine 12.0-rc3 (x86_64)", "ffxiv-wine 12.0-rc3 (x86_64)")),
                ("ffxiv-wine-12.0-rc3-arm64ec",label("ffxiv-wine 12.0-rc3 (ARM64EC)", "ffxiv-wine 12.0-rc3 (ARM64EC)")),
            ];
            let mut runtime = values["runtime"].as_str().unwrap_or(platforms[0].0);
            let mut arm = runtime == platforms[1].0;
            ui.row().gap(24).items_start().children(|ui| {
                ui.column().w(HALF).gap(4).children(|ui| {
                    ui.text(label("Wine 版本", "Wine version"));
                    if ui.select(&mut runtime,&platforms).w(Sizing::FILL).disabled(!enabled).changed() {
                        fields.set("runtime",json!(runtime));
                        arm = runtime == platforms[1].0;
                    }
                    help(ui,label("儲存或套用版本變更後，啟動器會下載所選版本並重建 Wine Prefix。遊戲執行中時，會等到遊戲關閉。", "Saving or applying a version change downloads the selected version and rebuilds the Wine prefix. If the game is running, the switch waits for it to close."));
                });
                let ink = ui.theme().foreground;
                ui.column().w(214).gap(4).p(8).border(1,ink.alpha(0.16)).rounded(6).children(|ui| {
                    for (name,value) in [
                        (label("架構", "Architecture"), if arm {"ARM64EC"} else {"x86_64"}),
                        (label("版本", "Version"),"v2026.12.27-1"),
                        (label("說明", "Description"),if arm {label("ffxiv-wine 12.0-rc3，使用 ARM64EC + FEX，包含 DXMT。需要 macOS 27 或更新版本，無需使用 Game Mode Loader。", "ffxiv-wine 12.0-rc3 with ARM64EC + FEX and DXMT. Requires macOS 27 or later and works without Game Mode Loader.")} else {label("ffxiv-wine 12.0-rc3，透過 Rosetta 執行並包含 DXMT。", "ffxiv-wine 12.0-rc3 runs through Rosetta and includes DXMT.")}),
                    ] {
                        help(ui,name);
                        ui.text(value);
                    }
                });
            });
            if values["gameModeLoaderEnabled"].is_boolean() {
                ui.column().gap(4).children(|ui| {
                    fields.enabled = enabled && !arm;
                    fields.toggle(ui,"gameModeLoaderEnabled",label("啟用 Game Mode Loader", "Enable Game Mode Loader"));
                    fields.enabled = enabled;
                    help(ui,if arm {label("ARM64EC 版本已內建 Game Mode 支援。", "The ARM64EC build includes Game Mode support.")} else {label("只有啟用 Loader 且遊戲進入 macOS 原生全螢幕時，Game Mode 才會啟用。設定於下次啟動遊戲時生效。", "Game Mode only activates when the loader is enabled and the game enters native macOS full screen. This setting takes effect the next time you launch the game.")});
                });
            }
        });
        ui.column().gap(12).children(|ui| {
            section(ui, label("圖形設定", "Graphics"));
            ui.row().gap(16).items_start().children(|ui| {
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(
                        ui,
                        "metalFxSpatialEnabled",
                        label("啟用 MetalFX", "Enable MetalFX"),
                    );
                    help(ui, label("Apple 升頻技術", "Apple upscaling technology"));
                });
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.slider(
                        ui,
                        "metalFxSpatialFactor",
                        label("MetalFX 倍率", "MetalFX Factor"),
                        1.0..=4.0,
                        1.0,
                        values["metalFxSpatialEnabled"] == true,
                    );
                    help(
                        ui,
                        label(
                            "超解析倍率 (1x-4x，整數倍)",
                            "Upscaling factor (1x-4x, integer multiples)",
                        ),
                    );
                });
            });
            ui.row().gap(16).items_start().children(|ui| {
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(
                        ui,
                        "metal3PerformanceOverlay",
                        label("HUD 顯示", "HUD Display"),
                    );
                    help(
                        ui,
                        label("顯示效能監控資訊", "Show performance monitoring overlay"),
                    );
                });
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.slider(
                        ui,
                        "hudScale",
                        label("HUD 大小", "HUD Scale"),
                        0.5..=2.0,
                        0.5,
                        true,
                    );
                });
            });
            ui.row().gap(16).items_start().children(|ui| {
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(
                        ui,
                        "nativeResolution",
                        label("原生解析度", "Native Resolution"),
                    );
                    help(
                        ui,
                        label(
                            "使用 Retina 原生解析度（畫質較高但效能需求較高）",
                            "Use Retina native resolution (higher quality but more demanding)",
                        ),
                    );
                });
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.number(
                        ui,
                        "maxFramerate",
                        label("最高幀率", "Max Framerate"),
                        60,
                        30..=240,
                        10,
                    );
                    help(
                        ui,
                        label("限制最高 FPS (30-240)", "Limit maximum FPS (30-240)"),
                    );
                });
            });
        });
        let mut discord_action = None;
        ui.column().gap(12).children(|ui| {
            section(ui, label("Discord Rich Presence", "Discord Rich Presence"));
            let status = xivthecalamity::discord::status(root);
            let installed = status["status"]["prefixBridgeInstalled"].as_bool();
            ui.column().gap(4).children(|ui| {
                help(
                    ui,
                    match installed {
                        Some(true) => label("已安裝", "Installed"),
                        Some(false) => label("未安裝", "Not installed"),
                        None => label("尚未檢查", "Not checked"),
                    },
                );
                help(
                    ui,
                    label(
                        "安裝 xbridge 以啟用遊戲內 Discord Rich Presence 橋接",
                        "Install xbridge to enable in-game Discord Rich Presence bridging",
                    ),
                );
            });
            ui.row().gap(6).children(|ui| {
                if ui
                    .button(label("安裝", "Install"))
                    .outline()
                    .small()
                    .disabled(!enabled || installed == Some(true))
                    .clicked()
                {
                    discord_action = Some(true);
                }
                if ui
                    .button(label("移除", "Remove"))
                    .danger()
                    .small()
                    .disabled(!enabled || installed != Some(true))
                    .clicked()
                {
                    discord_action = Some(false);
                }
            });
        });
        let mut tool = None;
        ui.column().gap(12).children(|ui| {
            section(ui,label("進階設定", "Advanced"));
            ui.row().gap(16).items_start().children(|ui| {
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(ui,"fsyncEnabled",label("Fsync", "Fsync"));
                    help(ui,label("快速同步機制 (Linux)", "Fast synchronization (Linux)"));
                });
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(ui,"msync",label("Msync", "Msync"));
                    help(ui,label("macOS 同步機制", "macOS synchronization"));
                });
            });
            ui.row().gap(16).items_start().children(|ui| {
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(ui,"useHomeAlias",label("啟用Home目錄相容模式", "Enable Home directory compatibility mode"));
                    help(ui,label("在 /tmp 建立 Home 目錄別名，改善特殊使用者目錄名稱的路徑相容性", "Create a Home alias under /tmp to improve path compatibility with special user directory names"));
                });
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.text(ui,"wineDebug",label("Wine Debug 參數", "Wine Debug Parameters"),"-all,+module");
                    help(ui,label("Wine 除錯參數 (例如: -all,+module，留空停用)", "Wine debug parameters (e.g., -all,+module, leave empty to disable)"));
                });
            });
            ui.row().gap(6).children(|ui| {
                for (key, name) in [
                    ("winecfg",label("開啟 Winecfg", "Open Winecfg")),
                    ("regedit",label("開啟登錄編輯器", "Open Registry Editor")),
                    ("wineconsole",label("開啟命令列", "Open Command Prompt")),
                ] {
                    if ui.button(name).outline().small().disabled(!enabled).clicked() {
                        tool = Some(key);
                    }
                }
            });
        });
        ui.column().gap(12).children(|ui| {
            section(ui, label("按鍵映射", "Keyboard & Input"));
            for mappings in [
                [
                    (
                        "leftOptionIsAlt",
                        label("左側 Option 鍵", "Left Option Key"),
                        label("映射為 Alt", "Map as Alt"),
                        label("保持 Option", "Keep as Option"),
                    ),
                    (
                        "rightOptionIsAlt",
                        label("右側 Option 鍵", "Right Option Key"),
                        label("映射為 Alt", "Map as Alt"),
                        label("保持 Option", "Keep as Option"),
                    ),
                ],
                [
                    (
                        "leftCommandIsCtrl",
                        label("左側 Command 鍵", "Left Command Key"),
                        label("映射為 Ctrl", "Map as Ctrl"),
                        label("映射為 Alt", "Map as Alt"),
                    ),
                    (
                        "rightCommandIsCtrl",
                        label("右側 Command 鍵", "Right Command Key"),
                        label("映射為 Ctrl", "Map as Ctrl"),
                        label("映射為 Alt", "Map as Alt"),
                    ),
                ],
            ] {
                ui.row().gap(16).items_start().children(|ui| {
                    for (key, name, on, off) in mappings {
                        ui.column().w(HALF).gap(4).children(|ui| {
                            ui.text(name);
                            let mut value = values[key].as_bool().unwrap_or(true);
                            if ui
                                .select(&mut value, &[(true, on), (false, off)])
                                .w(Sizing::FILL)
                                .disabled(!enabled)
                                .changed()
                            {
                                fields.set(key, json!(value));
                            }
                        });
                    }
                });
            }
        });
        if !xivthecalamity::platform::environment::rosetta_available() {
            ui.column().gap(4).children(|ui| {
                help(ui,label("x86_64 Wine 需要 Rosetta 2。安裝前請閱讀並同意 Apple 授權條款。","x86_64 Wine needs Rosetta 2. Review and accept the Apple license before installation."));
                if ui.button(label("同意 Apple 授權條款並安裝 Rosetta 2","Accept Apple license and install Rosetta 2")).outline().disabled(!enabled).clicked() {
                    self.spawn(ui,move || {
                        xivthecalamity::platform::environment::install_rosetta()?;
                        Ok(label("Rosetta 已安裝，請重新啟動程式","Rosetta installed. Restart the launcher.").into())
                    });
                }
            });
        }
        if let Some(install) = discord_action {
            let root = root.to_owned();
            self.spawn(ui, move || {
                if install {
                    xivthecalamity::discord::install(&root)?;
                    Ok(label("xbridge 安裝成功", "xbridge installed successfully").into())
                } else {
                    xivthecalamity::discord::remove(&root)?;
                    Ok(label("xbridge 已移除", "xbridge removed successfully").into())
                }
            });
        }
        if let Some(tool) = tool {
            let root = root.to_owned();
            self.spawn(ui, move || {
                let cfg = config::active(&root).and_then(|name| config::load(&root, &name))?;
                xivthecalamity::platform::environment::launch_tool(&root, &cfg, tool)?;
                Ok(label("已啟動", "Started").into())
            });
        }
    }

    #[cfg(any(target_os = "linux", all(test, target_os = "macos")))]
    fn proton(&mut self, ui: &mut Ui<'_>, effective: &Value, enabled: bool) {
        let label = translate(effective["launcher"]["language"] == "en-US");
        let values = &effective["protonGe"];
        let mut fields = Fields {
            section: "protonGe",
            values,
            enabled,
            pending: &mut self.pending,
        };
        ui.column().gap(12).children(|ui| {
            section(ui, label("圖形設定", "Graphics Settings"));
            ui.row().gap(16).items_start().children(|ui| {
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.toggle(
                        ui,
                        "dxvkHudEnabled",
                        label("DXVK HUD 顯示", "DXVK HUD Display"),
                    );
                    help(
                        ui,
                        label("顯示 DXVK 效能監控資訊", "Show DXVK performance overlay"),
                    );
                });
                ui.column().w(HALF).gap(4).children(|ui| {
                    fields.number(
                        ui,
                        "maxFramerate",
                        label("最高幀率", "Maximum Framerate"),
                        60,
                        30..=240,
                        10,
                    );
                    help(
                        ui,
                        label("限制最高 FPS (30-240)", "Limit maximum FPS (30-240)"),
                    );
                });
            });
        });
        ui.column().gap(12).children(|ui| {
            section(ui, label("效能設定", "Performance Settings"));
            ui.column().w(CONTENT).gap(4).children(|ui| {
                let title = label("啟用 Feral GameMode", "Enable Feral GameMode");
                if xivthecalamity::platform::gamemode_available() {
                    fields.toggle(ui, "gameModeEnabled", title);
                } else {
                    ui.checkbox(&mut false, title).disabled(true);
                    help(ui, label("找不到 gamemoderun，此選項已停用。", "Option disabled because gamemoderun was not found."));
                }
                help(
                    ui,
                    label(
                        "掌機系統通常內建遊戲模式，無需額外啟用 Feral GameMode。",
                        "Most handhelds have a built-in gaming mode and don't need Feral GameMode.",
                    ),
                );
                help(
                    ui,
                    label(
                        "桌面版 Linux 使用者安裝 gamemode 套件後，可啟用此選項，效能可能有所提升。",
                        "On desktop Linux, install the gamemode package and enable this option to see if it improves game performance.",
                    ),
                );
            });
        });
        ui.column().gap(12).children(|ui| {
            section(ui,label("進階設定", "Advanced Settings"));
            for toggles in [
                [("esyncEnabled",label("Esync", "Esync"),label("事件同步機制，提升多執行緒效能", "Event synchronization for better multi-threading")),
                 ("fsyncEnabled",label("Fsync", "Fsync"),label("快速同步機制（需要 Linux 核心 5.16+）", "Fast synchronization (requires Linux kernel 5.16+)"))],
                [("wineAlsaSpacialEnabled",label("ALSA 空間音效向下混音", "ALSA Spatial Audio Downmix"),label("優化耳機雙聲道環繞聽感，改善音訊相容性", "Optimize spatial downmixing, improving audio compatibility")),
                 ("wineAlsaChannels",label("ALSA 聲道數", "ALSA Audio Channels"),label("強制指定聲道數（如 2 聲道，6 代表 5.1 聲道）", "Force specified audio channels (e.g. 2 for stereo, 6 for 5.1)"))],
                [("useProtonOptiscaler",label("啟用 OptiScaler", "Enable OptiScaler"),label("GE-Proton 整合的第三方升頻與補幀工具。進入遊戲後，按 Insert 開啟 OptiScaler 設定面板。", "A third-party upscaling and frame generation tool integrated into GE-Proton. Press Insert in-game to open the OptiScaler settings panel.")),
                 ("useProtonDiscordBridge",label("使用 Proton 內建 Discord 橋接", "Use Proton Built-in Discord Bridge"),label("啟用 GE-Proton 11 原生 Discord 狀態橋接器", "Enable GE-Proton 11 native Discord Rich Presence bridge"))],
            ] {
                ui.row().gap(16).items_start().children(|ui| {
                    for (key,text,description) in toggles {
                        ui.column().w(HALF).gap(4).children(|ui| {
                            if key == "wineAlsaChannels" {
                                let current = values[key].as_i64().unwrap_or(0);
                                let mut draft = if current == 0 { String::new() } else { current.to_string() };
                                ui.text(text);
                                ui.row().w(HALF).gap(4).children(|ui| {
                                    if ui.text_input(&mut draft).w_fill().aria_label(text)
                                        .placeholder(label("自動","Automatic")).disabled(!enabled).changed() {
                                        if draft.is_empty() {
                                            fields.set(key, Value::Null);
                                        } else if let Ok(n @ (2 | 4 | 6 | 8)) = draft.parse::<i64>() {
                                            fields.set(key, json!(n));
                                        }
                                    }
                                    if ui.button("−").w(29).disabled(!enabled || current <= 0).clicked() {
                                        fields.set(key, if current <= 2 { Value::Null } else { json!(current - 2) });
                                    }
                                    if ui.button("+").w(29).disabled(!enabled || current >= 8).clicked() {
                                        fields.set(key, json!(current + 2));
                                    }
                                });
                            } else {
                                fields.toggle(ui,key,text);
                            }
                            help(ui,description);
                        });
                    }
                });
            }
            two_columns(ui, |ui| {
                fields.text(ui,"wineDebug",label("Wine Debug", "Wine Debug"),"-all,+module");
                help(ui,label("Wine 除錯旗標（進階使用者，例如：-all,+module）", "Wine debug flags (advanced users, e.g., -all,+module)"));
            }, |ui| {
                let mut environment = self.environment.clone().unwrap_or_else(|| {
                    values["extraEnvironmentVariables"].as_object().into_iter().flatten()
                        .filter_map(|(k,v)| Some(format!("{k}={}",v.as_str()?))).collect::<Vec<_>>().join("\n")
                });
                ui.text(label("額外環境變數", "Extra Environment Variables"));
                if ui.textarea(&mut environment).aria_label(label("額外環境變數", "Extra Environment Variables")).w_fill().h(82).placeholder("KEY=VALUE\nANOTHER_KEY=VALUE").disabled(!enabled).changed() {
                    self.environment = Some(environment);
                }
                help(ui,label("每行一個 KEY=VALUE，將覆蓋預設 Wine 環境變數", "One KEY=VALUE per line, overrides default Wine environment variables"));
            });
            ui.column().w(HALF).gap(4).children(|ui| {
                fields.text(ui,"launchOptions",label("啟動選項(實驗性功能)", "Launch Options (Experimental)"),"%command%");
                help(ui,label("使用 %command% 代表遊戲指令，例如：~/fgmod/fgmod %command%", "Use %command% as a placeholder for the game command, e.g.: ~/fgmod/fgmod %command%"));
            });
        });
    }

    #[cfg(target_os = "macos")]
    fn spawn(&mut self, ui: &Ui<'_>, task: impl FnOnce() -> Result<String> + Send + 'static) {
        let (send, receive) = std::sync::mpsc::channel();
        let waker = ui.waker();
        self.message = Some("處理中…".into());
        self.job = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(task());
            waker.wake();
        });
    }
}

#[cfg(any(test, target_os = "linux"))]
fn parse_environment(text: &str) -> Result<Value> {
    let mut map = serde_json::Map::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (name, value) = line.split_once('=').context("環境變數請使用 KEY=VALUE")?;
        let name = name.trim();
        ensure!(
            !name.is_empty() && !name.contains('\0') && !value.contains('\0'),
            "環境變數格式無效"
        );
        map.insert(name.into(), json!(value.trim()));
    }
    Ok(Value::Object(map))
}

#[test]
fn parses_environment_without_losing_equals() {
    let values = parse_environment("  DRI_PRIME=1\n EXAMPLE=a=b\n").unwrap();
    assert_eq!(values, json!({"DRI_PRIME":"1", "EXAMPLE":"a=b"}));
    assert!(parse_environment("no delimiter").is_err());
    assert!(parse_environment("=no name").is_err());
}

fn readonly(ui: &mut Ui<'_>, value: &str) {
    let mut value = value.to_owned();
    ui.text_input(&mut value).w_fill().read_only();
}

fn apply_question(label: Label, name: &str, email: Option<&str>) -> String {
    let mut text = label(
        "確定要應用設定檔「{name}」嗎？\n未儲存的變更將會捨棄。",
        "Apply profile \"{name}\"?\nUnsaved changes will be discarded.",
    )
    .replace("{name}", name);
    if let Some(email) = email {
        text.push_str(
            &label(
                "\n此設定檔將與目前使用的帳號「{email}」綁定。",
                "\nThis profile will be linked to the current account ({email}).",
            )
            .replace("{email}", email),
        );
    }
    text
}

fn switch_profile(root: &Path, name: &str, email: Option<&str>) -> Result<()> {
    config::load(root, name)?;
    config::switch(root, name)?;
    if let Some(email) = email {
        super::accounts::dispatch(root, "bind", &json!({"email":email,"profile":name}))?;
    }
    Ok(())
}

#[test]
fn settings_apply_only_writes_drafted_fields() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let stored = json!({
        "gamePath":"",
        "enablePreRelease":true,
        "developmentMode":true,
        "showDalamudTab":true,
        "gameSetupDeferred":true
    });
    config::save_global_update(root, stored).unwrap();
    let mut settings = Settings::default();
    settings.pending = json!({"launcher":{"theme":"valentine"}});
    assert_eq!(
        config::load(root, "default").unwrap()["launcher"]["theme"],
        "dark"
    );
    settings.refresh();
    assert_eq!(
        config::load(root, "default").unwrap()["launcher"]["theme"],
        "dark"
    );

    settings.pending = json!({"dalamud":{"enabled":true}});
    assert!(settings.apply(root, "default", false).unwrap());
    let effective = config::load(root, "default").unwrap();
    assert_eq!(effective["dalamud"]["enabled"], true);
    assert_eq!(effective["launcher"]["showDalamudTab"], true);
    assert_eq!(effective["launcher"]["enablePreRelease"], true);
    assert_eq!(effective["game"]["gameSetupDeferred"], true);

    settings.pending = json!({"launcher":{"theme":"valentine","developmentMode":true}});
    assert!(settings.apply(root, "default", false).unwrap());
    let effective = config::load(root, "default").unwrap();
    assert_eq!(effective["launcher"]["theme"], "valentine");
    assert_eq!(effective["launcher"]["developmentMode"], true);
    assert_eq!(effective["dalamud"]["enabled"], true);
}

#[test]
fn settings_invalid_draft_keeps_existing_files() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let mut settings = Settings::default();
    settings.pending = json!({"launcher":{"theme":"light"},"wine":{"maxFramerate":10}});
    assert!(settings.apply(root, "default", false).is_err());
    assert!(!root.join("global.json").exists());
    assert!(!root.join("config.json").exists());
    assert_eq!(settings.pending["launcher"]["theme"], "light");
}

#[test]
fn settings_columns_align_and_draft_waits_for_apply() {
    use cpui::accesskit::{Action, ActionRequest, TreeId};

    struct Panel {
        settings: Settings,
        root: std::path::PathBuf,
        show_dalamud: bool,
    }

    impl cpui::App for Panel {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            super::left_panel(ui, |ui| {
                self.settings.show(ui, &self.root, 0, true, self.show_dalamud);
            });
        }
    }

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let mut app = Panel {
        settings: Settings::default(),
        root: root.to_owned(),
        show_dalamud: false,
    };
    let mut target = cpui::Offscreen::new(910., 682., 1.).unwrap();
    let mut ctx = cpui::Context::new(super::palette(0));
    ctx.frame(&mut target, &mut app);
    let tree = ctx.accessibility();
    let mut tabs = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == cpui::accesskit::Role::Button)
        .filter_map(|(_, node)| node.bounds())
        .filter(|bounds| bounds.y0 == 42.)
        .collect::<Vec<_>>();
    tabs.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    assert_eq!(tabs.first().unwrap().x0, 10.);
    assert_eq!(tabs.last().unwrap().x1, 550.);
    assert!(tabs.windows(2).all(|pair| pair[0].x1 == pair[1].x0));
    let mode = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("測試模式"))
        .unwrap();
    let updates = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("接收測試通道更新"))
        .unwrap();
    assert!(updates.1.is_disabled());
    let mode_bounds = mode.1.bounds().unwrap();
    let update_bounds = updates.1.bounds().unwrap();
    assert_eq!(mode_bounds.y0, update_bounds.y0);
    assert!(mode_bounds.x1 <= update_bounds.x0);
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("Dalamud")));
    for id in [
        mode.0,
        tree.nodes
            .iter()
            .find(|(_, n)| n.label() == Some("套用"))
            .unwrap()
            .0,
    ] {
        assert!(ctx.accessibility_action(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: id,
            data: None,
        }));
        ctx.frame(&mut target, &mut app);
        if id == mode.0 {
            assert!(!root.join("global.json").exists());
            assert!(
                ctx.accessibility()
                    .nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some("接收測試通道更新") && !n.is_disabled())
            );
        }
    }
    assert_eq!(config::global(root).unwrap()["developmentMode"], true);
    app.show_dalamud = true;
    ctx.frame(&mut target, &mut app);
    assert!(
        ctx.accessibility()
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Dalamud"))
    );
    app.settings.tab = 3;
    ctx.frame(&mut target, &mut app);
    let tree = ctx.accessibility();
    let repos = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == cpui::accesskit::Role::MultilineTextInput)
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert_eq!(repos.x0, mode_bounds.x0);
    assert_eq!(repos.x1 - repos.x0, CONTENT as f64);

    app.settings.tab = 5;
    ctx.frame(&mut target, &mut app);
    let tree = ctx.accessibility();
    let labels: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label())
        .collect();
    assert!(labels.contains(&"GitHub 儲存庫"));
    assert!(!labels.iter().any(|label| label.contains("更新")));
}

#[test]
fn konami_retains_other_pending_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = Settings::default();
    settings.pending = json!({"launcher":{"theme":"winter"}});
    settings.konami_saved();
    assert!(settings.pending.get("dalamud").is_none());
    settings.pending["dalamud"] = json!({"enabled":false,"safeMode":true});
    config::set_dalamud_enabled(dir.path(), true).unwrap();
    settings.konami_saved();
    settings.apply(dir.path(), "default", false).unwrap();
    let value = config::load(dir.path(), "default").unwrap();
    assert_eq!(value["dalamud"]["enabled"], true);
    assert_eq!(value["dalamud"]["safeMode"], true);
    assert_eq!(value["launcher"]["theme"], "winter");
}

#[test]
fn profile_binding_follows_selection_instead_of_login_order() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for email in ["a@example.invalid", "b@example.invalid"] {
        super::accounts::after_login(
            root,
            &json!({"email":email,"password":"example","remember":true}),
        )
        .unwrap();
    }
    let list = || super::accounts::dispatch(root, "list", &Value::Null).unwrap();
    let accounts = list();
    let mut settings = Settings::default();
    let first = accounts["accounts"][0]["email"].as_str().unwrap();
    let second = accounts["accounts"][1]["email"].as_str().unwrap();
    settings.select_account(first.into());
    assert_eq!(settings.current_account(&accounts).unwrap()["email"], first);
    settings.select_account(second.into());
    let email = settings.current_account(&accounts).unwrap()["email"].as_str();
    let prompt = apply_question(translate(false), "other", email);
    assert!(prompt.contains(second) && prompt.contains("綁定") && prompt.contains("未儲存"));
    config::create_profile(root, "other", false).unwrap();
    switch_profile(root, "other", email).unwrap();
    let updated = list();
    assert_eq!(
        settings.current_account(&updated).unwrap()["profile"],
        "other"
    );
    settings.select_account(first.into());
    assert_eq!(
        settings.current_account(&updated).unwrap()["profile"],
        "default"
    );
    settings.select_account(String::new());
    assert!(settings.current_account(&updated).is_none());
    assert!(!apply_question(translate(false), "other", None).contains("綁定"));
}

#[test]
fn profile_prompt_is_centered_in_launcher() {
    use cpui::accesskit::{Action, ActionRequest, Role, TreeId};
    struct Panel(Settings, std::path::PathBuf);
    impl cpui::App for Panel {
        fn ui(&mut self, ui: &mut Ui) {
            super::left_panel(ui, |ui| {
                self.0.show(ui, &self.1, 0, true, false);
            });
        }
    }
    let dir = tempfile::tempdir().unwrap();
    config::create_profile(dir.path(), "other", false).unwrap();
    let mut app = Panel(
        Settings {
            tab: 1,
            ..Default::default()
        },
        dir.path().to_owned(),
    );
    let mut ctx =
        cpui::Context::new(super::palette(0).with_motion_effect(cpui::MotionEffect::Popup, false));
    let mut target = cpui::Offscreen::new(910., 682., 1.).unwrap();
    ctx.frame(&mut target, &mut app);
    for (open, finish) in [("刪除", "取消"), ("應用", "應用")] {
        for (button, opening) in [(open, true), (finish, false)] {
            let tree = ctx.accessibility();
            let (id, _) = tree
                .nodes
                .iter()
                .rfind(|(_, n)| {
                    n.role() == Role::Button && n.label() == Some(button) && !n.is_disabled()
                })
                .unwrap();
            assert!(ctx.accessibility_action(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *id,
                data: None
            }));
            ctx.frame(&mut target, &mut app);
            assert_eq!(app.0.profile_action.is_some(), opening);
            if opening {
                let tree = ctx.accessibility();
                let dialog = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.role() == Role::Dialog)
                    .unwrap()
                    .1
                    .bounds()
                    .unwrap();
                assert!((dialog.x0 + dialog.x1 - 910.).abs() <= 2., "{dialog:?}");
                assert!((dialog.y0 + dialog.y1 - 682.).abs() <= 2., "{dialog:?}");
                assert_eq!(config::active(dir.path()).unwrap(), "default");
            }
        }
    }
    assert_eq!(config::active(dir.path()).unwrap(), "other");
}

#[cfg(target_os = "macos")]
#[test]
fn only_a_changed_runtime_queues_wine_preparation() {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = Settings::default();
    let current = config::load(dir.path(), "default").unwrap()["wine"]["runtime"].clone();
    for (runtime, expected) in [
        (current, false),
        (json!("ffxiv-wine-12.0-rc3-arm64ec"), true),
        (json!("ffxiv-wine-12.0-rc3-arm64ec"), false),
    ] {
        settings.pending = json!({"wine":{"runtime":runtime}});
        assert!(settings.apply(dir.path(), "default", false).unwrap());
        assert_eq!(std::mem::take(&mut settings.wine_pending), expected);
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn proton_advanced_fields_follow_the_original_two_column_grid() {
    struct Panel(Settings);
    impl cpui::App for Panel {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.column().w(CONTENT).gap(20).children(|ui| {
                self.0.proton(ui, &json!({"protonGe":{}}), true);
            });
        }
    }
    let mut panel = Panel(Settings::default());
    let mut ctx = cpui::Context::new(super::palette(0));
    let mut target = cpui::Offscreen::new(540., 1200., 1.).unwrap();
    ctx.frame(&mut target, &mut panel);
    let tree = ctx.accessibility();
    let field = |name: &str| {
        tree.nodes
            .iter()
            .find(|(_, node)| {
                node.label() == Some(name) && node.role() != cpui::accesskit::Role::Label
            })
            .and_then(|(_, node)| node.bounds())
            .unwrap_or_else(|| panic!("missing {name}"))
    };
    let debug = field("Wine Debug");
    let env = field("額外環境變數");
    let launch = field("啟動選項(實驗性功能)");
    assert_eq!(debug.y0, env.y0);
    assert_eq!(debug.x0, launch.x0);
    assert_eq!(env.x0 - debug.x1, 16.);
    assert_eq!(env.x1 - debug.x0, CONTENT as f64);
    assert!(launch.y0 > env.y1);
}
