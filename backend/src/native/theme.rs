use cpui::{Bitmap, Color, ColorStop, GradientShape, Rect};

pub(super) fn noto_sans_tc() -> &'static [u8] {
    use std::{io::Read, sync::LazyLock};

    static FONT: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let compressed = include_bytes!(concat!(env!("OUT_DIR"), "/NotoSansTC.ttf.zlib"));
        let mut bytes = Vec::new();
        flate2::read::ZlibDecoder::new(&compressed[..])
            .read_to_end(&mut bytes)
            .expect("Invalid bundled Noto Sans TC font");
        bytes
    });
    &FONT
}

pub(super) const THEME_NAMES: [&str; 4] = ["dark", "light", "winter", "valentine"];

pub(super) fn theme_index(name: &str) -> usize {
    THEME_NAMES
        .iter()
        .position(|&theme| theme == name)
        .unwrap_or(0)
}

const PINK: u32 = 0xffb6c1;
const WINTER: [u32; 3] = [0x133150, 0x051125, 0x18425d];

pub(super) fn background(p: &mut cpui::Painter, theme: usize) {
    let area = Rect::new(0., 0., 910., 682.);
    if theme == 2 {
        p.fill_gradient(
            area,
            0.,
            GradientShape::Linear(135.),
            &[
                ColorStop::new(Color::hex(WINTER[0]).alpha(0.5), 0.),
                ColorStop::new(Color::hex(WINTER[1]).alpha(0.5), 0.65),
                ColorStop::new(Color::hex(WINTER[2]).alpha(0.5), 1.),
            ],
        );
    } else {
        let (color, alpha) = match theme {
            1 => (0xdce4f0, 0.8),
            3 => (PINK, 0.5),
            _ => (0, 0.8),
        };
        p.rect(area, Color::hex(color).alpha(alpha));
    }
}

pub(super) fn palette(theme: usize) -> cpui::Theme {
    let mut palette = if theme == 1 {
        cpui::Theme::light()
    } else {
        cpui::Theme::dark()
    };
    palette.font_size = 14.;
    palette.font_size_sm = 12.;
    palette.font_size_heading = 16.;
    palette.font_size_title = 16.;
    palette.control_height = 29.;
    palette.radius = 6.;
    palette.foreground = Color::hex(if theme == 1 { 0x1a1a2e } else { 0xffffff });
    let (secondary, border) = match theme {
        1 => (Color::hex(0).alpha(0.07), Color::hex(0).alpha(0.18)),
        2 => (
            Color::hex(0x85cbff).alpha(0.12),
            Color::hex(0x9ed9ff).alpha(0.28),
        ),
        3 => (
            Color::hex(0xffb4c3).alpha(0.15),
            Color::hex(0xffb4c3).alpha(0.30),
        ),
        _ => (
            Color::hex(0xffffff).alpha(0.1),
            Color::hex(0xffffff).alpha(0.2),
        ),
    };
    palette.scrim = Color::hex(0).alpha(0.);
    palette.secondary = secondary;
    palette.border = border;
    palette.border_strong = border;
    palette.surface = Color::hex([0x4c4c4c, 0xffffff, 0x203c56, 0xa28287][theme]);
    palette.danger_foreground = Color::hex(0xffffff);
    palette = palette.with_accent(Color::hex(if theme == 2 { 0x1b668c } else { 0x2980b9 }));
    palette.accent_foreground = Color::hex(0xffffff);
    palette
}

pub(super) fn mask(i: usize) -> Option<Bitmap> {
    let bytes: &[u8] = match i {
        2 => include_bytes!("../../../frontend/resources/snowflake.png"),
        3 => include_bytes!("../../../frontend/resources/valentine.png"),
        _ => return None,
    };
    let src = Bitmap::from_png(bytes).expect("bundled theme mask");
    let (w, h) = src.size();
    let mut pixels = src.rgba().to_vec();
    // Grayscale stores the original alpha. The tint and AppKit blur use its inverse.
    let stops = WINTER.map(u32::to_be_bytes);
    for (n, px) in pixels.chunks_exact_mut(4).enumerate() {
        px[3] = 255 - px[0];
        if i == 3 {
            px[..3].copy_from_slice(&PINK.to_be_bytes()[1..]);
        } else {
            let t = (n as u32 % w + n as u32 / w) as f32 / (w + h - 2) as f32;
            let (a, b, f) = if t < 0.65 {
                (0, 1, t / 0.65)
            } else {
                (1, 2, (t - 0.65) / 0.35)
            };
            for c in 0..3 {
                px[c] =
                    (stops[a][c + 1] as f32 * (1. - f) + stops[b][c + 1] as f32 * f).round() as u8;
            }
        }
    }
    Bitmap::from_rgba(w, h, pixels)
}

#[test]
fn seasonal_assets() {
    for i in 2..4 {
        let tint = mask(i).unwrap();
        assert_eq!(tint.size(), (2000, 1500));
        let mut px = tint.rgba().chunks_exact(4);
        assert!(px.clone().any(|p| p[3] == 0));
        assert!(px.clone().any(|p| p[3] == 255));
        if i == 3 {
            assert!(px.all(|p| p[..3] == [255, 182, 193]));
        }
    }
}
