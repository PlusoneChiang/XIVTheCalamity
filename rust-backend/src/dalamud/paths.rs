use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use super::archive::checked_path;
use crate::config;

pub(super) struct Paths {
    base: PathBuf,
    pub(super) hooks: PathBuf,
    pub(super) runtime: PathBuf,
    pub(super) assets: PathBuf,
}

impl Paths {
    pub(super) fn new(root: &Path) -> Self {
        let base = root.join("dalamud");
        Self {
            hooks: base.join("hooks"),
            runtime: base.join("runtime"),
            assets: base.join("assets"),
            base,
        }
    }

    pub(super) fn channel(&self, pre_release: bool) -> PathBuf {
        self.hooks.join(if pre_release { "dev" } else { "release" })
    }

    pub(super) fn local_version(&self, pre_release: bool) -> Option<Value> {
        let file = File::open(self.channel(pre_release).join("version.json")).ok()?;
        let value: Value = serde_json::from_reader(file).ok()?;
        value["assemblyVersion"].as_str()?;
        Some(value)
    }

    pub(super) fn runtime_version(&self) -> Option<String> {
        fs::read_to_string(self.runtime.join("version"))
            .ok()
            .map(|version| version.trim().to_owned())
    }

    pub(super) fn assets_version(&self) -> u64 {
        fs::read_to_string(self.assets.join("asset.ver"))
            .ok()
            .and_then(|version| version.trim().parse().ok())
            .unwrap_or_default()
    }

    pub(super) fn ensure(&self, user_data: &Path, profile: &str) -> Result<()> {
        let profile_data = config::profile_dir(user_data, profile)?;
        for path in [
            self.hooks.clone(),
            self.runtime.clone(),
            self.assets.clone(),
            profile_data.join("dalamud/config"),
            profile_data.join("dalamud/installedPlugins"),
            user_data.join("logs/dalamud"),
        ] {
            let relative = path
                .strip_prefix(user_data)
                .context("Dalamud 目錄超出資料根目錄")?;
            checked_path(user_data, relative)?;
            fs::create_dir_all(path)?;
        }
        Ok(())
    }
}

pub fn paths(user_data: &Path, profile: &str, pre_release: bool) -> Result<Value> {
    let paths = Paths::new(user_data);
    let profile_path = config::profile_dir(user_data, profile)?.join("dalamud");
    Ok(json!({
        "basePath": paths.base,
        "hooksPath": paths.hooks,
        "runtimePath": paths.runtime,
        "assetsPath": paths.assets,
        "configPath": profile_path.join("config"),
        "pluginsPath": profile_path.join("installedPlugins"),
        "injectorPath": paths.channel(pre_release).join("Dalamud.Injector.exe"),
    }))
}
