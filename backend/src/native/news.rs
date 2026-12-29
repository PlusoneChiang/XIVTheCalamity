use super::button;
use cpui::{Bitmap, Color, Font, Motion, Rect, Ui};
use reqwest::{Url, blocking::Client};
use serde_json::Value;
use std::{
    io::Read,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

enum Update {
    Feed(Value),
    Banner(String, Bitmap),
}

#[derive(Default)]
pub struct News {
    pending: Option<mpsc::Receiver<Update>>,
    feed: Option<Value>,
    banners: Vec<(String, Bitmap)>,
    failed: bool,
    open_failed: bool,
    category: usize,
    banner: usize,
    next_banner: Option<Instant>,
    slide: Option<(usize, f32, Instant)>,
    focused: bool,
    hovered: bool,
}

fn load(send: mpsc::Sender<Update>) -> Option<()> {
    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let feed = xivthecalamity::news::fetch(&client).ok()?;
    send.send(Update::Feed(feed.clone())).ok()?;
    for item in feed["banners"].as_array()? {
        let Some(image) = item["imageUrl"].as_str() else {
            continue;
        };
        let Some(link) = item["url"].as_str() else {
            continue;
        };
        if let Some(bitmap) = banner_image(&client, image) {
            send.send(Update::Banner(link.to_owned(), bitmap)).ok()?;
        }
    }
    Some(())
}

fn banner_image(client: &Client, image: &str) -> Option<Bitmap> {
    let url = Url::parse(image).ok()?;
    if url.host_str() != Some("file.ffxiv.com.tw") || !xivthecalamity::news::official_web(&url) {
        return None;
    }
    let mut bytes = Vec::new();
    client
        .get(url)
        .timeout(Duration::from_secs(4))
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .take(2_000_001)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 2_000_000 {
        return None;
    }
    Bitmap::from_png(&bytes)
        .or_else(|_| Bitmap::from_jpeg(&bytes))
        .ok()
}

fn open(link: &str) -> bool {
    let Ok(url) = Url::parse(link) else {
        return false;
    };
    if !xivthecalamity::news::official_web(&url) {
        return false;
    }
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = Command::new("explorer.exe");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = Command::new("xdg-open");
    let Ok(mut child) = command.arg(url.as_str()).spawn() else {
        return false;
    };
    thread::spawn(move || {
        let _ = child.wait();
    });
    true
}

impl News {
    fn start(&mut self) {
        let (send, receive) = mpsc::channel();
        self.failed = false;
        self.pending = Some(receive);
        thread::spawn(move || {
            let _ = load(send);
        });
    }

    pub fn show(&mut self, ui: &mut Ui<'_>, theme: usize, english: bool) {
        let tr = |zh, en| if english { en } else { zh };
        if self.feed.is_none() && self.pending.is_none() && !self.failed {
            self.start();
        }
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(Update::Feed(feed)) => {
                    self.feed = Some(feed);
                    ui.request_repaint();
                }
                Ok(Update::Banner(link, bitmap)) => {
                    self.banners.push((link, bitmap));
                    ui.request_repaint();
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.failed = self.feed.is_none();
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.request_repaint_after(Duration::from_millis(100))
                }
            }
        }

        let [
            bg,
            ink,
            muted,
            accent,
            surface,
            selected,
            hover,
            border,
            badge,
            outline,
        ] = PALETTES[theme].map(Color::hex);
        ui.column().pl(10).pt(42).children(|ui| {
            ui.column()
                .w(540)
                .h(630)
                .p(20)
                .gap(14)
                .rounded(16)
                .border(1, border)
                .bg(bg.alpha(if theme == 2 { 0.75 } else { 1. }))
                .text_color(ink)
                .children(|ui| {
                    if self.feed.is_none() {
                        ui.text(if self.failed {
                            tr(
                                "目前無法載入官方公告。",
                                "Official announcements are currently unavailable.",
                            )
                        } else {
                            tr("載入官方公告中…", "Loading official announcements…")
                        });
                        if self.failed && ui.button(tr("重新整理", "Retry")).clicked() {
                            self.start();
                        }
                        return;
                    }
                    self.carousel(ui);
                    let feed = self.feed.as_ref().unwrap();
                    let categories = ["最新", "活動", "更新", "維護", "其他"];
                    let mut changed = false;
                    ui.row()
                        .w(498)
                        .h(36)
                        .p(4)
                        .gap(4)
                        .rounded(8)
                        .bg(surface)
                        .children(|ui| {
                            for (index, name) in categories.iter().enumerate() {
                                let name = tr(
                                    *name,
                                    ["Latest", "Events", "Updates", "Service", "Other"][index],
                                );
                                let active = index == self.category;
                                let (click, _) = button(ui, 94.8, 28., name, |p| {
                                    if active || p.response().hovered() {
                                        p.rounded(
                                            Rect::new(0., 0., 94.8, 28.),
                                            5.,
                                            if active { selected } else { hover },
                                        );
                                    }
                                    let font = if active {
                                        Font::ui(12.).bold()
                                    } else {
                                        Font::ui(12.)
                                    };
                                    p.text(
                                        font,
                                        ((94.8 - p.measure(font, name)) / 2., 6.),
                                        name,
                                        if active { accent } else { muted },
                                    );
                                });
                                if click {
                                    self.category = index;
                                    changed = true;
                                }
                            }
                        });
                    let height = if self.banners.is_empty() { 492 } else { 312 };
                    let (_, area) = ui.scroll().w(498).h(height).children_with_response(|ui| {
                        let mut matched = false;
                        for item in feed["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|item| {
                                self.category == 0 || item["category"] == categories[self.category]
                            })
                            .take(if self.category == 0 { 10 } else { usize::MAX })
                        {
                            let (Some(title), Some(link)) =
                                (item["title"].as_str(), item["url"].as_str())
                            else {
                                continue;
                            };
                            let pinned = item["isPinned"] == true;
                            let date = item["date"].as_str().unwrap_or("");
                            let category = item["category"].as_str().unwrap_or("");
                            let label = format!(
                                "{date} {category} {}{title}",
                                if pinned { "置頂 " } else { "" }
                            );
                            let (click, row) = button(ui, 490., 31., &label, |p| {
                                let hot = p.response().hovered() || p.response().focused();
                                if hot {
                                    p.rect(Rect::new(0., 0., 490., 31.), hover);
                                }
                                if matched {
                                    p.rect(Rect::new(0., 0., 490., 1.), border);
                                }
                                p.text(Font::ui(11.), (0., 8.), date, muted);
                                p.text(Font::ui(10.), (82., 9.), category, muted);
                                if pinned {
                                    p.rounded(Rect::new(118., 6., 30., 19.), 3., outline);
                                    p.rounded(Rect::new(119., 7., 28., 17.), 2., badge);
                                    p.text(Font::ui(10.), (123., 9.), tr("置頂", "Top"), accent);
                                }
                                let x = if pinned { 154. } else { 118. };
                                let font = Font::ui(12.);
                                let mut caption = title;
                                if p.measure(font, title) > 489. - x {
                                    let max = 489. - x - p.measure(font, "…");
                                    let mut fit = 0;
                                    for (i, _) in title.char_indices().skip(1) {
                                        if p.measure(font, &title[..i]) > max {
                                            break;
                                        }
                                        fit = i;
                                    }
                                    caption = &title[..fit];
                                    p.text(
                                        font,
                                        (x + p.measure(font, caption), 7.),
                                        "…",
                                        if hot { accent } else { ink },
                                    );
                                }
                                p.text(font, (x, 7.), caption, if hot { accent } else { ink });
                            });
                            ui.tooltip(&row, title);
                            matched = true;
                            if click {
                                self.open_failed = !open(link);
                            }
                        }
                        if !matched {
                            ui.text(tr(
                                "目前沒有可顯示的公告。",
                                "No announcements are available.",
                            ))
                            .text_color(muted);
                        }
                    });
                    if changed {
                        ui.set_scroll_offset(&area, 0);
                        ui.request_repaint();
                    }
                    ui.column().w(498).h(32).children(|ui| {
                        ui.row().w(498).h(1).bg(border).children(|_| {});
                        ui.row().w(498).h(30).children(|ui| {
                            if self.open_failed {
                                ui.text(tr("無法開啟瀏覽器", "Could not open browser"));
                            }
                            ui.spacer();
                            if let Some(link) = feed["moreUrl"].as_str() {
                                let (click, _) = button(ui, 72., 30., "更多公告", |p| {
                                    p.text(
                                        Font::ui(12.),
                                        (10., 10.),
                                        tr("更多公告 ›", "More ›"),
                                        accent,
                                    );
                                });
                                if click {
                                    self.open_failed = !open(link);
                                }
                            }
                        });
                    });
                });
        });
    }

    fn carousel(&mut self, ui: &mut Ui<'_>) {
        let count = self.banners.len();
        if count == 0 {
            return;
        }
        let now = Instant::now();
        let mut hovered = false;
        let opacity = ui.animate_with(
            "banner-arrows",
            if self.hovered || self.focused { 1. } else { 0. },
            Motion::new(0.15),
        );
        let mut focused = false;
        let mut target = None;
        let current = self.banner;
        ui.stack()
            .w(498)
            .h(166)
            .rounded(10)
            .overflow_hidden()
            .bg(Color::hex(0x25211e))
            .children(|ui| {
                let mut draw = |idx: usize, dx: f32, alpha: f32| {
                    let bitmap = &self.banners[idx].1;
                    let (w, h) = bitmap.size();
                    let scale = (498. / w as f32).max(166. / h as f32);
                    let (w, h) = (w as f32 * scale, h as f32 * scale);
                    ui.row()
                        .w(498)
                        .h(166)
                        .opacity(alpha)
                        .translate(dx + (498. - w) / 2., (166. - h) / 2.)
                        .children(|ui| {
                            ui.image(bitmap).size(w, h);
                        });
                };
                if let Some((old, dir, start)) = self.slide {
                    let t = (start.elapsed().as_secs_f32() / 0.4).min(1.);
                    let k = Motion::new(0.4).ease_in_out().easing.at(t);
                    draw(old, -24. * dir * k, 1. - k);
                    draw(current, 24. * dir * (1. - k), k);
                    if t >= 1. {
                        self.slide = None
                    } else {
                        ui.request_repaint_after(Duration::from_secs_f64(1. / 30.));
                    }
                } else {
                    draw(current, 0., 1.);
                }
                let (click, response) = button(ui, 498., 166., "查看活動公告", |_| {});
                focused |= response.focused();
                hovered |= response.hovered();
                if click {
                    self.open_failed = !open(&self.banners[current].0);
                }
                if count == 1 {
                    return;
                }
                let white = Color::hex(0xffffff);
                for (left, label, step) in [(0, "上一則橫幅", -1), (478, "下一則橫幅", 1)]
                {
                    ui.row().pl(left).children(|ui| {
                        let (click, response) = button(ui, 20., 166., label, |p| {
                            p.rect(
                                Rect::new(0., 0., 20., 166.),
                                Color::hex(0).alpha(0.45 * opacity),
                            );
                            p.text(
                                Font::ui(22.),
                                (6., 68.),
                                if step < 0 { "‹" } else { "›" },
                                white.alpha(opacity),
                            );
                        });
                        focused |= response.focused();
                        hovered |= response.hovered();
                        if click {
                            target = Some(current as i32 + step);
                        }
                    });
                }
                ui.row()
                    .pl(498 - 28 - 8 - 16 * count as i32)
                    .pt(138)
                    .children(|ui| {
                        ui.row()
                            .px(4)
                            .py(2)
                            .rounded(10)
                            .bg(Color::hex(0).alpha(0.45))
                            .children(|ui| {
                                for i in 0..count {
                                    let (click, response) = button(
                                        ui,
                                        16.,
                                        16.,
                                        &format!("第 {} 則橫幅", i + 1),
                                        |p| {
                                            p.rounded(
                                                Rect::new(5.5, 5.5, 5., 5.),
                                                2.5,
                                                white.alpha(if i == current { 1. } else { 0.5 }),
                                            );
                                        },
                                    );
                                    focused |= response.focused();
                                    hovered |= response.hovered();
                                    if click {
                                        target = Some(i as i32);
                                    }
                                }
                            });
                    });
            });
        if self.focused != focused || self.hovered != hovered {
            self.hovered = hovered;
            self.focused = focused;
            ui.request_repaint();
        }
        if count < 2 {
            return;
        }
        let next = self.next_banner.get_or_insert(now + Duration::from_secs(5));
        if hovered || focused || !ui.window_focused() {
            *next = now + Duration::from_secs(5);
        } else if now >= *next {
            target.get_or_insert(current as i32 + 1);
        }
        if let Some(index) = target
            && self.slide.is_none()
        {
            let dest = index.rem_euclid(count as i32) as usize;
            if dest != current {
                self.slide = Some((current, if index < current as i32 { -1. } else { 1. }, now));
                self.banner = dest;
                ui.request_repaint();
            }
            *next = now + Duration::from_secs(5);
        }
        if !hovered && !focused && ui.window_focused() {
            ui.request_repaint_after(next.saturating_duration_since(now));
        }
    }
}

// Same order as theme::THEME_NAMES.
const PALETTES: [[u32; 10]; 4] = [
    [
        0x242426, 0xeee9e0, 0xb5afa5, 0xdfbf85, 0x323235, 0x46413a, 0x303032, 0x464448, 0x3b3325,
        0x716044,
    ],
    [
        0xf7f5f0, 0x393630, 0x6b6357, 0x785924, 0xebe7df, 0xfffdf9, 0xeeebe4, 0xdfd9ce, 0xf3ead7,
        0xc6ad7c,
    ],
    [
        0x0c1b30, 0xedf6ff, 0xaec4db, 0x91dfff, 0x182e48, 0x234863, 0x1b3854, 0x33516d, 0x153951,
        0x42799a,
    ],
    [
        0xfff2f5, 0x58333f, 0x865765, 0xa14460, 0xf3dbe3, 0xfffafd, 0xf9e4eb, 0xe3bdca, 0xf5dae3,
        0xc38a9c,
    ],
];

#[test]
fn ignores_untrusted_news_links() {
    assert!(!open("https://ffxiv.com.tw.example.org/news"));
    assert!(!open("file:///private/example"));
}

#[test]
fn carousel_controls_do_not_open_the_link() {
    struct View(News);
    impl cpui::App for View {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.0.show(ui, 0, false);
        }
    }
    let mut view = View(News {
        feed: Some(serde_json::json!({"items":[]})),
        ..News::default()
    });
    for _ in 0..3 {
        view.0.banners.push((
            "invalid".into(),
            Bitmap::from_rgba(3, 1, vec![255; 12]).unwrap(),
        ));
    }
    let mut ctx = cpui::Context::new(cpui::Theme::dark());
    let mut surface = cpui::Offscreen::new(910., 682., 1.).unwrap();
    ctx.frame(&mut surface, &mut view);
    for (at, index) in [((517., 145.), 1), ((40., 145.), 0), ((490., 210.), 2)] {
        view.0.slide = None;
        ctx.input.pointer = Some(at);
        ctx.frame(&mut surface, &mut view);
        ctx.input.pressed = true;
        ctx.input.released = true;
        ctx.frame(&mut surface, &mut view);
        assert_eq!(view.0.banner, index, "{at:?}");
        assert!(!view.0.open_failed);
        ctx.frame(&mut surface, &mut view);
    }
}
