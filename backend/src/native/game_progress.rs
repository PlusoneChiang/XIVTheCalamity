use serde_json::Value;

const MB: f64 = 1024. * 1024.;

fn size(bytes: f64) -> String {
    if bytes >= 1024. * MB {
        format!("{:.1} GB", bytes / MB / 1024.)
    } else {
        format!("{:.1} MB", bytes / MB)
    }
}

pub(super) fn label(data: &Value, english: bool) -> (String, f32) {
    let tr = |zh, en| if english { en } else { zh };
    let phase = data["phase"].as_str().unwrap_or_default();
    let done = data["totalBytesDownloaded"].as_f64().unwrap_or_default();
    let total = data["totalBytes"].as_f64().unwrap_or_default();
    let mut percent = data["percentage"].as_f64().unwrap_or_default();
    if percent <= 0. && total > 0. {
        percent = done / total * 100.;
    }
    let percent = percent.clamp(0., 100.);
    let patches = format!(
        "{}/{}",
        data["installedPatches"].as_u64().unwrap_or_default(),
        data["totalPatches"].as_u64().unwrap_or_default()
    );
    let name = tr("遊戲更新中", "Updating Game");
    let text = match phase {
        "checking" => tr("檢查遊戲更新...", "Checking for game updates...").to_owned(),
        "downloading" => {
            let threads = data["downloadingCount"].as_u64().unwrap_or_default();
            let speed = data["downloadSpeedBytesPerSec"]
                .as_f64()
                .unwrap_or_default()
                / MB;
            let eta = data["estimatedTimeRemaining"]
                .as_str()
                .unwrap_or("00:00:00");
            format!(
                "{name} - {} {patches} | {} {threads} | {} MB/s | {} {eta} | {}/{} - {}%",
                tr("更新檔", "Patches"),
                tr("線程", "Threads"),
                speed.round(),
                tr("剩餘", "ETA"),
                size(done),
                size(total),
                percent.round()
            )
        }
        "installing" => {
            let mut text = format!(
                "{} - {patches} - {}%",
                tr("安裝更新檔中", "Installing patches"),
                percent.round()
            );
            if let Some(file) = data["installingFileName"]
                .as_str()
                .filter(|s| !s.is_empty())
            {
                text.push_str(" - ");
                text.push_str(file);
            }
            text
        }
        "cleanup" => tr("清理暫存檔案中", "Cleaning up temporary files").to_owned(),
        "complete" => tr("更新完成", "Update complete").to_owned(),
        _ => format!("{name} - {}%", percent.round()),
    };
    (text, percent as f32 / 100.)
}

// Preserve the counts and percentage when a filename or download summary is too wide.
pub(super) fn fit(text: &str, mut fits: impl FnMut(&str) -> bool) -> String {
    if fits(text) {
        return text.to_owned();
    }
    let compact = text.replace(" | ", "|");
    if fits(&compact) {
        return compact;
    }
    let chars: Vec<_> = compact.chars().collect();
    let mut keep = chars.len().min(120);
    loop {
        let tail = keep / 4;
        let candidate = format!(
            "{}…{}",
            chars[..keep - tail].iter().collect::<String>(),
            chars[chars.len() - tail..].iter().collect::<String>()
        );
        if fits(&candidate) || keep == 0 {
            return candidate;
        }
        keep = keep.saturating_sub(4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shows_download_metrics_in_both_languages() {
        let data = json!({"phase":"downloading","installedPatches":3,"totalPatches":12,
            "downloadingCount":4,"totalBytesDownloaded":512.*MB,"totalBytes":2048.*MB,
            "downloadSpeedBytesPerSec":16.*MB,"estimatedTimeRemaining":"00:01:36","percentage":25});
        let (text, fraction) = label(&data, false);
        assert_eq!(fraction, 0.25);
        assert_eq!(
            text,
            "遊戲更新中 - 更新檔 3/12 | 線程 4 | 16 MB/s | 剩餘 00:01:36 | 512.0 MB/2.0 GB - 25%"
        );
        assert_eq!(
            label(&data, true).0,
            "Updating Game - Patches 3/12 | Threads 4 | 16 MB/s | ETA 00:01:36 | 512.0 MB/2.0 GB - 25%"
        );
    }

    #[test]
    fn download_fits_title_with_bundled_font() {
        let mut fonts = cpui::FontSet::default();
        fonts
            .ui
            .push(cpui::FontSpec::Bytes(crate::theme::noto_sans_tc()));
        fonts.weights.ui = cpui::FontWeight(500);
        let system = cpui::FontSystem::new(&fonts).unwrap();
        let data = json!({"phase":"downloading","installedPatches":123,"totalPatches":456,
            "downloadingCount":4,"totalBytesDownloaded":120.*1024.*MB,"totalBytes":160.*1024.*MB,
            "downloadSpeedBytesPerSec":123.*MB,"estimatedTimeRemaining":"00:05:33"});
        for english in [false, true] {
            let (text, fraction) = label(&data, english);
            assert_eq!(fraction, 0.75);
            let fits = |s: &str| system.measure(cpui::Font::ui(12.), s) <= 658.;
            let fitted = fit(&text, fits);
            assert!(fits(&fitted) && !fitted.contains('…'), "{fitted}");
        }
    }

    #[test]
    fn installation_keeps_patch_name_and_progress() {
        let mut data = json!({"phase":"installing","installedPatches":2,"totalPatches":4,"percentage":75,"installingFileName":"game.patch"});
        assert_eq!(
            label(&data, false),
            ("安裝更新檔中 - 2/4 - 75% - game.patch".into(), 0.75)
        );
        data["installingFileName"] = json!(format!("{}.patch", "檔名".repeat(100)));
        let short = fit(&label(&data, true).0, |s| s.chars().count() <= 60);
        assert!(
            short.starts_with("Installing patches")
                && short.contains("2/4")
                && short.contains("75%")
        );
        assert!(short.contains('…') && short.ends_with(".patch"));
    }
}
