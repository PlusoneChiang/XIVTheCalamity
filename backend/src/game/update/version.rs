use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Result, ensure};
use serde_json::{Map, Value, json};

pub(super) const BASE_VERSION: &str = "2012.01.01.0000.0000";
pub(super) const REPOSITORIES: [&str; 7] = ["Boot", "Game", "Ex1", "Ex2", "Ex3", "Ex4", "Ex5"];

pub(super) fn version_file(repository: usize) -> PathBuf {
    match repository {
        0 => PathBuf::from("boot/ffxivboot.ver"),
        1 => PathBuf::from("game/ffxivgame.ver"),
        n => {
            let expansion = format!("ex{}", n - 1);
            Path::new("game/sqpack")
                .join(&expansion)
                .join(format!("{expansion}.ver"))
        }
    }
}

pub(super) fn local_versions(game_path: &Path) -> [Option<String>; 7] {
    std::array::from_fn(|repository| {
        fs::read_to_string(game_path.join(version_file(repository)))
            .ok()
            .map(|version| version.trim_start_matches('\u{feff}').trim().to_owned())
    })
}

pub(super) fn versions_json(game_path: &Path, versions: &[Option<String>; 7]) -> Value {
    let entries: Map<String, Value> = versions
        .iter()
        .enumerate()
        .map(|(repo, local)| {
            let version = local.as_deref().unwrap_or(BASE_VERSION);
            let file_path = local
                .as_ref()
                .map(|_| {
                    game_path
                        .join(version_file(repo))
                        .to_string_lossy()
                        .into_owned()
                })
                .unwrap_or_default();
            (
                REPOSITORIES[repo].to_owned(),
                json!({
                    "repository": repo,
                    "version": version,
                    "filePath": file_path,
                    "isBaseVersion": version.starts_with("2012.01.01")
                }),
            )
        })
        .collect();
    json!({ "versions": entries })
}

pub fn versions(game_path: &Path) -> Result<Value> {
    ensure!(game_path.is_dir(), "遊戲目錄不存在");
    Ok(versions_json(game_path, &local_versions(game_path)))
}
