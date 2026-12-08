use std::{
    ffi::OsString,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::Child,
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

use super::launch::{direct_command, spawn_logged, user_path_arg};
use crate::platform;

const LAUNCHER: &str = "ffxiv-evercold-bench.exe";
const NATIVE_ENGINE: &str = "game/ffxiv_dx11.exe";
const MAX_APPEARANCE_SLOT: u8 = 40;
const COSTUME_COUNT: u8 = 32;
const RECOMMENDED: [(&str, &str); 5] = [
    ("GeneralQuality_DX11", "1"),
    ("DynamicRezoType", "0"),
    ("GraphicsRezoScale", "100"),
    ("GraphicsRezoUpscaleType", "0"),
    ("Fps", "0"),
];

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Mode {
    Performance,
    CharacterCreator,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Display {
    Hd,
    Wqhd,
    Borderless,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkRequest {
    benchmark_path: PathBuf,
    user_path: PathBuf,
    mode: Mode,
    display: Display,
    appearance_slot: Option<u8>,
    costume: u8,
    recommended_settings: bool,
}

fn validate_paths(benchmark: &Path, user: &Path) -> Result<()> {
    ensure!(benchmark.is_absolute(), "測試程式執行目錄必須是絕對路徑。");
    ensure!(user.is_absolute(), "測試資料保存目錄必須是絕對路徑。");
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

fn appearance_slots(user: &Path) -> Result<Vec<u8>> {
    let entries = match fs::read_dir(user) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).context("無法讀取測試資料保存目錄。"),
    };
    let mut slots = Vec::new();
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
            slots.push(slot);
        }
    }
    slots.sort_unstable();
    slots.dedup();
    Ok(slots)
}

pub fn options(benchmark: &Path, user: &Path) -> Result<Value> {
    validate_paths(benchmark, user)?;
    let characters: Vec<_> = appearance_slots(user)?
        .into_iter()
        .map(|slot| json!({ "slot": slot }))
        .collect();
    let costumes: Vec<_> = (0..COSTUME_COUNT).map(|id| json!({ "id": id })).collect();
    Ok(json!({ "characters": characters, "costumes": costumes }))
}

pub fn launch(
    request: &BenchmarkRequest,
    data_dir: &Path,
    config: &Value,
    launch_id: &str,
) -> Result<Child> {
    validate_paths(&request.benchmark_path, &request.user_path)?;
    ensure!(
        request.costume < COSTUME_COUNT,
        "無效的 Benchmark 服裝選項。"
    );
    if matches!(request.mode, Mode::Performance)
        && let Some(slot) = request.appearance_slot
    {
        ensure!(
            appearance_slots(&request.user_path)?.contains(&slot),
            "找不到選取的角色外觀。"
        );
    }

    let benchmark = platform::effective_path(&request.benchmark_path, config)?;
    let user = platform::effective_path(&request.user_path, config)?;
    let data_dir = platform::effective_path(data_dir, config)?;
    let exe = benchmark.join(NATIVE_ENGINE);
    let args = request.arguments(&user)?;
    let mut command = direct_command(&data_dir, config, &exe, args)?;
    command.current_dir(benchmark.join("game"));
    fs::create_dir_all(&user).context("無法建立測試資料保存目錄。")?;
    request.write_settings(&benchmark.join("ffxivbenchmarklauncher.ini"))?;
    spawn_logged(&mut command, &data_dir, launch_id, "benchmark.log")
        .context("無法啟動 Benchmark。")
}

impl BenchmarkRequest {
    fn screen(&self) -> (&'static str, Option<(&'static str, &'static str)>) {
        match self.display {
            Display::Hd => ("0", Some(("1920", "1080"))),
            Display::Wqhd => ("0", Some(("2560", "1440"))),
            Display::Borderless => ("2", None),
        }
    }

    fn arguments(&self, user: &Path) -> Result<Vec<OsString>> {
        let (mode, size) = self.screen();
        let mut args = vec![
            user_path_arg(user, !cfg!(windows))?,
            // Evercold exits during startup unless a language is passed explicitly.
            "SYS.Language=1".to_owned(),
            format!("SYS.ScreenMode={mode}"),
        ];
        if let Some((width, height)) = size {
            args.extend([
                format!("SYS.ScreenWidth={width}"),
                format!("SYS.ScreenHeight={height}"),
            ]);
        }
        if matches!(self.mode, Mode::CharacterCreator) {
            args.push("Bench.CharacterCreation=1".to_owned());
        }
        if self.recommended_settings {
            args.extend(RECOMMENDED.map(|(key, value)| format!("SYS.{key}={value}")));
        }
        Ok(args.into_iter().map(OsString::from).collect())
    }

    fn write_settings(&self, path: &Path) -> Result<()> {
        if let Ok(metadata) = fs::symlink_metadata(path) {
            ensure!(metadata.is_file(), "Benchmark 設定檔必須是一般檔案。");
        }
        let original = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error).context("無法讀取 Benchmark 設定檔。"),
        };
        let (mode, size) = self.screen();
        let mut display = vec![("SCREENMODE_DX11", mode)];
        if let Some((width, height)) = size {
            display.extend([("SCREENWIDTH_DX11", width), ("SCREENHEIGHT_DX11", height)]);
        }
        if self.recommended_settings {
            display.extend(RECOMMENDED);
        }
        let mut lines: Vec<_> = original.lines().map(str::to_owned).collect();
        update_section(&mut lines, "EVN", &display);
        if matches!(self.mode, Mode::Performance) {
            update_section(
                &mut lines,
                "CASTING",
                &[
                    (
                        "CASTING_SAVEDATAINDEX",
                        &self.appearance_slot.unwrap_or_default().to_string(),
                    ),
                    ("CASTING_EQUIPMENT", &self.costume.to_string()),
                ],
            );
        }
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
}

fn update_section(lines: &mut Vec<String>, section: &str, settings: &[(&str, &str)]) {
    let heading = format!("[{section}]");
    let start = match lines.iter().position(|line| {
        line.trim_start_matches('\u{feff}')
            .trim()
            .eq_ignore_ascii_case(&heading)
    }) {
        Some(index) => index + 1,
        None => {
            if lines.last().is_some_and(|line| !line.is_empty()) {
                lines.push(String::new());
            }
            lines.push(heading);
            lines.len()
        }
    };
    let mut end = lines[start..]
        .iter()
        .position(|line| line.trim().starts_with('['))
        .map_or(lines.len(), |offset| start + offset);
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
    fn modes_and_display_have_distinct_arguments() {
        let mut request: BenchmarkRequest = serde_json::from_value(json!({
            "benchmarkPath": "/tmp/benchmark",
            "userPath": "/tmp/Test Data",
            "mode": "performance",
            "display": "borderless",
            "appearanceSlot": 40,
            "costume": 31,
            "recommendedSettings": false
        }))
        .unwrap();
        let performance = request.arguments(&request.user_path).unwrap();
        assert_eq!(performance.len(), 3);
        assert_eq!(performance[1], "SYS.Language=1");
        assert_eq!(performance[2], "SYS.ScreenMode=2");

        request.mode = Mode::CharacterCreator;
        request.display = Display::Wqhd;
        request.recommended_settings = true;
        let creator = request.arguments(&request.user_path).unwrap();
        assert!(creator.contains(&"Bench.CharacterCreation=1".into()));
        assert!(creator.contains(&"SYS.ScreenWidth=2560".into()));
        assert!(creator.contains(&"SYS.ScreenHeight=1440".into()));
        assert!(creator.contains(&"SYS.GraphicsRezoScale=100".into()));
    }

    #[test]
    fn preserves_graphics_settings_and_lists_only_benchmark_slots() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        let user = path.join("User Data");
        fs::create_dir(&user).unwrap();
        fs::write(user.join("FFXIV_CHARA_BENCH40.dat"), "").unwrap();
        fs::write(user.join("FFXIV_CHARA_BENCH41.dat"), "").unwrap();
        fs::write(user.join("FFXIV_CHARA_01.dat"), "").unwrap();
        assert!(
            validate_paths(path, &user)
                .unwrap_err()
                .to_string()
                .contains(LAUNCHER)
        );
        fs::write(path.join(LAUNCHER), "").unwrap();
        assert!(
            validate_paths(path, &user)
                .unwrap_err()
                .to_string()
                .contains(NATIVE_ENGINE)
        );
        fs::create_dir(path.join("game")).unwrap();
        fs::write(path.join(NATIVE_ENGINE), "").unwrap();
        let options = options(path, &user).unwrap();
        assert_eq!(options["characters"], json!([{ "slot": 40 }]));
        assert_eq!(options["costumes"].as_array().unwrap().len(), 32);

        let ini = path.join("ffxivbenchmarklauncher.ini");
        fs::write(&ini, "[EVN]\r\nGraphicsRezoScale=75\r\n[CASTING]\r\nCASTING_EQUIPMENT=13\r\n[OTHER]\r\nKeep=1\r\n").unwrap();
        let request = BenchmarkRequest {
            benchmark_path: path.to_path_buf(),
            user_path: user,
            mode: Mode::Performance,
            display: Display::Hd,
            appearance_slot: Some(40),
            costume: 31,
            recommended_settings: false,
        };
        request.write_settings(&ini).unwrap();
        let contents = fs::read_to_string(&ini).unwrap();
        assert!(contents.contains("GraphicsRezoScale=75"));
        assert!(contents.contains("SCREENWIDTH_DX11=1920\r\nSCREENHEIGHT_DX11=1080"));
        assert!(contents.contains("CASTING_EQUIPMENT=31\r\nCASTING_SAVEDATAINDEX=40"));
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
            user_path: root.join("Test Data"),
            mode: Mode::CharacterCreator,
            display: Display::Hd,
            appearance_slot: None,
            costume: 0,
            recommended_settings: false,
        };
        let config = json!({
            "wine": { "gameModeLoaderEnabled": false },
            "dalamud": { "enabled": true, "useEntryPoint": true }
        });
        let mut child = launch(&request, &root, &config, "test").unwrap();
        assert!(child.wait().unwrap().success());
        let log = fs::read_to_string(root.join("logs/benchmark.log")).unwrap();
        let lines: Vec<_> = log.lines().collect();
        assert_eq!(lines[0], game.to_str().unwrap());
        assert_eq!(lines[1], root.join("wineprefix").to_str().unwrap());
        assert_eq!(lines[2], benchmark.join(NATIVE_ENGINE).to_str().unwrap());
        assert_eq!(lines[3], user_path_arg(&request.user_path, true).unwrap());
        assert_eq!(lines[8], "Bench.CharacterCreation=1");
    }
}
