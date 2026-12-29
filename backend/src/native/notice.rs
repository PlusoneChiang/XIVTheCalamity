use cpui::{ButtonVariant, Color, Font, Sizing, Ui};

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Info,
    Warning,
    Error,
}

pub(super) fn surface(theme: usize) -> Color {
    Color::hex([0x25252b, 0xf7f9fc, 0x10243d, 0x3b262e][theme])
}

// CPUI's modal input layer spans the rectangular native window. Paint its tint
// inside the launcher's rounded clip instead, below the floating dialog.
pub(super) fn backdrop(ui: &mut Ui, opacity: f32) {
    ui.canvas(Sizing::FILL, Sizing::FILL)
        .pointer_events_none()
        .paint(|p| {
            p.rounded(
                cpui::Rect::new(0., 0., 910., 682.),
                super::RADIUS,
                Color::hex(0).alpha(opacity),
            )
        });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Choice {
    Cancel,
    Alternative,
    Confirm,
}

pub(super) struct Notice<'a> {
    pub kind: Kind,
    pub title: &'a str,
    pub message: &'a str,
    pub actions: &'a [(Choice, &'a str, ButtonVariant)],
}

impl Notice<'_> {
    pub fn show(&self, ui: &mut Ui, key: &str, theme: usize) -> Option<Choice> {
        let light = theme == 1;
        let (symbol, accent) = match self.kind {
            Kind::Info => ("i", if light { 0x2458a5 } else { 0x8cbfff }),
            Kind::Warning => ("!", if light { 0x8c5100 } else { 0xf7bd66 }),
            Kind::Error => ("×", if light { 0xa32743 } else { 0xf99aa6 }),
        };
        let accent = Color::hex(accent);
        let mut palette = ui.theme();
        let ink = palette.foreground;
        let edge = palette.border_strong;
        palette.scrim = Color::hex(0).alpha(0.);
        palette.surface = palette.scrim;
        palette.border = palette.scrim;
        palette.shadow = palette.scrim;
        palette.spacing = 8.;
        palette.control_height = 34.;
        palette.radius = 8.;
        palette.font_size = 13.;
        let mut choice = None;
        ui.with_theme(palette, |ui| {
            ui.dialog(key).children(|ui| {
                ui.column().w_fill().items_center().children(|ui| {
                    ui.column()
                        .w(420)
                        .p(24)
                        .rounded(16)
                        .bg(surface(theme))
                        .border(1, edge)
                        .shadow(16, 4, Color::hex(0).alpha(0.35))
                        .gap(12)
                        .text_color(ink)
                        .children(|ui| {
                            ui.row().gap(10).items_center().children(|ui| {
                                ui.canvas(28., 28.).paint(|p| {
                                    p.circle((14., 14.), 13., 1.5, accent);
                                    let font = Font::ui(17.).bold();
                                    p.text(
                                        font,
                                        ((28. - p.measure(font, symbol)) / 2., 3.),
                                        symbol,
                                        accent,
                                    );
                                });
                                ui.heading(self.title).text_size(18).font_semibold().w(332);
                            });
                            ui.text(self.message)
                                .w_fill()
                                .text_size(14)
                                .line_height(22)
                                .text_color(ink.alpha(0.82));
                            ui.row()
                                .w_fill()
                                .pt(8)
                                .gap(8)
                                .items_center()
                                .children(|ui| {
                                    ui.spacer();
                                    for &(action, label, style) in self.actions {
                                        let r = ui.button(label).variant(style).response();
                                        if action == Choice::Cancel || self.actions.len() == 1 {
                                            ui.focus_on_open(&r);
                                        }
                                        if r.clicked() {
                                            choice = Some(action);
                                        }
                                    }
                                });
                        });
                });
            });
        });
        if choice.is_some() {
            ui.close_dialog(key);
        }
        if ui.dialog_dismissed(key) {
            return Some(Choice::Cancel);
        }
        choice
    }
}
