mod graphics;

use anyhow::{Result, ensure};
use cpui::{Color, Font, Options, Rect, Ui, Window};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};

use xivthecalamity::{
    config,
    game::{
        benchmark::{self, BenchmarkRequest, Resolution},
        process,
    },
};

const LOCALES: &[(&str, &str)] = &[
    ("ja", "日本語"),
    ("en-us", "English (US)"),
    ("en-gb", "English (UK)"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("zh-cn", "簡體中文"),
    ("ko", "한국어"),
];
const MODES: &[(&str, &str)] = &[
    ("performance", "一般跑分"),
    ("characterCreator", "角色建立"),
];

#[derive(Default)]
pub(super) struct Benchmark {
    english: bool,
    path: String,
    loaded_path: PathBuf,
    options: Option<Value>,
    graphics: Value,
    locale: usize,
    mode: usize,
    appearance: u64,
    costume: u64,
    comparison: String,
    graphics_draft: Value,
    graphics_error: Option<String>,
    report_error: Option<String>,
    history: Option<Vec<Value>>,
    selected: Option<Value>,
    reference: String,
    result: Option<mpsc::Receiver<Result<Option<Value>>>>,
    message: Option<String>,
}

fn desktop(ui: &Ui<'_>, config: &Value) -> Option<Resolution> {
    let monitor = ui
        .monitors()
        .iter()
        .find(|monitor| monitor.primary)
        .copied()
        .or_else(|| ui.window_monitor())?;
    let factor = if cfg!(target_os = "macos") && config["wine"]["nativeResolution"] != true {
        1.
    } else {
        monitor.scale
    };
    Some(Resolution {
        width: (monitor.bounds.w * factor).round() as u32,
        height: (monitor.bounds.h * factor).round() as u32,
    })
}

fn execute(
    root: &Path,
    request: &BenchmarkRequest,
    cfg: &Value,
    screen: Option<Resolution>,
    creator: bool,
) -> Result<Option<Value>> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let http = reqwest::blocking::Client::builder()
            .user_agent("XIVTheCalamity")
            .connect_timeout(Duration::from_secs(20))
            .build()?;
        xivthecalamity::platform::environment::initialize(
            &http,
            root,
            cfg,
            &std::sync::atomic::AtomicBool::new(false),
            &mut |_, _| {},
        )?;
    }
    let id = process::launch_id();
    let mut run = benchmark::launch(request, root, cfg, &id, screen)?;
    loop {
        if let Some(code) = run.exit_code()? {
            ensure!(code == 0, "Benchmark 結束代碼 {code}");
            if creator {
                return Ok(None);
            }
            return run
                .result
                .take()
                .map(Some)
                .ok_or_else(|| anyhow::anyhow!("Benchmark 未產生成績"));
        }
        thread::sleep(Duration::from_millis(400));
    }
}

pub(super) fn run_window() -> Window {
    Window::named("benchmark")
}

pub(super) fn open(ui: &mut Ui) {
    ui.open_window(
        run_window(),
        Options::new("XIVTheCalamity · Benchmark")
            .size(520, 520)
            .resizable(false)
            .parent(Window::MAIN)
            .centered(),
    );
}

fn open_results(ui: &mut Ui) {
    ui.open_window(
        Window::named("benchmark-results"),
        Options::new("XIVTheCalamity · Benchmark")
            .size(1000, 720)
            .min_size(720, 480)
            .parent(Window::MAIN)
            .centered(),
    );
}

impl Benchmark {
    pub(super) fn busy(&self) -> bool {
        self.result.is_some()
    }

    pub(super) fn poll(&mut self, ui: &mut Ui) {
        if let Some(receiver) = &self.result {
            match receiver.try_recv() {
                Ok(result) => {
                    self.result = None;
                    match result {
                        Ok(Some(run)) => {
                            self.selected = Some(run);
                            self.history = None;
                            self.reference.clear();
                            self.report_error = None;
                            open_results(ui);
                            self.message = None
                        }
                        Ok(None) => {
                            self.options = benchmark::options(&self.loaded_path).ok();
                            self.message = Some(
                                tr(self.english, "已結束角色建立", "Character creation closed")
                                    .into(),
                            );
                        }
                        Err(error) => self.message = Some(error.to_string()),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.result = None;
                    self.message = Some(
                        tr(
                            self.english,
                            "Benchmark 作業中斷",
                            "Benchmark was interrupted",
                        )
                        .into(),
                    );
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.request_repaint_after(Duration::from_millis(250))
                }
            }
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        root: &Path,
        theme: usize,
        editable: bool,
        english: bool,
    ) {
        self.english = english;
        if self.history.is_none() {
            match benchmark::history::list(root) {
                Ok(history) => self.history = Some(history),
                Err(error) => {
                    self.history = Some(Vec::new());
                    self.message = Some(error.to_string());
                }
            }
        }
        let ink = ui.theme().foreground;
        ui.column()
            .fill()
            .p(22)
            .gap(12)
            .bg(super::notice::surface(theme))
            .text_color(ink)
            .children(|ui| {
                if ui.window() == Window::named("benchmark-results") {
                    self.results(ui);
                    return;
                }
                ui.heading(tr(english, "執行 Benchmark", "Run Benchmark"))
                    .text_size(18);
                ui.scroll().w_fill().h_fill().children(|ui| {
                    self.form(ui, root, editable);
                });
                if self.busy() {
                    ui.text(tr(english, "Benchmark 執行中…", "Benchmark Running…"));
                } else if let Some(message) = &self.message {
                    ui.text(message).w_fill().line_clamp(2);
                }
                ui.row().w_fill().gap(8).children(|ui| {
                    if ui
                        .button(tr(english, "歷史紀錄", "History"))
                        .outline()
                        .clicked()
                    {
                        self.history = None;
                        open_results(ui);
                    }
                    ui.spacer();
                    if ui
                        .button(tr(english, "取消", "Cancel"))
                        .outline()
                        .disabled(self.busy())
                        .clicked()
                    {
                        ui.request_close();
                    }
                    if ui
                        .button(tr(english, "執行", "Run"))
                        .primary()
                        .disabled(!editable || !self.valid())
                        .clicked()
                        && let Err(error) = self.start(ui, root)
                    {
                        self.message = Some(error.to_string());
                    }
                });
                self.graphics(ui, root, editable);
            });
    }

    fn valid(&self) -> bool {
        !self.path.trim().is_empty()
            && self.options.is_some()
            && self.loaded_path == Path::new(self.path.trim())
    }

    fn load(&mut self, ui: &Ui<'_>, root: &Path) -> Result<()> {
        let path = PathBuf::from(self.path.trim());
        let cfg = config::load(root, &config::active(root)?)?;
        let options = benchmark::options(&path)?;
        self.graphics = benchmark::graphics(&path, desktop(ui, &cfg), None)?;
        self.locale = LOCALES
            .iter()
            .position(|(locale, _)| options["locale"] == *locale)
            .unwrap_or(1);
        self.appearance = options["casting"]["slot"]
            .as_u64()
            .filter(|slot| {
                options["characters"]
                    .as_array()
                    .is_some_and(|characters| characters.iter().any(|item| item["slot"] == *slot))
            })
            .unwrap_or(0);
        self.costume = options["casting"]["costume"].as_u64().unwrap_or(0);
        self.loaded_path = path;
        self.options = Some(options);
        self.message = None;
        Ok(())
    }

    fn form(&mut self, ui: &mut Ui<'_>, root: &Path, editable: bool) {
        ui.column().w_fill().pr(8).gap(8).children(|ui| {
            let title = tr(self.english, "Benchmark 根目錄", "Benchmark Root Directory");
            ui.text(title);
            let (browse, mut load) = ui.row().w_fill().gap(8).children(|ui| {
                let input = ui
                    .text_input(&mut self.path)
                    .w_fill()
                    .aria_label(title)
                    .disabled(!editable)
                    .response();
                let browse = ui
                    .button(tr(self.english, "瀏覽", "Browse"))
                    .outline()
                    .disabled(!editable)
                    .clicked();
                (
                    browse,
                    (input.lost_focus() || input.submitted())
                        && !self.path.trim().is_empty()
                        && !self.valid(),
                )
            });
            if browse {
                let mut dialog = rfd::FileDialog::new().set_title(tr(
                    self.english,
                    "選擇 Benchmark 根目錄",
                    "Choose the Benchmark folder",
                ));
                if Path::new(&self.path).is_dir() {
                    dialog = dialog.set_directory(&self.path);
                }
                if let Some(path) = dialog.pick_folder() {
                    self.path = path.to_string_lossy().into_owned();
                    load = true;
                }
            }
            if load && let Err(error) = self.load(ui, root) {
                self.message = Some(error.to_string());
                self.options = None;
            }
            let valid = self.valid();
            let hint = ui.theme().foreground.alpha(0.65);
            ui.text(tr(
                self.english,
                "資料夾內須包含 ffxiv-evercold-bench.exe。",
                "The folder must contain ffxiv-evercold-bench.exe.",
            ))
            .text_size(11)
            .text_color(hint);
            let editable = editable && valid;
            ui.text(tr(self.english, "語言", "Language"));
            let locales: Vec<_> = LOCALES
                .iter()
                .enumerate()
                .map(|(index, (_, label))| (index, *label))
                .collect();
            ui.select(&mut self.locale, &locales)
                .w_fill()
                .disabled(!editable);
            ui.text(tr(self.english, "執行模式", "Run Mode"));
            ui.select(
                &mut self.mode,
                &[
                    (0, tr(self.english, MODES[0].1, "Performance Benchmark")),
                    (1, tr(self.english, MODES[1].1, "Character Creator")),
                ],
            )
            .w_fill()
            .disabled(!editable);
            ui.row().w_fill().items_center().gap(12).children(|ui| {
                let settings = &self.graphics["settings"];
                let (w, h) = if settings["SCREENMODE_DX11"] == 2 {
                    (
                        &self.graphics["desktopSize"]["width"],
                        &self.graphics["desktopSize"]["height"],
                    )
                } else {
                    (
                        &settings["SCREENWIDTH_DX11"],
                        &settings["SCREENHEIGHT_DX11"],
                    )
                };
                if valid && w.is_number() && h.is_number() {
                    ui.text(format!("{w} × {h}"));
                }
                ui.spacer();
                if ui
                    .button(tr(self.english, "圖形設定", "Graphics Settings"))
                    .outline()
                    .disabled(!editable)
                    .clicked()
                {
                    self.graphics_draft = self.graphics.clone();
                    self.graphics_error = None;
                    ui.open_dialog("benchmark-graphics");
                }
            });
            if self.mode == 0 {
                let mut characters = vec![(
                    0,
                    tr(self.english, "預設外觀", "Default Appearance").to_owned(),
                )];
                for item in self
                    .options
                    .as_ref()
                    .filter(|_| valid)
                    .and_then(|options| options["characters"].as_array())
                    .into_iter()
                    .flatten()
                {
                    if let Some(slot) = item["slot"].as_u64() {
                        characters.push((
                            slot,
                            format!(
                                "{} {slot} {}",
                                tr(self.english, "外觀存檔", "Appearance Slot"),
                                item["name"].as_str().unwrap_or("")
                            ),
                        ));
                    }
                }
                let costumes: Vec<_> = (0..COSTUMES.len())
                    .map(|i| {
                        (
                            i as u64,
                            if self.english {
                                COSTUMES_EN[i]
                            } else {
                                COSTUMES[i]
                            },
                        )
                    })
                    .collect();

                ui.text(tr(
                    self.english,
                    "跑分時比較曲線",
                    "Compare during benchmark",
                ));
                let mut choices = vec![
                    (
                        "best",
                        tr(
                            self.english,
                            "相同解析度的最高分",
                            "Best score at this resolution",
                        )
                        .to_owned(),
                    ),
                    ("last", tr(self.english, "上次測試", "Previous run").into()),
                    ("none", tr(self.english, "不比較", "No comparison").into()),
                ];
                for run in self
                    .history
                    .iter()
                    .flatten()
                    .filter(|run| run["fps"].as_array().is_some_and(|fps| !fps.is_empty()))
                {
                    if let Some(id) = run["id"].as_str() {
                        choices.push((id, summary(run, self.english)));
                    }
                }
                let mut chosen = if choices.iter().any(|(id, _)| *id == self.comparison) {
                    self.comparison.as_str()
                } else {
                    "best"
                };
                ui.select(&mut chosen, &choices)
                    .w_fill()
                    .disabled(!editable);
                self.comparison = chosen.to_owned();
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.column().w(cpui::Sizing::FILL).gap(6).children(|ui| {
                        ui.text(tr(self.english, "角色外觀", "Character Appearance"));
                        ui.select(&mut self.appearance, &characters)
                            .w_fill()
                            .disabled(!editable || characters.len() == 1);
                    });
                    ui.column().w(cpui::Sizing::FILL).gap(6).children(|ui| {
                        ui.text(tr(self.english, "服裝", "Costume"));
                        ui.select(&mut self.costume, &costumes)
                            .w_fill()
                            .disabled(!editable);
                    });
                });
            }
        });
    }

    fn start(&mut self, ui: &mut Ui<'_>, root: &Path) -> Result<()> {
        let cfg = config::load(root, &config::active(root)?)?;
        let screen = desktop(ui, &cfg);
        let creator = self.mode == 1;
        let request = serde_json::from_value::<BenchmarkRequest>(json!({
            "benchmarkPath":self.loaded_path,"mode":MODES[self.mode].0,"locale":LOCALES[self.locale].0,
            "costume":if creator{0}else{self.costume},
            "comparison":if self.comparison.is_empty(){"best"}else{&self.comparison},
            "appearanceSlot":(!creator&&self.appearance!=0).then_some(self.appearance),
        }))?;
        let root = root.to_owned();
        let (tx, rx) = mpsc::channel();
        let wake = ui.waker();
        thread::Builder::new().spawn(move || {
            let _ = tx.send(execute(&root, &request, &cfg, screen, creator));
            wake.wake();
        })?;
        self.result = Some(rx);
        self.message = None;
        ui.request_repaint();
        Ok(())
    }

    fn graphics(&mut self, ui: &mut Ui<'_>, root: &Path, editable: bool) {
        let english = self.english;
        ui.dialog("benchmark-graphics")
            .title(tr(english, "圖形設定", "Graphics Settings"))
            .children(|ui| {
                ui.scroll().w_fill().h(310).children(|ui| {
                    graphics::show(ui, &mut self.graphics_draft, editable, english);
                });
                if let Some(error) = &self.graphics_error {
                    ui.text(error).w_fill();
                }
                ui.row().w_fill().gap(8).children(|ui| {
                    if ui
                        .button(tr(english, "還原預設值", "Restore defaults"))
                        .outline()
                        .disabled(!editable)
                        .clicked()
                    {
                        self.graphics_draft["settings"] = self.graphics_draft["defaults"].clone();
                    }
                    ui.spacer();
                    if ui.button(tr(english, "取消", "Cancel")).outline().clicked() {
                        ui.close_dialog("benchmark-graphics");
                    }
                    if ui
                        .button(tr(english, "儲存", "Save"))
                        .primary()
                        .disabled(!editable || !self.valid())
                        .clicked()
                    {
                        let result = (|| {
                            let cfg = config::load(root, &config::active(root)?)?;
                            benchmark::graphics(
                                &self.loaded_path,
                                desktop(ui, &cfg),
                                Some(&self.graphics_draft["settings"]),
                            )
                        })();
                        match result {
                            Ok(data) => {
                                self.graphics = data;
                                self.message = Some(
                                    tr(english, "已儲存圖形設定", "Graphics settings saved").into(),
                                );
                                ui.close_dialog("benchmark-graphics");
                            }
                            Err(error) => self.graphics_error = Some(error.to_string()),
                        }
                    }
                });
            });
    }

    fn results(&mut self, ui: &mut Ui) {
        let en = self.english;
        let history = self.history.as_deref().unwrap_or_default();
        let mut refresh = false;
        if self.selected.is_none() {
            self.selected = history.first().cloned();
        }
        ui.row().w_fill().gap(12).items_center().children(|ui| {
            ui.heading(tr(en, "Benchmark 成績", "Benchmark Results"))
                .text_size(17);
            if let Some(run) = &self.selected {
                let mut runs: Vec<_> = history
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (i, summary(r, en)))
                    .collect();
                let mut index = history
                    .iter()
                    .position(|r| r["id"] == run["id"])
                    .unwrap_or_else(|| {
                        runs.insert(0, (history.len(), summary(run, en)));
                        history.len()
                    });
                if ui.select(&mut index, &runs).w_fill().changed() {
                    self.selected = history.get(index).cloned();
                    self.reference.clear();
                    self.report_error = None;
                }
            }
            if ui
                .button(tr(en, "重新載入歷史", "Refresh history"))
                .outline()
                .clicked()
            {
                refresh = true;
                ui.request_repaint();
            }
        });
        if let Some(run) = &self.selected {
            let mut references = vec![("", tr(en, "不比較", "No comparison").to_owned())];
            references.extend(
                self.history
                    .iter()
                    .flatten()
                    .filter(|other| {
                        other["id"] != run["id"]
                            && other["fps"].as_array().is_some_and(|fps| !fps.is_empty())
                    })
                    .filter_map(|other| Some((other["id"].as_str()?, summary(other, en)))),
            );
            if references.len() > 1 && run["fps"].as_array().is_some_and(|fps| !fps.is_empty()) {
                let mut id = self.reference.as_str();
                if !references.iter().any(|(key, _)| *key == id) {
                    id = "";
                }
                ui.row().w_fill().gap(12).items_center().children(|ui| {
                    ui.text(tr(en, "比較成績", "Compare results"));
                    ui.select(&mut id, &references).w_fill();
                });
                self.reference = id.to_owned();
            } else {
                self.reference.clear();
            }
        }
        let other = self
            .history
            .iter()
            .flatten()
            .find(|r| !self.reference.is_empty() && r["id"] == self.reference);
        ui.scroll().w_fill().h_fill().children(|ui| {
            ui.column().w_fill().pr(10).gap(14).children(|ui| {
                if let Some(run) = &self.selected {
                    result_body(ui, run, other, en);
                } else {
                    ui.text(tr(en, "尚無 Benchmark 成績", "No Benchmark results"));
                }
            });
        });
        ui.row().w_fill().items_center().gap(8).children(|ui| {
            if let Some(error) = &self.report_error {
                ui.text(error).w(cpui::Sizing::FILL);
            }
            ui.spacer();
            if let Some(run) = &self.selected
                && ui
                    .button(tr(en, "匯出報告", "Export Report"))
                    .outline()
                    .clicked()
            {
                self.report_error = save_report(run, en).err().map(|e| e.to_string());
            }
            if ui.button(tr(en, "關閉", "Close")).primary().clicked() {
                ui.close_window();
            }
        });
        if refresh {
            self.history = None;
        }
    }
}

fn result_body(ui: &mut Ui, run: &Value, other: Option<&Value>, en: bool) {
    let fps = samples(run, "fps");
    let compare = other.map_or_else(Vec::new, |r| samples(r, "fps"));
    let metrics = |run: &Value, values: &[f64]| {
        [
            run["score"].as_f64(),
            run["averageFps"].as_f64(),
            values.iter().copied().reduce(f64::min),
            values.iter().copied().reduce(f64::max),
        ]
    };
    let baseline = other.map(|r| metrics(r, &compare)).unwrap_or_default();
    let labels = [
        tr(en, "分數", "Score"),
        tr(en, "平均 FPS", "Average FPS"),
        tr(en, "最低取樣 FPS", "Minimum FPS"),
        tr(en, "最高取樣 FPS", "Maximum FPS"),
    ];
    ui.row().w_fill().gap(12).items_start().children(|ui| {
        for (i, value) in metrics(run, &fps).into_iter().enumerate() {
            let Some(value) = value else { continue };
            ui.column().w(cpui::Sizing::FILL).gap(4).children(|ui| {
                ui.text(labels[i]);
                let digits = if i == 1 { 2 } else { 0 };
                ui.heading(format!("{value:.digits$}")).text_size(24);
                if i == 0
                    && let Some((zh, en_label)) = run["rank"]
                        .as_u64()
                        .and_then(|v| v.checked_sub(1))
                        .and_then(|i| RANKS.get(i as usize))
                {
                    ui.text(tr(en, zh, en_label)).font_semibold();
                }
                if let Some(base) = baseline[i] {
                    ui.text(format!(
                        "{} {base:.digits$} ({:+.digits$})",
                        tr(en, "比較", "Ref."),
                        value - base
                    ))
                    .text_size(11);
                }
            });
        }
    });
    if run["saveFailed"] == true {
        ui.text(tr(
            en,
            "這次結果未能寫入歷史紀錄。",
            "This result could not be saved to history.",
        ));
    }
    if fps.len() > 1 {
        ui.row().gap(14).children(|ui| {
            ui.text(tr(en, "每秒影格數曲線", "FPS chart"))
                .font_semibold();
            ui.text(tr(en, "● 目前成績", "● Selected"))
                .text_color(Color::hex(0x38aed7));
            if other.is_some() {
                ui.text(tr(en, "● 比較成績", "● Reference"))
                    .text_color(Color::hex(0xd59540));
            }
        });
        let max = fps
            .iter()
            .chain(&compare)
            .copied()
            .fold(1., f64::max)
            .ceil() as f32;
        let last = fps.len().max(compare.len()) - 1;
        let (w, h) = ui.window_size();
        let width = w - 56.;
        let height = (h - 440.).clamp(165., 420.);
        ui.canvas(width, height)
            .aria_label(tr(en, "每秒影格數曲線", "FPS chart"))
            .paint(|p| {
                p.rect(Rect::new(0., 0., width, height), Color::hex(0x172439));
                let axis = Color::hex(0xffffff);
                let x = |i: usize| 44. + (width - 68.) * i as f32 / last as f32;
                let y = |v: f32| height - 24. - (height - 40.) * v / max;
                for i in 0..=4 {
                    let v = max * i as f32 / 4.;
                    p.line((x(0), y(v)), (x(last), y(v)), 1., axis.alpha(0.14));
                    p.text(
                        Font::ui(11.),
                        (6., y(v) - 7.),
                        format!("{v:.0}"),
                        axis.alpha(0.8),
                    );
                }
                let ticks = last.min(4);
                for i in 0..=ticks {
                    let n = last * i / ticks;
                    p.text(
                        Font::ui(11.),
                        (x(n) - 6., height - 18.),
                        format!("{}", n + 1),
                        axis.alpha(0.8),
                    );
                }
                for (curve, color) in [(&compare, 0xffc475), (&fps, 0x61d6ff)] {
                    let point = |i: usize| (x(i), y(curve[i] as f32));
                    for i in 1..curve.len() {
                        p.line(point(i - 1), point(i), 1.5, Color::hex(color));
                    }
                }
            });
    } else {
        ui.text(tr(
            en,
            "此成績沒有 FPS 曲線",
            "No FPS samples for this result",
        ));
    }
    let loads: Vec<_> = run["loadingMs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect();
    if !loads.is_empty() {
        ui.text(format!(
            "{} {:.3} s",
            tr(en, "總載入時間", "Total loading time"),
            loads.iter().sum::<f64>() / 1000.
        ))
        .font_semibold();
        for (row, chunk) in loads.chunks(5).enumerate() {
            ui.row().w_fill().gap(8).children(|ui| {
                for (i, ms) in chunk.iter().enumerate() {
                    ui.text(format!(
                        "{} {}  {:.3} s",
                        tr(en, "場景", "Scene"),
                        row * 5 + i + 1,
                        ms / 1000.
                    ))
                    .w(cpui::Sizing::FILL);
                }
            });
        }
    }
    ui.collapsible(tr(en, "詳細資訊", "Details"))
        .children(|ui| {
            for (record, heading) in [
                (Some(run), tr(en, "目前成績", "Selected")),
                (other, tr(en, "比較成績", "Reference")),
            ] {
                let Some(record) = record else { continue };
                ui.text(format!("{heading}  {}", summary(record, en)))
                    .font_semibold();
                for (heading, key) in [
                    (tr(en, "執行環境", "Environment"), "environment"),
                    (tr(en, "圖形設定", "Graphics"), "settings"),
                    (
                        tr(en, "程式回報設定", "Reported settings"),
                        "reportedSettings",
                    ),
                ] {
                    if let Some(fields) =
                        record[key].as_object().filter(|fields| !fields.is_empty())
                    {
                        ui.heading(heading);
                        for (key, value) in fields {
                            ui.text(format!(
                                "{}  {}",
                                graphics::localize(graphics::label(key), en),
                                value
                                    .as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| value.to_string())
                            ))
                            .w_fill();
                        }
                    }
                }
            }
        });
}

fn tr(english: bool, zh: &'static str, en: &'static str) -> &'static str {
    if english { en } else { zh }
}

fn samples(run: &Value, key: &str) -> Vec<f64> {
    run[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect()
}

fn save_report(run: &Value, english: bool) -> Result<()> {
    use anyhow::Context;
    let mut report = format!(
        "FINAL FANTASY XIV · Evercold Benchmark\n{}\n{} {}\n",
        summary(run, english),
        tr(english, "平均 FPS", "Average FPS"),
        run["averageFps"]
    );
    for (title, key) in [
        (
            tr(english, "場景載入時間（毫秒）", "Scene loading (ms)"),
            "loadingMs",
        ),
        (tr(english, "每秒影格數", "FPS samples"), "fps"),
    ] {
        report.push_str(&format!("\n{title}\n"));
        for (i, number) in samples(run, key).iter().enumerate() {
            report.push_str(&format!("{}\t{number}\n", i + 1));
        }
    }
    for (title, key) in [
        (tr(english, "圖形設定", "Graphics settings"), "settings"),
        (
            tr(english, "程式回報設定", "Reported settings"),
            "reportedSettings",
        ),
        (tr(english, "執行環境", "Environment"), "environment"),
    ] {
        if !run[key].is_null() {
            report.push_str(&format!(
                "\n{title}\n{}\n",
                serde_json::to_string_pretty(&run[key])?
            ));
        }
    }
    ensure!(report.len() <= 128 * 1024, "Benchmark 報告超出大小限制。");
    if let Some(path) = rfd::FileDialog::new()
        .set_file_name("evercold-benchmark.txt")
        .add_filter("Text", &["txt"])
        .save_file()
    {
        let mut staged =
            tempfile::NamedTempFile::new_in(path.parent().context("找不到報告儲存目錄。")?)?;
        staged.write_all(report.as_bytes())?;
        staged.as_file().sync_all()?;
        staged.persist(path)?;
    }
    Ok(())
}

fn summary(run: &Value, english: bool) -> String {
    format!(
        "{} · {} × {} · {} {}",
        run["localTime"].as_str().unwrap_or("").replace('T', " "),
        run["width"],
        run["height"],
        run["score"],
        tr(english, "分", "points")
    )
}

#[test]
fn history_summary_has_time_dimensions_and_score() {
    assert_eq!(
        summary(
            &json!({"localTime":"2026-12-29T12:00","width":1920,"height":1080,"score":5000}),
            false
        ),
        "2026-12-29 12:00 · 1920 × 1080 · 5000 分"
    );
}

const COSTUMES: [&str; 32] = [
    "預設服裝",
    "種族裝備",
    "鐮刀師裝備",
    "刺客裝備",
    "龍神裝",
    "鐵工裝",
    "亞歷山大裝",
    "貝希摩斯裝",
    "暴風精英裝",
    "毒蛇精英裝",
    "烈焰精英裝",
    "源氏裝",
    "奧米加裝",
    "地獄犬裝",
    "矮人裝",
    "伊甸裝",
    "萬魔殿裝",
    "大冠軍服飾",
    "傳承裝",
    "野薔薇裝",
    "月衛裝",
    "利克斯服飾",
    "斯特萊夫裝",
    "里昂哈特服飾",
    "坦塔羅斯服飾",
    "阿貝斯／大召喚士服飾",
    "戰爭克勞德服飾",
    "史諾／雷霆服飾",
    "沙利安神童西裝",
    "路西斯王子服飾",
    "梅提安服飾",
    "豬豬裝",
];

const COSTUMES_EN: [&str; 32] = [
    "Default costume",
    "Race-specific Gear",
    "Reaper Gear",
    "Assassin's Gear",
    "Dreadwyrm Gear",
    "Ironworks Gear",
    "Alexandrian Gear",
    "Behemoth Gear",
    "Storm Elite Gear",
    "Serpent Elite Gear",
    "Flame Elite Gear",
    "Genji Gear",
    "Omega Gear",
    "Hellhound Gear",
    "Dwarven Gear",
    "Eden Gear",
    "Pandæmonium Gear",
    "Grand Champion's Attire",
    "Legacy Gear",
    "Wild Rose Attire",
    "Moonward Attire",
    "Lix Attire",
    "Strife Attire",
    "Leonheart Attire",
    "Tantalus Attire",
    "Abes/High Summoner Attire",
    "War Cloud's Attire",
    "Snow's/Lightning's Attire",
    "Sharlayan Prodigy's Suit",
    "Lucian Prince's Attire",
    "Metian Attire",
    "Swine Suit",
];

const RANKS: [(&str, &str); 8] = [
    ("極度舒適", "Extremely High Performance"),
    ("非常舒適", "Very High Performance"),
    ("舒適", "High Performance"),
    ("相當舒適", "Fairly High Performance"),
    ("普通", "Standard Performance"),
    ("建議調整設定", "Slightly Low Performance"),
    ("有必要調整設定", "Low Performance"),
    ("難以執行", "Insufficient Performance"),
];

#[test]
fn independent_benchmark_windows() {
    struct Panel(Benchmark);
    impl cpui::App for Panel {
        fn ui(&mut self, ui: &mut Ui) {
            if ui.window() == Window::MAIN {
                open(ui);
            } else {
                self.0.show(ui, Path::new("/unused"), 2, true, false);
            }
        }
    }
    let mut app = Panel(Benchmark {
        history: Some(Vec::new()),
        ..Default::default()
    });
    let mut ctx = cpui::Context::new(super::palette(2));
    let mut target = cpui::Offscreen::new(520., 520., 1.).unwrap();
    let output = ctx.frame(&mut target, &mut app);
    let (id, options) = &output.open_windows[0];
    assert_eq!(*id, run_window());
    assert_eq!(options.parent, Some(Window::MAIN));
    assert!(options.centered);
    assert_eq!(options.size, (520., 520.));
    ctx.set_windows(*id, &[Window::MAIN, *id]);
    ctx.frame(&mut target, &mut app);
    let tree = ctx.accessibility();
    let button = |text: &str| {
        tree.nodes
            .iter()
            .find(|(_, n)| n.label() == Some(text) && n.role() == cpui::accesskit::Role::Button)
            .unwrap()
            .1
            .bounds()
            .unwrap()
    };
    let history = button("歷史紀錄");
    assert_eq!(history.y0, button("取消").y0);
    assert_eq!(history.y0, button("執行").y0);
    assert!(button("執行").x1 <= 520. && history.y1 <= 520.);
    ctx.input.pointer = Some(((history.x0 + 5.) as f32, (history.y0 + 5.) as f32));
    ctx.input.pressed = true;
    ctx.input.released = true;
    let out = ctx.frame(&mut target, &mut app);
    assert_eq!(out.open_windows[0].1.size, (1000., 720.));
    let results = Window::named("benchmark-results");
    app.0.history = Some(vec![
        json!({"id":"sample","score":12400,"averageFps":81.5,"fps":[44,81,65,92,87],"rank":2,"width":1920,"height":1080,"loadingMs":[1100,920,2280,3400,830],"localTime":"2026-12-29T12:00:00"}),
    ]);
    ctx.set_windows(results, &[Window::MAIN, *id, results]);
    let mut report = cpui::Offscreen::new(720., 480., 1.).unwrap();
    ctx.frame(&mut report, &mut app);
    assert!(
        ctx.accessibility()
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("匯出報告"))
    );
}
