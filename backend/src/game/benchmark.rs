pub mod history;

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::{ErrorKind, Read, Write},
    ops::{Range, RangeInclusive},
    path::{Path, PathBuf},
    process::Child,
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::launch::{direct_command, spawn_logged, user_path_arg};
use crate::platform;

const LAUNCHER: &str = "ffxiv-evercold-bench.exe";
const NATIVE_ENGINE: &str = "game/ffxiv_dx11.exe";
const USER_DIRECTORY: &str = "FINAL FANTASY XIV - A Realm Reborn (Benchmark)";
const SETTINGS_FILE: &str = "ffxivbenchmarklauncher.ini";
const MAX_APPEARANCE_SLOT: u8 = 40;
const COSTUME_COUNT: u8 = 32;
const SCREEN_MODE: &str = "SCREENMODE_DX11";
const SCREEN_WIDTH: &str = "SCREENWIDTH_DX11";
const SCREEN_HEIGHT: &str = "SCREENHEIGHT_DX11";
const BORDERLESS: u32 = 2;

// INI key, accepted values, and default. Quality settings also use these keys as SYS arguments.
type GraphicsField = (&'static str, RangeInclusive<u32>, u32);
const DISPLAY_FIELDS: &[GraphicsField] = &[
    (SCREEN_MODE, 0..=2, 0),
    (SCREEN_WIDTH, 640..=16384, 1920),
    (SCREEN_HEIGHT, 480..=16384, 1080),
];
const UPSCALING: &str = "GraphicsRezoUpscaleType";
// Values follow Evercold’s Settings and GraphicsSettings.Presets tables.
const QUALITY_FIELDS: &[(&str, RangeInclusive<u32>, [u32; 5])] = &[
    ("DynamicRezoType", 0..=1, [0, 1, 1, 1, 1]),
    ("DynamicRezoThreshold", 0..=2, [2, 2, 2, 2, 2]),
    ("GraphicsRezoScale", 50..=100, [100, 100, 100, 100, 100]),
    (UPSCALING, 0..=1, [0, 0, 0, 0, 0]),
    ("LodType_DX11", 0..=1, [0, 0, 1, 1, 1]),
    ("GrassEnableDynamicInterference", 0..=1, [1, 1, 1, 0, 0]),
    ("ReflectionType_DX11", 0..=3, [3, 3, 0, 0, 0]),
    ("AntiAliasing_DX11", 0..=3, [3, 3, 1, 1, 0]),
    ("TranslucentQuality_DX11", 0..=1, [1, 1, 0, 0, 0]),
    ("GrassQuality_DX11", 0..=3, [3, 3, 2, 1, 1]),
    ("CloudQuality", 0..=2, [2, 1, 0, 0, 0]),
    ("ParallaxOcclusion_DX11", 0..=1, [1, 1, 1, 0, 0]),
    ("Tessellation_DX11", 0..=1, [1, 1, 1, 0, 0]),
    ("GlareRepresentation_DX11", 0..=1, [1, 1, 0, 0, 0]),
    ("ShadowVisibilityTypeSelf_DX11", 0..=1, [1, 1, 1, 1, 1]),
    ("ShadowVisibilityTypeOther_DX11", 0..=1, [1, 1, 1, 0, 0]),
    ("ShadowLOD_DX11", 0..=1, [0, 1, 1, 1, 1]),
    ("ShadowBgLOD", 0..=1, [0, 0, 0, 1, 1]),
    ("ShadowTextureSizeType_DX11", 0..=2, [2, 2, 1, 1, 1]),
    ("ShadowCascadeCountType_DX11", 0..=2, [2, 2, 2, 1, 1]),
    ("ShadowSoftShadowType_DX11", 0..=2, [2, 1, 1, 0, 0]),
    ("ShadowLightValidType", 0..=2, [2, 1, 1, 0, 0]),
    ("TextureRezoType", 0..=1, [1, 1, 1, 0, 0]),
    ("TextureAnisotropicQuality_DX11", 0..=2, [2, 1, 0, 0, 0]),
    ("PhysicsTypeSelf_DX11", 0..=2, [2, 2, 2, 2, 2]),
    ("PhysicsTypeOther_DX11", 0..=2, [2, 2, 2, 1, 0]),
    ("Vignetting_DX11", 0..=1, [1, 1, 1, 0, 0]),
    ("RadialBlur_DX11", 0..=1, [1, 1, 1, 1, 1]),
    ("SSAO_DX11", 0..=6, [6, 5, 5, 3, 3]),
    ("Glare_DX11", 1..=2, [2, 2, 2, 2, 2]),
    ("DistortionWater_DX11", 0..=2, [2, 2, 2, 2, 2]),
    ("DepthOfField_DX11", 0..=1, [1, 1, 1, 1, 1]),
];

type GraphicsSettings = BTreeMap<&'static str, u32>;

#[derive(Clone, Copy, Serialize)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Mode {
    Performance,
    CharacterCreator,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Locale {
    Ja,
    #[default]
    EnUs,
    EnGb,
    De,
    Fr,
    ZhCn,
    Ko,
}

impl Locale {
    fn codes(self) -> (u32, u32) {
        match self {
            Self::Ja => (0, 1),
            Self::EnUs => (1, 2),
            Self::EnGb => (1, 3),
            Self::De => (2, 3),
            Self::Fr => (3, 3),
            Self::ZhCn => (4, 4),
            Self::Ko => (6, 5),
        }
    }

    fn from_ini(lines: &[String]) -> Self {
        let environment = section(lines, "EVN");
        let language = ini_number(environment, "LANGUAGE");
        let region = ini_number(environment, "REGION");
        [
            Self::Ja,
            Self::EnUs,
            Self::EnGb,
            Self::De,
            Self::Fr,
            Self::ZhCn,
            Self::Ko,
        ]
        .into_iter()
        .find(|locale| {
            let (code, area) = locale.codes();
            language == Some(code) && region == Some(area)
        })
        .unwrap_or_default()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkRequest {
    benchmark_path: PathBuf,
    #[serde(default)]
    locale: Locale,
    mode: Mode,
    comparison: Option<String>,
    appearance_slot: Option<u8>,
    costume: u8,
}

fn validate_benchmark_path(benchmark: &Path) -> Result<()> {
    ensure!(benchmark.is_absolute(), "測試程式執行目錄必須是絕對路徑。");
    ensure!(
        benchmark.join(LAUNCHER).is_file(),
        "測試程式執行目錄中找不到 {LAUNCHER}。"
    );
    ensure!(
        benchmark.join(NATIVE_ENGINE).is_file(),
        "測試程式執行目錄中找不到 {NATIVE_ENGINE}。"
    );
    Ok(())
}

fn appearance_files(user: &Path) -> Result<BTreeMap<u8, PathBuf>> {
    let entries = match fs::read_dir(user) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error).context("無法讀取測試資料保存目錄。"),
    };
    let mut slots = BTreeMap::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_ascii_uppercase();
        if let Some(slot) = name
            .strip_prefix("FFXIV_CHARA_BENCH")
            .and_then(|name| name.strip_suffix(".DAT"))
            && slot.len() == 2
            && let Ok(slot) = slot.parse::<u8>()
            && (1..=MAX_APPEARANCE_SLOT).contains(&slot)
            && entry.path().is_file()
        {
            slots.entry(slot).or_insert_with(|| entry.path());
        }
    }
    Ok(slots)
}

fn appearance_name(path: &Path) -> Option<String> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(244)
        .read_to_end(&mut bytes)
        .ok()?;
    let version = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?);
    let (offset, size) = match version {
        8 => (0x30, 212),
        9 => (0x50, 244),
        _ => return None,
    };
    let comment = bytes.get(offset..size)?.split(|&byte| byte == 0).next()?;
    let name = std::str::from_utf8(comment).ok()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

pub fn options(benchmark: &Path) -> Result<Value> {
    validate_benchmark_path(benchmark)?;
    let characters: Vec<_> = appearance_files(&benchmark.join(USER_DIRECTORY))?
        .into_iter()
        .map(|(slot, path)| match appearance_name(&path) {
            Some(name) => json!({ "slot": slot, "name": name }),
            None => json!({ "slot": slot }),
        })
        .collect();
    let costumes: Vec<_> = (0..COSTUME_COUNT).map(|id| json!({ "id": id })).collect();
    let lines = read_ini(&benchmark.join(SETTINGS_FILE))?;
    let casting = section(&lines, "CASTING");
    Ok(json!({
        "characters": characters,
        "costumes": costumes,
        "locale": Locale::from_ini(&lines),
        "casting": {
            "slot": ini_number(casting, "CASTING_SAVEDATAINDEX").filter(|&slot| slot <= u32::from(MAX_APPEARANCE_SLOT)),
            "costume": ini_number(casting, "CASTING_EQUIPMENT").filter(|&costume| costume < u32::from(COSTUME_COUNT)),
        },
    }))
}

pub fn graphics(
    benchmark: &Path,
    desktop_size: Option<Resolution>,
    edits: Option<&Value>,
) -> Result<Value> {
    validate_benchmark_path(benchmark)?;
    let path = benchmark.join(SETTINGS_FILE);
    let mut lines = read_ini(&path)?;
    let current = read_graphics(&lines);
    let settings = if let Some(edits) = edits {
        let input = edits.as_object().context("Benchmark 圖形設定格式無效。")?;
        ensure!(
            input.len() == graphics_fields().count(),
            "Benchmark 圖形設定欄位不完整。"
        );
        let mut settings = GraphicsSettings::new();
        for (key, range, _) in graphics_fields() {
            let value = input
                .get(key)
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| range.contains(value))
                .with_context(|| format!("Benchmark 圖形設定的 {key} 數值無效。"))?;
            settings.insert(key, value);
        }
        update_section(
            &mut lines,
            "EVN",
            settings.iter().map(|(&key, &value)| (key, value)),
        );
        let saved_preset = ini_number(section(&lines, "EVN"), "SPEC_DX11");
        let preserve_external_preset = matches!(saved_preset, Some(5..=7 | 9))
            && QUALITY_FIELDS
                .iter()
                .all(|(key, _, _)| *key == UPSCALING || settings[key] == current[key]);
        if !preserve_external_preset {
            update_section(&mut lines, "EVN", [("SPEC_DX11", preset_id(&settings))]);
        }
        write_ini(&path, &lines)?;
        settings
    } else {
        current
    };
    let defaults: GraphicsSettings = graphics_fields()
        .map(|(key, _, default)| (key, default))
        .collect();
    let presets: Vec<GraphicsSettings> = (0..5)
        .map(|index| {
            QUALITY_FIELDS
                .iter()
                .map(|(key, _, values)| (*key, values[index]))
                .collect()
        })
        .collect();
    Ok(
        json!({ "settings": settings, "defaults": defaults, "presets": presets, "desktopSize": desktop_size }),
    )
}

struct PendingScore {
    ini: PathBuf,
    root: PathBuf,
    previous: Option<[u32; 6]>,
    comparison: Vec<String>,
    id: String,
    settings: GraphicsSettings,
    environment: Value,
}

impl PendingScore {
    fn finish(self) -> Option<Value> {
        let lines = read_ini(&self.ini).ok()?;
        let mut result = new_score(&lines, self.previous)?;
        // A score without a rewritten GHOST section must not inherit the comparison curve.
        if section(&lines, "GHOST") == self.comparison {
            result["fps"] = json!([]);
        }
        result["id"] = json!(self.id);
        result["settings"] = json!(self.settings);
        // Keep the engine's numeric settings separately from the requested launch arguments.
        let reported: BTreeMap<_, _> = section(&lines, "SCORE")
            .iter()
            .filter_map(|line| line.split_once('='))
            .filter_map(|(key, value)| {
                Some((
                    key.trim().strip_prefix("SCORE_")?,
                    value.trim().parse::<u32>().ok()?,
                ))
            })
            .filter(|(key, _)| key.len() <= 64 && !key.starts_with("TIME"))
            .take(128)
            .collect();
        result["reportedSettings"] = json!(reported);
        result["environment"] = self.environment;
        if history::save(&self.root, self.ini.parent()?, &result).is_err() {
            result["saveFailed"] = json!(true);
        }
        Some(result)
    }
}

fn run_environment(root: &Path, config: &Value) -> Value {
    let mut env = json!({
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "launcher": env!("CARGO_PKG_VERSION"),
    });
    if cfg!(target_os = "macos") {
        let wine = &config["wine"];
        let version = fs::read_to_string(root.join("wineprefix/.wine-version")).unwrap_or_default();
        let build = version.trim().trim_end_matches(".tar.xz");
        env["wine"] = json!(build);
        // Package versions are pinned by the ffxiv-wine release's NOTICE.md.
        env["graphics"] = json!(match build {
            "ffxiv-wine-12.0-rc3-ARM64EC-v2026.12.27-1"
            | "ffxiv-wine-12.0-rc3-x86_64-v2026.12.27-1"
            | "ffxiv-wine-12.0-rc3-ARM64EC-v2026.12.27"
            | "ffxiv-wine-12.0-rc3-x86_64-v2026.12.27"
            | "ffxiv-wine-11.23-ARM64EC-v2026.12.12"
            | "ffxiv-wine-11.23-x86_64-v2026.12.12" => "DXMT 0.81",
            _ => "DXMT",
        });
        env["metalFxSpatialEnabled"] =
            json!(wine["metalFxSpatialEnabled"].as_bool().unwrap_or(false));
        env["metalFxSpatialFactor"] = json!(wine["metalFxSpatialFactor"].as_f64().unwrap_or(2.0));
        env["maxFramerate"] = json!(wine["maxFramerate"].as_i64().unwrap_or(60));
        for key in ["nativeResolution", "metal3PerformanceOverlay"] {
            env[key] = json!(wine[key].as_bool().unwrap_or(false));
        }
    } else if cfg!(target_os = "linux") {
        let proton = &config["protonGe"];
        if let Ok(version) = fs::read_to_string(root.join("proton/version.txt")) {
            env["proton"] = json!(version.trim());
        }
        env["graphics"] = json!("DXVK");
        env["maxFramerate"] = json!(proton["maxFramerate"].as_i64().unwrap_or(0));
        env["dxvkHudEnabled"] = json!(proton["dxvkHudEnabled"].as_bool().unwrap_or(false));
    } else {
        env["graphics"] = json!("Direct3D 11");
    }
    env
}

pub struct BenchmarkRun {
    pub child: Child,
    pending: Option<Box<PendingScore>>,
    pub result: Option<Value>,
}

impl BenchmarkRun {
    pub fn exit_code(&mut self) -> std::io::Result<Option<i32>> {
        let Some(status) = self.child.try_wait()? else {
            return Ok(None);
        };
        // Capture the result on first exit observation, before another run can replace it.
        if let Some(pending) = self.pending.take()
            && status.success()
        {
            self.result = pending.finish();
        }
        Ok(Some(status.code().unwrap_or(-1)))
    }
}

fn score_time(score: &[String]) -> Option<[u32; 6]> {
    Some([
        ini_number(score, "SCORE_TIMEYEAR")?,
        ini_number(score, "SCORE_TIMEMONTH")?,
        ini_number(score, "SCORE_TIMEDAY")?,
        ini_number(score, "SCORE_TIMEHOUR")?,
        ini_number(score, "SCORE_TIMEMINUTE")?,
        ini_number(score, "SCORE_TIMESECOND")?,
    ])
}

fn samples(ghost: &[String], count: &str, prefix: &str) -> Vec<u32> {
    let Some(n) = ini_number(ghost, count).filter(|&n| n <= 512) else {
        return Vec::new();
    };
    (0..n)
        .map(|i| ini_number(ghost, &format!("{prefix}{i}")).filter(|&v| v <= i32::MAX as u32))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

fn score_rank(score: u32) -> usize {
    1 + [15000, 11000, 8000, 6000, 4000, 2000, 1000]
        .iter()
        .take_while(|&&threshold| score < threshold)
        .count()
}

fn new_score(lines: &[String], previous: Option<[u32; 6]>) -> Option<Value> {
    let score = section(lines, "SCORE");
    let time = score_time(score)?;
    if Some(time) == previous
        || time[0] == 0
        || ini_number(section(lines, "STATUS"), "STATUS_CANCEL") == Some(1)
    {
        return None;
    }
    let fps = ini_value(score, "SCORE_FPSAVERAGE")?.parse::<f64>().ok()?;
    if !fps.is_finite() || fps <= 0.0 {
        return None;
    }
    let points = ini_number(score, "SCORE").filter(|&n| n > 0 && n <= i32::MAX as u32)?;
    let [year, month, day, hour, minute, second] = time;
    if year > 9999
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let ghost = section(lines, "GHOST");
    let preset = ini_number(score, "SCORE_SPEC")
        .filter(|&v| v <= 9)
        .unwrap_or_else(|| preset_id(&read_graphics(lines)));
    Some(json!({
        "localTime": format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"),
        "score": points,
        "rank": score_rank(points),
        "preset": preset,
        "fps": samples(ghost, "KEYS_COUNT", "K"),
        "loadingMs": samples(ghost, "LOADING_TIMES_COUNT", "T"),
        "averageFps": fps,
        "width": ini_number(score, "SCORE_SCREENWIDTH").filter(|&n| n > 0)?,
        "height": ini_number(score, "SCORE_SCREENHEIGHT").filter(|&n| n > 0)?,
    }))
}

pub fn launch(
    request: &BenchmarkRequest,
    data_dir: &Path,
    config: &Value,
    launch_id: &str,
    desktop_size: Option<Resolution>,
) -> Result<BenchmarkRun> {
    validate_benchmark_path(&request.benchmark_path)?;
    let benchmark = platform::effective_path(&request.benchmark_path, config)?;
    let user = benchmark.join(USER_DIRECTORY);
    ensure!(
        request.costume < COSTUME_COUNT,
        "無效的 Benchmark 服裝選項。"
    );
    if matches!(request.mode, Mode::Performance)
        && let Some(slot) = request.appearance_slot
    {
        ensure!(
            appearance_files(&user)?.contains_key(&slot),
            "找不到選取的角色外觀。"
        );
    }

    let root = data_dir;
    let data_dir = platform::effective_path(data_dir, config)?;
    let exe = benchmark.join(NATIVE_ENGINE);
    let ini = benchmark.join(SETTINGS_FILE);
    let mut lines = read_ini(&ini)?;
    let settings = read_graphics(&lines);
    let size = display_resolution(&settings, desktop_size);
    let args = request.arguments(&user, &settings, size)?;
    let mut command = direct_command(&data_dir, config, &exe, args)?;
    command.current_dir(benchmark.join("game"));
    fs::create_dir_all(&user).context("無法建立測試資料保存目錄。")?;
    request.prepare_ini(&mut lines, &settings);
    let pending = if matches!(request.mode, Mode::Performance) {
        let resolution = size.unwrap_or(Resolution {
            width: settings[SCREEN_WIDTH],
            height: settings[SCREEN_HEIGHT],
        });
        history::prepare(
            root,
            &benchmark,
            &mut lines,
            request.comparison.as_deref().unwrap_or("best"),
            resolution.width,
            resolution.height,
        )?;
        Some(Box::new(PendingScore {
            ini: ini.clone(),
            root: root.to_owned(),
            previous: score_time(section(&lines, "SCORE")),
            comparison: section(&lines, "GHOST").to_vec(),
            id: launch_id.to_owned(),
            settings,
            environment: run_environment(root, config),
        }))
    } else {
        None
    };
    write_ini(&ini, &lines)?;
    let child = spawn_logged(&mut command, &data_dir, launch_id, "benchmark.log")
        .context("無法啟動 Benchmark。")?;
    Ok(BenchmarkRun {
        child,
        pending,
        result: None,
    })
}

fn display_resolution(
    settings: &GraphicsSettings,
    desktop: Option<Resolution>,
) -> Option<Resolution> {
    if settings[SCREEN_MODE] == BORDERLESS {
        desktop
    } else {
        Some(Resolution {
            width: settings[SCREEN_WIDTH],
            height: settings[SCREEN_HEIGHT],
        })
    }
}

impl BenchmarkRequest {
    fn arguments(
        &self,
        user: &Path,
        settings: &GraphicsSettings,
        size: Option<Resolution>,
    ) -> Result<Vec<OsString>> {
        let (language, region) = self.locale.codes();
        let mut args = vec![
            user_path_arg(user, !cfg!(windows))?,
            format!("SYS.Language={language}"),
            format!("SYS.Region={region}"),
            "SYS.UiAssetType=1".to_owned(),
            format!(
                "SYS.Fps={}",
                u8::from(matches!(self.mode, Mode::CharacterCreator))
            ),
            format!("SYS.ScreenMode={}", settings[SCREEN_MODE]),
        ];
        if let Some(Resolution { width, height }) = size {
            args.extend([
                format!("SYS.ScreenWidth={width}"),
                format!("SYS.ScreenHeight={height}"),
                format!("SYS.FullScreenWidth={width}"),
                format!("SYS.FullScreenHeight={height}"),
            ]);
        }
        if matches!(self.mode, Mode::CharacterCreator) {
            args.push("Bench.CharacterCreation=1".to_owned());
        }
        args.extend(
            QUALITY_FIELDS
                .iter()
                .map(|(key, _, _)| format!("SYS.{key}={}", settings[key])),
        );
        Ok(args.into_iter().map(OsString::from).collect())
    }

    fn prepare_ini(&self, lines: &mut Vec<String>, settings: &GraphicsSettings) {
        // The borderless desktop size is applied by the process arguments.
        let (language, region) = self.locale.codes();
        let environment = settings
            .iter()
            .map(|(&key, &value)| (key, value))
            .chain([("LANGUAGE", language), ("REGION", region)]);
        update_section(lines, "EVN", environment);
        if ini_number(section(lines, "EVN"), "SPEC_DX11").is_none() {
            update_section(lines, "EVN", [("SPEC_DX11", preset_id(settings))]);
        }
        if matches!(self.mode, Mode::Performance) {
            update_section(
                lines,
                "CASTING",
                [
                    (
                        "CASTING_SAVEDATAINDEX",
                        self.appearance_slot.unwrap_or_default().into(),
                    ),
                    ("CASTING_EQUIPMENT", self.costume.into()),
                ],
            );
        }
    }
}

fn read_ini(path: &Path) -> Result<Vec<String>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => ensure!(metadata.is_file(), "Benchmark 設定檔必須是一般檔案。"),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).context("無法讀取 Benchmark 設定檔。"),
    }
    let contents = fs::read_to_string(path).context("無法讀取 Benchmark 設定檔。")?;
    Ok(contents.lines().map(str::to_owned).collect())
}

fn write_ini(path: &Path, lines: &[String]) -> Result<()> {
    let mut staged =
        tempfile::NamedTempFile::new_in(path.parent().context("找不到 Benchmark 目錄。")?)?;
    for line in lines {
        write!(staged, "{line}\r\n")?;
    }
    staged.as_file().sync_all()?;
    staged
        .persist(path)
        .context("無法儲存 Benchmark 設定檔。")?;
    Ok(())
}

fn graphics_fields() -> impl Iterator<Item = (&'static str, &'static RangeInclusive<u32>, u32)> {
    DISPLAY_FIELDS
        .iter()
        .map(|(key, range, default)| (*key, range, *default))
        .chain(
            QUALITY_FIELDS
                .iter()
                .map(|(key, range, values)| (*key, range, values[1])),
        )
}

fn preset_id(settings: &GraphicsSettings) -> u32 {
    (0..5)
        .find(|&index| {
            QUALITY_FIELDS
                .iter()
                .all(|(key, _, values)| *key == UPSCALING || settings[key] == values[index])
        })
        .map_or(8, |index| index as u32)
}

fn read_graphics(lines: &[String]) -> GraphicsSettings {
    let values = section(lines, "EVN");
    graphics_fields()
        .map(|(key, range, default)| {
            let value = ini_number(values, key)
                .filter(|v| range.contains(v))
                .unwrap_or(default);
            (key, value)
        })
        .collect()
}

fn ini_number(section: &[String], key: &str) -> Option<u32> {
    ini_value(section, key)?.parse().ok()
}

fn ini_value<'a>(section: &'a [String], key: &str) -> Option<&'a str> {
    section
        .iter()
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case(key))
        .map(|(_, value)| value.trim())
}

fn section<'a>(lines: &'a [String], name: &str) -> &'a [String] {
    section_range(lines, name).map_or(&[], |range| &lines[range])
}

fn section_range(lines: &[String], section: &str) -> Option<Range<usize>> {
    let heading = format!("[{section}]");
    let start = lines.iter().position(|line| {
        line.trim_start_matches('\u{feff}')
            .trim()
            .eq_ignore_ascii_case(&heading)
    })? + 1;
    let end = lines[start..]
        .iter()
        .position(|line| line.trim().starts_with('['))
        .map_or(lines.len(), |offset| start + offset);
    Some(start..end)
}

fn update_section(
    lines: &mut Vec<String>,
    section: &str,
    settings: impl IntoIterator<Item = (&'static str, u32)>,
) {
    let (start, mut end) = match section_range(lines, section) {
        Some(range) => (range.start, range.end),
        None => {
            if lines.last().is_some_and(|line| !line.is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            (lines.len(), lines.len())
        }
    };
    for (key, value) in settings {
        let entry = format!("{key}={value}");
        if let Some(line) = lines[start..end].iter_mut().find(|line| {
            line.split_once('=')
                .is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case(key))
        }) {
            *line = entry;
        } else {
            lines.insert(end, entry);
            end += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_presets_match_with_either_upscaler() {
        for index in 0..5 {
            let mut settings: GraphicsSettings = QUALITY_FIELDS
                .iter()
                .map(|(key, _, values)| (*key, values[index]))
                .collect();
            settings.insert(UPSCALING, 1);
            assert_eq!(preset_id(&settings), index as u32);
            settings.insert("GraphicsRezoScale", 75);
            assert_eq!(preset_id(&settings), 8);
        }
    }

    #[test]
    fn only_reports_fresh_completed_scores() {
        let ini = "[SCORE]\nSCORE=11549\nSCORE_TIMEYEAR=2026\nSCORE_TIMEMONTH=12\nSCORE_TIMEDAY=14\nSCORE_TIMEHOUR=13\nSCORE_TIMEMINUTE=39\nSCORE_TIMESECOND=32\nSCORE_SCREENWIDTH=1600\nSCORE_SCREENHEIGHT=900\nSCORE_FPSAVERAGE=65.876709\n[STATUS]\nSTATUS_CANCEL=0";
        let parse = |text: &str| text.lines().map(str::to_owned).collect::<Vec<_>>();
        let lines = parse(ini);
        let previous = score_time(section(&lines, "SCORE"));
        assert_eq!(
            new_score(&lines, None),
            Some(json!({
                "localTime":"2026-12-14T13:39:32","rank":2,"preset":1,"fps":[],"loadingMs":[],
                "score": 11549, "averageFps": 65.876709, "width": 1600, "height": 900
            }))
        );
        for (rank, threshold) in [15000, 11000, 8000, 6000, 4000, 2000, 1000]
            .into_iter()
            .enumerate()
        {
            assert_eq!(score_rank(threshold), rank + 1);
            assert_eq!(score_rank(threshold - 1), rank + 2);
        }
        let full = parse(&format!(
            "{ini}\n[GHOST]\nKEYS_COUNT=2\nK0=74\nK1=86\nK2=90\nLOADING_TIMES_COUNT=1\nT0=1804"
        ));
        let result = new_score(&full, None).unwrap();
        assert_eq!(result["fps"], json!([74, 86]));
        assert_eq!(result["loadingMs"], json!([1804]));
        let temp = tempfile::tempdir().unwrap();
        let ini_path = temp.path().join(SETTINGS_FILE);
        write_ini(&ini_path, &full).unwrap();
        let run = PendingScore {
            ini: ini_path,
            root: temp.path().to_owned(),
            previous: None,
            comparison: Vec::new(),
            id: "1-123".to_owned(),
            settings: read_graphics(&full),
            environment: run_environment(temp.path(), &json!({})),
        };
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(child.wait().unwrap().success());
        let mut completed = BenchmarkRun {
            child,
            pending: Some(Box::new(run)),
            result: None,
        };
        // The exit handler and the status poll may both observe the same exit.
        assert_eq!(completed.exit_code().unwrap(), Some(0));
        assert_eq!(completed.exit_code().unwrap(), Some(0));
        let saved = completed.result.unwrap();
        assert_eq!(saved.get("saveFailed"), None);
        assert_eq!(history::list(temp.path()).unwrap(), vec![saved]);
        assert!(temp.path().join("data/s20261214133932.dat").exists());
        assert!(new_score(&lines, previous).is_none());
        assert!(new_score(&parse(&ini.replace("SECOND=32", "SECOND=33")), previous).is_some());
        for invalid in ["CANCEL=1", "NaN", "0"] {
            let key = if invalid == "CANCEL=1" {
                "CANCEL=0"
            } else {
                "65.876709"
            };
            assert!(new_score(&parse(&ini.replace(key, invalid)), None).is_none());
        }
    }

    #[test]
    fn modes_and_display_have_distinct_arguments() {
        let mut request: BenchmarkRequest = serde_json::from_value(json!({
            "benchmarkPath": "/tmp/benchmark",
            "mode": "performance",
            "appearanceSlot": 40,
            "costume": 31
        }))
        .unwrap();

        let mut settings = read_graphics(&[]);
        settings.insert(SCREEN_WIDTH, 2560);
        settings.insert(SCREEN_HEIGHT, 1440);
        settings.insert("GraphicsRezoScale", 75);
        let desktop = Some(Resolution {
            width: 3024,
            height: 1964,
        });
        for mode in [0, 1, BORDERLESS] {
            settings.insert(SCREEN_MODE, mode);
            let args = request
                .arguments(
                    &request.benchmark_path.join(USER_DIRECTORY),
                    &settings,
                    display_resolution(&settings, desktop),
                )
                .unwrap();
            assert!(args.contains(&format!("SYS.ScreenMode={mode}").into()));
            assert!(args.contains(&"SYS.Language=1".into()));
            assert!(args.contains(&"SYS.Region=2".into()));
            assert!(args.contains(&"SYS.UiAssetType=1".into()));
            assert!(args.contains(&"SYS.GraphicsRezoScale=75".into()));
            for (key, _, _) in QUALITY_FIELDS {
                assert!(args.contains(&format!("SYS.{key}={}", settings[key]).into()));
            }
            assert!(args.contains(&"SYS.Fps=0".into()));
            assert!(!args.iter().any(|arg| {
                arg.to_string_lossy()
                    .starts_with("SYS.TextureFilterQuality_DX11=")
            }));
            let (width, height) = if mode == BORDERLESS {
                (3024, 1964)
            } else {
                (2560, 1440)
            };
            assert!(args.contains(&format!("SYS.ScreenWidth={width}").into()));
            assert!(args.contains(&format!("SYS.ScreenHeight={height}").into()));
            assert!(args.contains(&format!("SYS.FullScreenWidth={width}").into()));
            assert!(args.contains(&format!("SYS.FullScreenHeight={height}").into()));
            assert!(!args.contains(&"Bench.CharacterCreation=1".into()));
        }
        let mut ini = Vec::new();
        request.prepare_ini(&mut ini, &settings);
        let saved = read_graphics(&ini);
        assert_eq!(saved[SCREEN_MODE], BORDERLESS);
        assert_eq!(saved[SCREEN_WIDTH], 2560);
        assert_eq!(saved[SCREEN_HEIGHT], 1440);

        request.mode = Mode::CharacterCreator;
        let creator = request
            .arguments(
                &request.benchmark_path.join(USER_DIRECTORY),
                &settings,
                display_resolution(&settings, None),
            )
            .unwrap();
        assert!(creator.contains(&"Bench.CharacterCreation=1".into()));
        assert!(creator.contains(&"SYS.Fps=1".into()));
        assert!(
            !creator
                .iter()
                .any(|arg| arg.to_string_lossy().contains("Width="))
        );
    }

    #[test]
    fn preserves_graphics_settings_and_lists_only_benchmark_slots() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        let user = path.join(USER_DIRECTORY);
        fs::create_dir(&user).unwrap();
        for (slot, version, size, offset, name) in [
            (1, 8u32, 212, 0x30, "Dawntrail"),
            (2, 9u32, 244, 0x50, "測試角色"),
        ] {
            let mut contents = vec![0; size];
            contents[4..8].copy_from_slice(&version.to_le_bytes());
            contents[offset..offset + name.len()].copy_from_slice(name.as_bytes());
            fs::write(
                user.join(format!("FFXIV_CHARA_BENCH{slot:02}.DAT")),
                contents,
            )
            .unwrap();
        }
        fs::write(user.join("FFXIV_CHARA_BENCH40.dat"), "").unwrap();
        fs::write(user.join("FFXIV_CHARA_BENCH41.dat"), "").unwrap();
        fs::write(user.join("FFXIV_CHARA_01.dat"), "").unwrap();
        assert!(
            validate_benchmark_path(path)
                .unwrap_err()
                .to_string()
                .contains(LAUNCHER)
        );
        fs::write(path.join(LAUNCHER), "").unwrap();
        assert!(
            validate_benchmark_path(path)
                .unwrap_err()
                .to_string()
                .contains(NATIVE_ENGINE)
        );
        fs::create_dir(path.join("game")).unwrap();
        fs::write(path.join(NATIVE_ENGINE), "").unwrap();
        let ini = path.join(SETTINGS_FILE);
        fs::write(&ini, "[EVN]\r\nGraphicsRezoScale=75\r\n[CASTING]\r\nCASTING_SAVEDATAINDEX=2\r\nCASTING_EQUIPMENT=13\r\n[SCORE]\r\nSCORE=1234\r\n[OTHER]\r\nKeep=1\r\n").unwrap();
        let available = options(path).unwrap();
        assert_eq!(
            available["characters"],
            json!([
                { "slot": 1, "name": "Dawntrail" },
                { "slot": 2, "name": "測試角色" },
                { "slot": 40 },
            ])
        );
        assert_eq!(available["casting"], json!({ "slot": 2, "costume": 13 }));
        assert_eq!(available["costumes"].as_array().unwrap().len(), 32);
        assert_eq!(available["locale"], "en-us");

        let mut stored = graphics(path, None, None).unwrap()["settings"].clone();
        assert_eq!(stored["GraphicsRezoScale"], 75);
        stored[SCREEN_MODE] = json!(1);
        stored[SCREEN_WIDTH] = json!(3840);
        stored[SCREEN_HEIGHT] = json!(2160);
        stored["SSAO_DX11"] = json!(99);
        assert!(graphics(path, None, Some(&stored)).is_err());
        assert_eq!(
            graphics(path, None, None).unwrap()["settings"][SCREEN_MODE],
            0
        );
        stored["SSAO_DX11"] = json!(6);
        graphics(path, None, Some(&stored)).unwrap();

        let request = BenchmarkRequest {
            benchmark_path: path.to_path_buf(),
            locale: Locale::EnGb,
            mode: Mode::Performance,
            comparison: None,
            appearance_slot: Some(40),
            costume: 31,
        };
        let mut lines = read_ini(&ini).unwrap();
        let settings = read_graphics(&lines);
        request.prepare_ini(&mut lines, &settings);
        write_ini(&ini, &lines).unwrap();
        let contents = fs::read_to_string(&ini).unwrap();
        assert!(contents.contains("GraphicsRezoScale=75"));
        assert!(contents.contains("SCREENWIDTH_DX11=3840"));
        assert!(contents.contains("SCREENHEIGHT_DX11=2160"));
        assert!(contents.contains("SSAO_DX11=6"));
        assert!(contents.contains("SPEC_DX11=8"));
        assert!(contents.contains("CASTING_EQUIPMENT=31"));
        assert!(contents.contains("CASTING_SAVEDATAINDEX=40"));
        assert!(contents.contains("LANGUAGE=1"));
        assert!(contents.contains("REGION=3"));
        assert_eq!(options(path).unwrap()["locale"], "en-gb");
        assert!(contents.contains("[SCORE]\r\nSCORE=1234"));
        assert!(contents.contains("[OTHER]\r\nKeep=1"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn launches_the_native_engine_directly_with_the_selected_wine_and_user_path() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let wine = root.join("wine/bin/wine");
        fs::create_dir_all(wine.parent().unwrap()).unwrap();
        fs::write(
            &wine,
            "#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$WINEPREFIX\" \"$@\"\n",
        )
        .unwrap();
        fs::set_permissions(&wine, fs::Permissions::from_mode(0o755)).unwrap();
        fs::create_dir_all(root.join("wineprefix/drive_c")).unwrap();

        let benchmark = root.join("Benchmark Files");
        let game = benchmark.join("game");
        fs::create_dir_all(&game).unwrap();
        fs::write(benchmark.join(LAUNCHER), "").unwrap();
        fs::write(benchmark.join(NATIVE_ENGINE), "").unwrap();
        let request = BenchmarkRequest {
            benchmark_path: benchmark.clone(),
            locale: Locale::Ko,
            mode: Mode::CharacterCreator,
            comparison: None,
            appearance_slot: None,
            costume: 0,
        };
        let config = json!({
            "wine": { "gameModeLoaderEnabled": false },
            "dalamud": { "enabled": true, "useEntryPoint": true }
        });
        let mut run = launch(&request, &root, &config, "test", None).unwrap();
        assert!(run.pending.is_none());
        assert!(run.child.wait().unwrap().success());
        let log = fs::read_to_string(root.join("logs/benchmark.log")).unwrap();
        let lines: Vec<_> = log.lines().collect();
        assert_eq!(lines[0], game.to_str().unwrap());
        assert_eq!(lines[1], root.join("wineprefix").to_str().unwrap());
        assert_eq!(lines[2], benchmark.join(NATIVE_ENGINE).to_str().unwrap());
        let user = benchmark.join(USER_DIRECTORY);
        assert!(user.is_dir());
        assert_eq!(lines[3], user_path_arg(&user, true).unwrap());
        assert!(lines.contains(&"SYS.UiAssetType=1"));
        assert!(lines.contains(&"SYS.Language=6"));
        assert!(lines.contains(&"SYS.Region=5"));
        assert!(lines.contains(&"Bench.CharacterCreation=1"));
    }
}
