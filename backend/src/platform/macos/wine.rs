use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Result, ensure};
use serde_json::Value;

use super::environment::WineRuntime;
use crate::platform::flag;

pub(in crate::platform) fn game_command(
    data_dir: &Path,
    config: &Value,
    exe: &Path,
    prefix: &Path,
    arguments: Vec<OsString>,
) -> Result<Command> {
    if WineRuntime::selected(config).arm64ec
        || config["wine"]["gameModeLoaderEnabled"].as_bool() == Some(false)
    {
        return build(data_dir, config, exe, prefix, arguments);
    }
    let wine = wine_root(data_dir);
    let loader = match super::game_mode::prepare(data_dir, &wine) {
        Ok(loader) => Some(loader),
        Err(error) => {
            eprintln!("無法準備 macOS 遊戲模式，將沿用一般 Wine 啟動：{error:#}");
            None
        }
    };
    build_macos(data_dir, config, exe, prefix, arguments, loader.as_deref())
}

pub(in crate::platform) fn build(
    data_dir: &Path,
    config: &Value,
    exe: &Path,
    prefix: &Path,
    args: Vec<OsString>,
) -> Result<Command> {
    build_macos(data_dir, config, exe, prefix, args, None)
}

fn build_macos(
    data_dir: &Path,
    config: &Value,
    exe: &Path,
    prefix: &Path,
    args: Vec<OsString>,
    game_loader: Option<&Path>,
) -> Result<Command> {
    let wine = wine_root(data_dir);
    let executable = game_loader
        .map(Path::to_path_buf)
        .unwrap_or_else(|| wine.join("bin/wine"));
    ensure!(
        executable.is_file(),
        "找不到 Wine 執行檔 {}",
        executable.display()
    );

    let lib = wine.join("lib");
    let mut command = Command::new(executable);
    if let Some(loader) = game_loader {
        command
            .env("WINELOADER", loader)
            .env("WINESERVER", wine.join("bin/wineserver"));
    }
    command
        .arg(exe)
        .args(args)
        .env("WINEPREFIX", prefix)
        .env("WINEDLLPATH", lib.join("wine"))
        .env("LANG", "en_US")
        .env("GST_PLUGIN_PATH", lib.join("gstreamer-1.0"))
        .env("GST_REGISTRY", data_dir.join("gstreamer-registry.bin"))
        .env("DYLD_FALLBACK_LIBRARY_PATH", &lib)
        .envs([
            ("GST_PLUGIN_SYSTEM_PATH_1_0", ""),
            ("GST_PLUGIN_SCANNER_1_0", ""),
            ("GST_REGISTRY_FORK", "no"),
            ("MVK_ALLOW_METAL_FENCES", "1"),
            ("MVK_CONFIG_FULL_IMAGE_VIEW_SWIZZLE", "1"),
            ("MVK_CONFIG_RESUME_LOST_DEVICE", "1"),
            ("MVK_CONFIG_LOG_LEVEL", "mvk_error"),
            ("XL_DXMT_ENABLED", "1"),
            ("DXMT_ENABLE_NVEXT", "1"),
            ("MVK_CONFIG_USE_METAL_ARGUMENT_BUFFERS", "1"),
        ]);

    let wine = &config["wine"];
    if let Some(debug) = wine["wineDebug"].as_str().filter(|s| !s.trim().is_empty()) {
        command.env("WINEDEBUG", debug);
    }
    for (field, key, default) in [
        ("msync", "WINEMSYNC", true),
        ("metal3PerformanceOverlay", "MTL_HUD_ENABLED", false),
        ("nativeResolution", "WINE_RETINA_MODE", false),
    ] {
        if wine[field].as_bool().unwrap_or(default) {
            command.env(key, "1");
        }
    }
    command.env(
        "DXMT_CONFIG",
        format!(
            "d3d11.metalSpatialUpscaleFactor={};d3d11.preferredMaxFrameRate={};",
            wine["metalFxSpatialFactor"].as_f64().unwrap_or(2.0),
            wine["maxFramerate"].as_i64().unwrap_or(60),
        ),
    );
    command.env(
        "DXMT_METALFX_SPATIAL_SWAPCHAIN",
        flag(wine["metalFxSpatialEnabled"].as_bool().unwrap_or(false)),
    );
    Ok(command)
}

pub(in crate::platform) fn wine_root(data_dir: &Path) -> PathBuf {
    let installed = data_dir.join("wine");
    if installed.join("bin").is_dir() {
        return installed;
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(parent) = executable.parent()
    {
        if let Some(path) = parent
            .ancestors()
            .map(|dir| dir.join("wine"))
            .find(|wine| wine.join("bin").is_dir())
        {
            return path;
        }
        let resources = parent.join("../Resources/wine");
        if resources.join("bin").is_dir() {
            return resources;
        }
    }
    installed
}
