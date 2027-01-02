use super::{game_progress, runtime::Stage, wine_progress};
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Copy)]
pub(super) enum Completion {
    Environment(&'static str),
    Game,
    Dalamud,
}

impl Completion {
    pub fn duration(self) -> Duration {
        match self {
            Self::Dalamud => Duration::from_millis(1500),
            _ => Duration::from_secs(2),
        }
    }

    fn label(self, english: bool) -> &'static str {
        match self {
            Self::Environment(key) => wine_progress::message(key, english),
            Self::Game if english => "Update complete",
            Self::Game => "更新完成",
            Self::Dalamud if english => "Dalamud update complete",
            Self::Dalamud => "Dalamud 更新完成",
        }
    }
}

pub(super) fn title(
    stage: Option<&Stage>,
    launcher: Option<(String, f32)>,
    checking: bool,
    completion: Option<Completion>,
    english: bool,
) -> Option<(String, f32)> {
    let tr = |zh, en| if english { en } else { zh };
    // Active work owns the title. Background checks and old completions never replace it.
    match stage {
        Some(Stage::Wine(data)) => Some(wine_progress::label(data, english)),
        Some(Stage::GameUpdate(data)) => Some(game_progress::label(data, english)),
        Some(Stage::Dalamud(data)) => Some(dalamud(data, english)),
        Some(Stage::Preparing(name, progress)) => {
            let label = match *name {
                "正在準備遊戲環境" => {
                    tr("正在初始化環境...", "Initializing environment...")
                }
                "等待遊戲結束後切換 Wine..." => tr(
                    *name,
                    "Waiting for the game to exit before switching Wine...",
                ),
                _ => *name,
            };
            Some(match progress {
                Some(pct) => (format!("{label}   {:.0}%", pct * 100.), *pct),
                None => (label.to_owned(), 0.),
            })
        }
        _ => launcher
            .or_else(|| completion.map(|done| (done.label(english).to_owned(), 1.)))
            .or_else(|| {
                checking.then(|| {
                    (
                        tr("檢查應用程式更新...", "Checking for app updates...").into(),
                        0.,
                    )
                })
            }),
    }
}

fn dalamud(data: &Value, english: bool) -> (String, f32) {
    let tr = |zh, en| if english { en } else { zh };
    let stage = data["stage"].as_u64().unwrap_or_default();
    let name = match stage {
        1 => tr("下載 Dalamud...", "Downloading Dalamud..."),
        2 => tr("解壓縮 Dalamud...", "Extracting Dalamud..."),
        3 | 4 => tr("下載 .NET Runtime...", "Downloading .NET Runtime..."),
        5 => tr("下載 Dalamud 資源...", "Downloading Dalamud assets..."),
        6 => tr("驗證資源檔案...", "Verifying assets..."),
        7 => return (Completion::Dalamud.label(english).into(), 1.),
        8 => tr("Dalamud 更新失敗", "Dalamud update failed"),
        _ => tr("檢查 Dalamud 更新...", "Checking Dalamud updates..."),
    };
    let mut label = name.to_owned();
    let mut fraction = data["percentage"].as_f64().unwrap_or_default() / 100.;
    if let (Some(done), Some(total)) = (
        data["bytesDownloaded"].as_f64(),
        data["totalBytes"].as_f64(),
    ) && total > 0.
    {
        const MB: f64 = 1024. * 1024.;
        label.push_str(&format!(" ({:.1}/{:.1} MB)", done / MB, total / MB));
        fraction = done / total;
    } else if let (Some(done), Some(total)) =
        (data["completedItems"].as_u64(), data["totalItems"].as_u64())
        && total > 0
    {
        label.push_str(&format!(" ({done}/{total})"));
        fraction = done as f64 / total as f64;
    }
    if let Some(file) = data["currentFile"].as_str().filter(|s| !s.is_empty()) {
        // The installer also uses currentFile for localized stage descriptions.
        let file = match file {
            "檢查 Dalamud 版本" if english => "Checking Dalamud version",
            "解壓 Dalamud" if english => "Extracting Dalamud",
            "驗證 Dalamud 資源" if english => "Verifying Dalamud assets",
            "Dalamud 資源 ZIP" if english => "Dalamud assets ZIP",
            _ => file,
        };
        label.push_str(" - ");
        label.push_str(file);
    }
    (label, fraction.clamp(0., 1.) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dalamud_preserves_bytes_counts_and_filenames() {
        let data = json!({"stage":3,"currentFile":"runtime.zip","totalBytes":4194304,
            "bytesDownloaded":1048576,"completedItems":3,"totalItems":4});
        assert_eq!(
            dalamud(&data, false),
            (
                "下載 .NET Runtime... (1.0/4.0 MB) - runtime.zip".into(),
                0.25
            )
        );
        let assets = json!({"stage":5,"currentFile":"icon.png","completedItems":3,"totalItems":4});
        assert_eq!(
            dalamud(&assets, true),
            (
                "Downloading Dalamud assets... (3/4) - icon.png".into(),
                0.75
            )
        );
        assert_eq!(
            dalamud(&json!({"stage":7}), false),
            ("Dalamud 更新完成".into(), 1.)
        );
    }

    #[test]
    fn dalamud_replaces_game_completion_without_waiting() {
        let stage = Stage::Dalamud(json!({"stage":4,"currentFile":"runtime.zip"}));
        assert_eq!(
            title(Some(&stage), None, true, Some(Completion::Game), true),
            Some(("Downloading .NET Runtime... - runtime.zip".into(), 0.))
        );
    }

    #[test]
    fn active_progress_survives_background_checks_and_previous_completions() {
        let previous = Some(Completion::Environment("progress.environment_ready"));
        for (stage, expected) in [
            (
                Stage::GameUpdate(json!({"phase":"checking"})),
                "檢查遊戲更新...",
            ),
            (
                Stage::Wine(json!({"messageKey":"progress.downloading_proton","percentage":40})),
                "下載 GE-Proton 中 - 40.0%",
            ),
            (Stage::Dalamud(json!({"stage":2})), "解壓縮 Dalamud..."),
        ] {
            assert!(stage.is_update());
            assert_eq!(
                title(Some(&stage), None, true, previous, false).unwrap().0,
                expected
            );
        }
        let download = Some(("下載更新中 25% (3.5 MB/s)".to_owned(), 0.25));
        assert_eq!(
            title(None, download.clone(), true, previous, false),
            download
        );
        assert_eq!(
            title(None, None, true, Some(Completion::Game), true)
                .unwrap()
                .0,
            "Update complete"
        );
        assert_eq!(
            title(None, None, true, None, true).unwrap().0,
            "Checking for app updates..."
        );
        assert!(title(None, None, false, None, true).is_none());
    }
}
