use std::path::Path;

use cpui::{Align, Color, Ui};
use serde_json::Value;
use xivthecalamity::{config, game::validate_game_directory};

const DIALOG: &str = "game-directory-setup";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    None,
    Installed,
    Deferred,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Prompt {
    Initial,
    Unavailable,
    Reminder,
}

fn startup_prompt(global: &Value) -> Option<Prompt> {
    let current = global["gamePath"].as_str().unwrap_or_default();
    if !current.is_empty() {
        validate_game_directory(Path::new(current))
            .is_err()
            .then_some(Prompt::Unavailable)
    } else {
        (global["gameSetupDeferred"] != true).then_some(Prompt::Initial)
    }
}

pub(super) struct Setup {
    prompt: Option<Prompt>,
    error: Option<String>,
}

impl Setup {
    pub(super) fn new(root: &Path) -> anyhow::Result<Self> {
        let prompt = startup_prompt(&config::global(root)?);
        Ok(Self {
            prompt,
            error: None,
        })
    }

    pub(super) fn is_open(&self) -> bool {
        self.prompt.is_some()
    }

    pub(super) fn open(&mut self) {
        self.prompt.get_or_insert(Prompt::Reminder);
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        root: &Path,
        english: bool,
        theme: usize,
    ) -> Outcome {
        let Some(prompt) = self.prompt else {
            return Outcome::None;
        };
        let tr = |zh, en| if english { en } else { zh };
        if !ui.is_dialog_open(DIALOG) {
            ui.open_dialog(DIALOG);
        }

        let mut palette = ui.theme();
        palette.scrim = Color::hex(0).alpha(0.);
        let surface = super::notice::surface(theme);
        let ink = Color::hex(if theme == 1 { 0x151c2a } else { 0xffffff });
        palette.foreground = ink;
        palette.surface = Color::hex(0).alpha(0.);
        palette.border = palette.surface;
        palette.shadow = palette.surface;
        palette.spacing = 0.;
        palette.border_strong = ink.alpha(0.2);
        palette.radius = 6.;
        palette.font_size = 13.;
        palette.control_height = 42.;
        palette = palette.with_accent(Color::hex(if theme == 2 { 0x287ca4 } else { 0xe94560 }));
        palette.accent_foreground = Color::hex(0xffffff);

        let title = tr("遊戲目錄設定", "Game Directory Setup");
        let choose = tr("選擇遊戲安裝目錄", "Choose Game Installation Directory");
        let description = if prompt == Prompt::Unavailable {
            tr(
                "原本的遊戲安裝目錄無法使用。請重新選擇目錄，或選擇稍後安裝以清除原路徑。",
                "The previous game installation directory is unavailable. Choose another directory, or select Install Later to clear the previous path.",
            )
        } else {
            tr(
                "請選擇已安裝遊戲的目錄，或選擇要安裝遊戲的位置。若只想執行 Benchmark，可以稍後再安裝遊戲。",
                "Choose an existing game installation or where to install the game. You can install later if you only want to run the benchmark.",
            )
        };
        let intent = ui.with_theme(palette, |ui| {
            ui.dialog(DIALOG).children(|ui| {
                ui.column().w_fill().items_center().children(|ui| {
                    ui.column()
                        .w(480)
                        .p(32)
                        .gap(20)
                        .rounded(12)
                        .bg(surface)
                        .border(1, ink.alpha(0.1))
                        .shadow(32, 8, Color::hex(0).alpha(0.5))
                        .text_color(ink)
                        .children(|ui| {
                            ui.heading(title)
                                .w_fill()
                                .text_size(18)
                                .font_semibold()
                                .text_align(Align::Center);
                            ui.text(description)
                                .w_fill()
                                .text_align(Align::Center)
                                .text_color(ink.alpha(0.7));
                            if let Some(message) = &self.error {
                                ui.text(message)
                                    .w_fill()
                                    .text_align(Align::Center)
                                    .text_color(if theme == 1 {
                                        Color::hex(0x992436)
                                    } else {
                                        Color::hex(0xffacb5)
                                    });
                            }
                            ui.column().w_fill().pt(8).gap(12).children(|ui| {
                                if ui.button(choose).primary().w_fill().clicked() {
                                    return Outcome::Installed;
                                }
                                let defer = ui
                                    .column()
                                    .w_fill()
                                    .rounded(6)
                                    .bg(ink.alpha(if theme == 1 { 0.07 } else { 0.1 }))
                                    .children(|ui| {
                                        ui.button(tr("稍後安裝", "Install Later"))
                                            .outline()
                                            .w_fill()
                                            .clicked()
                                    });
                                if defer {
                                    return Outcome::Deferred;
                                }
                                Outcome::None
                            })
                        })
                })
            })
        });

        if ui.dialog_dismissed(DIALOG) {
            // The original dialog requires an explicit choice.
            ui.open_dialog(DIALOG);
            ui.request_repaint();
            return Outcome::None;
        }

        let intent = intent.unwrap_or(Outcome::None);
        if intent == Outcome::None {
            return intent;
        }
        let committed = match intent {
            Outcome::Installed => config::global(root).and_then(|global| {
                super::settings::choose_game_path(
                    root,
                    global["gamePath"].as_str().unwrap_or_default(),
                    english,
                )
            }),
            Outcome::Deferred if prompt != Prompt::Reminder => {
                config::global(root).and_then(|mut global| {
                    global["gamePath"] = Value::String(String::new());
                    global["gameSetupDeferred"] = Value::Bool(true);
                    config::validate_global_update(&global)?;
                    config::save_global_update(root, global).map(|_| true)
                })
            }
            Outcome::Deferred => Ok(true),
            Outcome::None => unreachable!(),
        };
        match committed {
            Ok(true) => {
                self.prompt = None;
                self.error = None;
                ui.close_dialog(DIALOG);
                ui.request_repaint();
                intent
            }
            Ok(false) => Outcome::None,
            Err(error) => {
                let message = tr("設定遊戲目錄時發生錯誤", "Error occurred during setup");
                self.error = Some(format!("{message}\n{error}"));
                ui.request_repaint();
                Outcome::None
            }
        }
    }
}

pub(super) fn reminder(
    ui: &mut Ui<'_>,
    english: bool,
    theme: usize,
    alongside_update: bool,
) -> bool {
    let left = if alongside_update { 734. } else { 654. };
    let label = if english {
        "Install Game"
    } else {
        "安裝遊戲"
    };
    super::updater::reminder_button(ui, label, theme, left, 152., 0x667eea)
}

#[test]
fn setup_is_required_until_a_path_is_valid_or_the_user_defers() {
    use serde_json::json;

    let root = tempfile::tempdir().unwrap();
    let missing = root.path().join("missing");
    assert_eq!(startup_prompt(&json!({})), Some(Prompt::Initial));
    assert_eq!(startup_prompt(&json!({"gameSetupDeferred":true})), None);
    assert_eq!(
        startup_prompt(&json!({"gamePath":missing,"gameSetupDeferred":true})),
        Some(Prompt::Unavailable)
    );
    std::fs::create_dir(root.path().join("boot")).unwrap();
    std::fs::create_dir(root.path().join("game")).unwrap();
    assert_eq!(startup_prompt(&json!({"gamePath":root.path()})), None);
}

#[test]
fn defer_persists_choice_and_reminder_reopens_the_dialog() {
    struct Launcher {
        root: tempfile::TempDir,
        setup: Setup,
        outcome: Outcome,
    }

    impl cpui::App for Launcher {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            if !self.setup.is_open() && reminder(ui, false, 0, false) {
                self.setup.open();
            }
            let outcome = ui
                .stack()
                .fill()
                .rounded(super::RADIUS)
                .overflow_hidden()
                .children(|ui| {
                    let result = self.setup.show(ui, self.root.path(), false, 0);
                    if self.setup.is_open() {
                        super::notice::backdrop(ui, 0.8);
                    }
                    result
                });
            if outcome != Outcome::None {
                self.outcome = outcome;
            }
        }
    }

    let root = tempfile::tempdir().unwrap();
    let setup = Setup::new(root.path()).unwrap();
    let mut app = Launcher {
        root,
        setup,
        outcome: Outcome::None,
    };
    let mut surface = cpui::Offscreen::new_transparent(910., 682., 1.).unwrap();
    let theme = cpui::Theme::dark().with_motion_effect(cpui::MotionEffect::Popup, false);
    let mut ctx = cpui::Context::new(theme);

    fn click(
        ctx: &mut cpui::Context,
        surface: &mut cpui::Offscreen,
        app: &mut Launcher,
        label: &str,
    ) {
        ctx.frame(surface, app);
        let (_, button) = ctx
            .accessibility()
            .nodes
            .into_iter()
            .find(|(_, node)| {
                node.role() == cpui::accesskit::Role::Button && node.label() == Some(label)
            })
            .unwrap_or_else(|| panic!("No button labelled {label:?}"));
        let bounds = button.bounds().unwrap();
        ctx.input.pointer = Some((
            ((bounds.x0 + bounds.x1) / 2.) as f32,
            ((bounds.y0 + bounds.y1) / 2.) as f32,
        ));
        ctx.frame(surface, app);
        ctx.input.pressed = true;
        ctx.input.released = true;
        ctx.frame(surface, app);
    }

    ctx.frame(&mut surface, &mut app);
    ctx.frame(&mut surface, &mut app);
    let pixels = &surface.snapshot().pixels;
    for corner in [0, 909, 681 * 910, pixels.len() - 1] {
        assert_eq!(pixels[corner] >> 24, 0);
    }
    assert!((202..=206).contains(&(pixels[455] >> 24)));
    click(&mut ctx, &mut surface, &mut app, "稍後安裝");
    assert_eq!(app.outcome, Outcome::Deferred);
    assert!(!app.setup.is_open());
    assert_eq!(
        config::global(app.root.path()).unwrap()["gameSetupDeferred"],
        true
    );
    assert!(!Setup::new(app.root.path()).unwrap().is_open());

    click(&mut ctx, &mut surface, &mut app, "安裝遊戲");
    assert!(app.setup.is_open());
    assert_eq!(app.setup.prompt, Some(Prompt::Reminder));
}
