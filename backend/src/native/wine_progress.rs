use serde_json::Value;

pub fn message(key: &str, english: bool) -> &'static str {
    let (zh, en) = match key {
        "progress.checking_proton" => ("檢查 GE-Proton 狀態", "Checking GE-Proton status"),
        "progress.downloading_proton" => ("下載 GE-Proton 中", "Downloading GE-Proton"),
        "progress.extracting_proton" => ("解壓縮 GE-Proton", "Extracting GE-Proton"),
        "progress.installing_proton" => ("安裝 GE-Proton", "Installing GE-Proton"),
        "progress.downloading_umu" => ("下載 UMU 中", "Downloading UMU"),
        "progress.extracting_umu" => ("解壓縮 UMU", "Extracting UMU"),
        "progress.installing_umu" => ("安裝 UMU", "Installing UMU"),
        "progress.init_proton_prefix" => {
            ("初始化 GE-Proton Prefix", "Initializing GE-Proton Prefix")
        }
        "progress.proton_resources" => ("安裝 GE-Proton 資源", "Installing GE-Proton resources"),
        "progress.proton_initialized" => ("GE-Proton 已初始化", "GE-Proton already initialized"),
        "progress.checking_wine" => ("檢查 Wine 狀態", "Checking Wine status"),
        "progress.downloading_wine" => ("下載 Wine 中", "Downloading Wine"),
        "progress.extracting_wine" => ("解壓縮 Wine", "Extracting Wine"),
        "progress.installing_wine" => ("安裝 Wine", "Installing Wine"),
        "progress.init_wine_prefix" => ("初始化 Wine Prefix", "Initializing Wine Prefix"),
        "progress.downloading_fonts" => ("正在下載 Wine 字型...", "Downloading Wine fonts..."),
        "progress.installing_fonts" => ("正在安裝字型...", "Installing fonts..."),
        "progress.warming_up_gstreamer" => ("正在預熱 GStreamer...", "Warming up GStreamer..."),
        "progress.environment_ready" => ("環境已就緒", "Environment is ready"),
        "progress.already_initialized" => ("Wine 已初始化", "Wine already initialized"),
        _ => ("正在初始化環境...", "Initializing environment..."),
    };
    if english { en } else { zh }
}

pub fn label(data: &Value, english: bool) -> (String, f32) {
    let name = message(data["messageKey"].as_str().unwrap_or_default(), english);
    let percent = data["percentage"]
        .as_f64()
        .unwrap_or_default()
        .clamp(0., 100.);
    let mut text = name.to_owned();
    if let Some(file) = data["currentFile"].as_str().filter(|s| !s.is_empty()) {
        text.push_str(&format!(" - {file}"));
    }
    if let (Some(done), Some(total)) = (data["downloadedMB"].as_f64(), data["totalMB"].as_f64())
        && total > 0.
    {
        let speed = data["downloadSpeedMBps"].as_f64().unwrap_or_default();
        text.push_str(&format!(
            " - {done:.2} MB / {total:.2} MB | {speed:.2} MB/s"
        ));
    }
    (format!("{text} - {percent:.1}%"), percent as f32 / 100.)
}

pub fn shorten(text: &str, mut fits: impl FnMut(&str) -> bool) -> String {
    let Some((name, rest)) = text.split_once(" - ") else {
        return text.into();
    };
    let Some((file, detail)) = rest.split_once(" - ") else {
        return text.into();
    };
    let chars: Vec<_> = file.chars().collect();
    let mut keep = chars.len();
    while keep > 0 {
        keep = keep.saturating_sub(4);
        let start: String = chars[..keep / 2].iter().collect();
        let end: String = chars[chars.len() - keep / 2..].iter().collect();
        let label = format!("{name} - {start}…{end} - {detail}");
        if fits(&label) {
            return label;
        }
    }
    format!("{name} - {detail}")
}

#[test]
fn download_uses_overall_progress_and_keeps_metrics() {
    let mut data = serde_json::json!({"messageKey":"progress.downloading_wine",
        "currentFile":"ffxiv-wine-12.0-rc3-ARM64EC.tar.xz","percentage":35.8,
        "downloadedMB":125.3,"totalMB":350,"downloadSpeedMBps":25.6});
    let (text, pct) = label(&data, false);
    assert_eq!(
        text,
        "下載 Wine 中 - ffxiv-wine-12.0-rc3-ARM64EC.tar.xz - 125.30 MB / 350.00 MB | 25.60 MB/s - 35.8%"
    );
    assert!((pct - 0.358).abs() < 0.0001);
    let short = shorten(&text, |s| s.len() <= text.len() - 10);
    assert!(
        short.contains('…')
            && short.ends_with(".tar.xz - 125.30 MB / 350.00 MB | 25.60 MB/s - 35.8%")
    );
    data["totalMB"] = Value::Null;
    assert_eq!(
        label(&data, true).0,
        "Downloading Wine - ffxiv-wine-12.0-rc3-ARM64EC.tar.xz - 35.8%"
    );
}
