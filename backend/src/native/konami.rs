use cpui::{Key, KeyCode, Ui};
use std::collections::VecDeque;

const CODE: [KeyCode; 10] = {
    use Key::{Down, Left, Right, Up};
    use KeyCode::{Char, Named};
    [
        Named(Up),
        Named(Up),
        Named(Down),
        Named(Down),
        Named(Left),
        Named(Right),
        Named(Left),
        Named(Right),
        Char('b'),
        Char('a'),
    ]
};

#[derive(Default)]
pub(super) struct Konami(VecDeque<KeyCode>);

impl Konami {
    fn push(&mut self, key: KeyCode) -> bool {
        self.0.push_back(key);
        while !CODE
            .iter()
            .copied()
            .take(self.0.len())
            .eq(self.0.iter().copied())
        {
            self.0.pop_front();
        }
        if self.0.len() == CODE.len() {
            self.0.clear();
            return true;
        }
        false
    }

    pub fn listen(&mut self, ui: &mut Ui, active: bool) {
        if !active || ui.is_dialog_open("konami") {
            self.0.clear();
        } else if ui.input().shortcuts.iter().any(|s| self.push(s.key)) {
            ui.open_dialog("konami");
        }
    }
}

pub(super) fn dialog(ui: &mut Ui, english: bool, theme: usize) -> Option<bool> {
    use super::notice::{Choice, Kind, Notice};
    use cpui::ButtonVariant;
    let tr = |zh, en| if english { en } else { zh };
    let result = Notice {
        kind: Kind::Warning,
        title: tr(
            "是否啟用 Dalamud 擴充套件框架？",
            "Enable the Dalamud plugin framework?",
        ),
        message: tr(
            "使用 Dalamud 可能導致帳號停權或遊戲閃退，相關風險請自行承擔。",
            "Dalamud may lead to account suspension or game crashes. Use at your own risk.",
        ),
        actions: &[
            (Choice::Cancel, tr("取消", "Cancel"), ButtonVariant::Ghost),
            (
                Choice::Alternative,
                tr("停用 Dalamud", "Disable Dalamud"),
                ButtonVariant::Outline,
            ),
            (
                Choice::Confirm,
                tr("啟用 Dalamud", "Enable Dalamud"),
                ButtonVariant::Primary,
            ),
        ],
    }
    .show(ui, "konami", theme);
    match result {
        Some(Choice::Confirm) => Some(true),
        Some(Choice::Alternative) => Some(false),
        _ => None,
    }
}

#[test]
fn konami_requires_a_complete_consecutive_sequence() {
    let mut detector = Konami::default();
    assert!(!CODE[..8].iter().any(|&k| detector.push(k)));
    assert!(!detector.push(KeyCode::Char('x')));
    assert!(!detector.push(CODE[0]));
    for _ in 0..2 {
        assert!(!CODE[..9].iter().any(|&k| detector.push(k)));
        assert!(detector.push(CODE[9]));
    }
}

#[test]
fn shortcut_is_scoped_to_settings_and_can_be_reopened() {
    #[derive(Default)]
    struct Screen {
        code: Konami,
        settings: bool,
        opened: bool,
    }
    impl cpui::App for Screen {
        fn ui(&mut self, ui: &mut Ui) {
            self.code.listen(ui, self.settings);
            self.opened = ui.is_dialog_open("konami");
            if self.opened {
                dialog(ui, false, 0);
            }
        }
    }
    let mut screen = Screen::default();
    let mut ctx = cpui::Context::new(super::palette(0));
    let mut target = cpui::Offscreen::new(910., 682., 1.).unwrap();
    for settings in [false, true, true] {
        screen.settings = settings;
        for key in CODE {
            ctx.input.push_shortcut(cpui::Shortcut::new(key));
            ctx.frame(&mut target, &mut screen);
        }
        assert_eq!(screen.opened, settings);
        ctx.input.push_key(Key::Escape);
        ctx.frame(&mut target, &mut screen);
        ctx.frame(&mut target, &mut screen);
        assert!(!screen.opened);
    }
}

#[test]
fn warning_actions_are_distinct_and_cancel_is_safe() {
    use cpui::accesskit::{Action, ActionRequest, TreeId};
    struct Prompt {
        first: bool,
        choice: Option<bool>,
        closed: bool,
    }
    impl cpui::App for Prompt {
        fn ui(&mut self, ui: &mut Ui) {
            if std::mem::take(&mut self.first) {
                ui.open_dialog("konami");
            }
            if ui.is_dialog_open("konami") {
                self.choice = dialog(ui, false, 0);
            }
            self.closed = !ui.is_dialog_open("konami");
        }
    }
    for (button, expected) in [
        ("取消", None),
        ("啟用 Dalamud", Some(true)),
        ("停用 Dalamud", Some(false)),
    ] {
        let mut app = Prompt {
            first: true,
            choice: None,
            closed: false,
        };
        let mut ctx = cpui::Context::new(
            super::palette(0).with_motion_effect(cpui::MotionEffect::Popup, false),
        );
        let mut surface = cpui::Offscreen::new(910., 682., 1.).unwrap();
        ctx.frame(&mut surface, &mut app);
        let (id, _) = ctx
            .accessibility()
            .nodes
            .into_iter()
            .find(|(_, n)| n.label() == Some(button))
            .unwrap();
        assert!(ctx.accessibility_action(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: id,
            data: None
        }));
        ctx.frame(&mut surface, &mut app);
        assert!(app.closed);
        assert_eq!(app.choice, expected);
    }
}
