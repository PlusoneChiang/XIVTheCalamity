use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Result, ensure};
use serde_json::Value;

pub(super) fn command(
    data_dir: &Path,
    config: &Value,
    exe: &Path,
    arguments: Vec<OsString>,
) -> Result<Command> {
    let prefix = data_dir.join("wineprefix");
    ensure!(
        prefix.join("drive_c").is_dir(),
        "尚未初始化 Wine 相容層目錄。"
    );
    #[cfg(target_os = "macos")]
    {
        if config["wine"]["gameModeLoaderEnabled"].as_bool() == Some(false) {
            return build(data_dir, config, exe, &prefix, arguments);
        }
        let wine = wine_root(data_dir);
        let loader = match super::game_mode::prepare(data_dir, &wine) {
            Ok(loader) => Some(loader),
            Err(error) => {
                eprintln!("無法準備 macOS 遊戲模式，將沿用一般 Wine 啟動：{error:#}");
                None
            }
        };
        build_macos(data_dir, config, exe, &prefix, arguments, loader.as_deref())
    }
    #[cfg(target_os = "linux")]
    build(data_dir, config, exe, &prefix, arguments)
}

#[cfg(target_os = "macos")]
pub(super) fn build(
    data_dir: &Path,
    config: &Value,
    exe: &Path,
    prefix: &Path,
    args: Vec<OsString>,
) -> Result<Command> {
    build_macos(data_dir, config, exe, prefix, args, None)
}

#[cfg(target_os = "macos")]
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

#[cfg(target_os = "macos")]
pub(super) fn wine_root(data_dir: &Path) -> PathBuf {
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

#[cfg(target_os = "linux")]
pub(super) fn build(
    data_dir: &Path,
    config: &Value,
    exe: &Path,
    prefix: &Path,
    args: Vec<OsString>,
) -> Result<Command> {
    let root = data_dir.join("proton/current");
    let files = root.join("files");
    let wine64 = files.join("bin/wine64");
    let wine = if wine64.is_file() {
        wine64
    } else {
        files.join("bin/wine")
    };
    ensure!(
        wine.is_file(),
        "找不到 Proton Wine 執行檔 {}",
        wine.display()
    );
    let umu = data_dir.join("umu/umu-run");
    let python = ["/usr/bin/python3", "/usr/local/bin/python3", "/bin/python3"]
        .into_iter()
        .find(|file| umu.is_file() && Path::new(file).is_file());

    let (base, prefix_args) = if let Some(python) = python {
        (PathBuf::from(python), vec![umu.into_os_string()])
    } else {
        (wine, vec![])
    };

    let settings = &config["protonGe"];
    let options = settings["launchOptions"].as_str().unwrap_or("%command%");
    let (launcher, before, after) = launch_options(base, prefix_args, options);
    let mut command = Command::new(launcher);
    command.args(before).arg(exe).args(args).args(after);
    sanitize_environment(&mut command);

    command
        .env("WINEPREFIX", prefix)
        .env(
            "WINEESYNC",
            flag(settings["esyncEnabled"].as_bool().unwrap_or(true)),
        )
        .env(
            "WINEFSYNC",
            flag(settings["fsyncEnabled"].as_bool().unwrap_or(true)),
        )
        .env(
            "DXVK_HUD",
            if settings["dxvkHudEnabled"].as_bool().unwrap_or(false) {
                "fps,frametimes,memory"
            } else {
                "0"
            },
        )
        .env(
            "WINEDEBUG",
            settings["wineDebug"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("-all"),
        )
        .env("XL_WINEONLINUX", "true");

    let framerate = settings["maxFramerate"].as_i64().filter(|n| *n > 0);
    let wrapped = ["fgmod", "dxgi", "winmm", "OptiScaler"]
        .iter()
        .any(|part| options.contains(part));
    let mut overrides = if python.is_some() {
        command
            .env("GAMEID", "0")
            .env("PROTONPATH", root)
            .env("STORE", "none")
            .env("DXVK_SHADER_CACHE_PATH", prefix.join("dxvk_cache"))
            .env("DXVK_CONFIG_FILE", prefix.join("dxvk.conf"));
        if let Some(limit) = framerate {
            command.env("DXVK_FRAME_RATE", limit.to_string());
        }
        "mshtml=".to_owned()
    } else {
        direct_wine(&mut command, &files)?;
        if let Some(limit) = framerate {
            let inherited = std::env::var("DXVK_CONFIG").unwrap_or_default();
            command.env(
                "DXVK_CONFIG",
                format!("{inherited};dxvk.maxFrameRate={limit}"),
            );
        }
        "mshtml=;d3d11,dxgi,d3d10core,d3d9=n,b".to_owned()
    };

    if settings["gameModeEnabled"].as_bool().unwrap_or(false) {
        command.env("LD_PRELOAD", "/usr/lib/libgamemodeauto.so.0");
    }
    for (field, key) in [
        ("wineAlsaSpacialEnabled", "WINEALSA_SPACIAL"),
        ("useProtonOptiscaler", "PROTON_USE_OPTISCALER"),
        ("useProtonDiscordBridge", "PROTON_DISCORD_BRIDGE"),
    ] {
        if settings[field].as_bool().unwrap_or(false) {
            command.env(key, "1");
        }
    }
    if let Some(channels) = settings["wineAlsaChannels"].as_i64().filter(|n| *n > 0) {
        command.env("WINEALSA_CHANNELS", channels.to_string());
    }

    let ime = ime_framework();
    if let Some(ime) = ime
        && python.is_some()
    {
        command.env("GTK_IM_MODULE", ime).env("QT_IM_MODULE", ime);
    }

    if let Some(extra) = settings["extraEnvironmentVariables"].as_object() {
        for (key, value) in extra {
            if let Some(value) = value.as_str() {
                command.env(key, value);
            }
        }
        if let Some(custom) = extra.get("WINEDLLOVERRIDES").and_then(Value::as_str) {
            overrides = custom.to_owned();
        }
    }
    if wrapped {
        command.env("DLL", "winmm.dll");
        if !overrides.contains("winmm") {
            if !overrides.is_empty() {
                overrides.push(';');
            }
            overrides.push_str("winmm=n,b");
        }
    }
    command.env("WINEDLLOVERRIDES", overrides);
    if let Some(ime) = ime {
        command.env("XMODIFIERS", format!("@im={ime}"));
    }
    Ok(command)
}

#[cfg(target_os = "linux")]
fn direct_wine(command: &mut Command, files: &Path) -> Result<()> {
    let lib64 = files.join("lib64");
    let lib = files.join("lib");
    let wine = if lib64.join("wine").is_dir() {
        lib64.join("wine")
    } else {
        lib.join("wine")
    };
    let dxvk = "wine/dxvk/x86_64-windows";
    let vkd3d = "vkd3d/x86_64-windows";
    let select = |path| {
        if lib.join(path).is_dir() {
            lib.join(path)
        } else {
            lib64.join(path)
        }
    };
    let dlls = [select(dxvk), wine.join("x86_64-windows"), select(vkd3d)]
        .into_iter()
        .filter(|path| path.is_dir());
    let mut libraries: Vec<_> = [lib64, lib, wine.join("x86_64-unix")]
        .into_iter()
        .filter(|path| path.is_dir())
        .collect();
    if let Some(inherited) = std::env::var_os("LD_LIBRARY_PATH") {
        libraries.extend(std::env::split_paths(&inherited).filter(|p| !p.as_os_str().is_empty()));
    }

    command
        .env("WINEDLLPATH", std::env::join_paths(dlls)?)
        .env("LD_LIBRARY_PATH", std::env::join_paths(libraries)?)
        .env("PROTON_USE_WINED3D", "0");
    Ok(())
}

#[cfg(target_os = "linux")]
fn sanitize_environment(command: &mut Command) {
    for name in [
        "LD_PRELOAD",
        "SDL_VIDEODRIVER",
        "QT_QPA_PLATFORM",
        "APPDIR",
        "APPIMAGE",
        "ARGV0",
        "GSETTINGS_SCHEMA_DIR",
        "OWD",
        "SteamAppId",
        "SteamGameId",
        "VK_LAYER_PATH",
        "VK_ADD_LAYER_PATH",
        "VK_INSTANCE_LAYERS",
        "DISABLE_VK_LAYER_VALVE_steam_overlay_1",
        "ENABLE_VKBASALT",
    ] {
        command.env_remove(name);
    }
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_ascii_uppercase();
        if ["STEAM_", "PRESSURE_VESSEL_", "MANGOHUD"]
            .iter()
            .any(|prefix| upper.starts_with(prefix))
        {
            command.env_remove(name);
        }
    }
    for name in ["PATH", "XDG_DATA_DIRS"] {
        if let Some(value) = std::env::var_os(name) {
            let entries = std::env::split_paths(&value).filter(|part| {
                !part.to_string_lossy().contains(".mount_")
                    && !part.to_string_lossy().contains("/tmp/.mount")
            });
            if let Ok(filtered) = std::env::join_paths(entries) {
                command.env(name, filtered);
            }
        } else if name == "PATH" {
            command.env(name, "/usr/bin:/bin");
        }
    }
}

#[cfg(target_os = "linux")]
fn ime_framework() -> Option<&'static str> {
    let mut ibus = false;
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        if !entry
            .file_name()
            .to_string_lossy()
            .bytes()
            .all(|byte| byte.is_ascii_digit())
        {
            continue;
        }
        let Ok(name) = std::fs::read_to_string(entry.path().join("comm")) else {
            continue;
        };
        match name.trim() {
            "fcitx5" | "fcitx5-bin" | "fcitx" => return Some("fcitx"),
            "ibus-daemon" => ibus = true,
            _ => {}
        }
    }
    ibus.then_some("ibus")
}

#[cfg(target_os = "linux")]
fn launch_options(
    base: PathBuf,
    prefix: Vec<OsString>,
    options: &str,
) -> (PathBuf, Vec<OsString>, Vec<OsString>) {
    let Some(index) = options.to_ascii_lowercase().find("%command%") else {
        return (base, prefix, vec![]);
    };
    let mut wrapper = tokenize(options[..index].trim()).into_iter();
    let suffix = tokenize(options[index + "%command%".len()..].trim())
        .into_iter()
        .map(OsString::from)
        .collect();
    let Some(executable) = wrapper.next() else {
        return (base, prefix, suffix);
    };
    let executable =
        std::env::var("HOME").map_or(executable.clone(), |home| executable.replace('~', &home));
    let before = wrapper
        .map(OsString::from)
        .chain([base.into_os_string()])
        .chain(prefix)
        .collect();
    (PathBuf::from(executable), before, suffix)
}

#[cfg(target_os = "linux")]
fn tokenize(value: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    for character in value.chars() {
        match (quote, character) {
            (Some(delimiter), end) if delimiter == end => quote = None,
            (Some(_), ch) => current.push(ch),
            (None, ch @ ('"' | '\'')) => quote = Some(ch),
            (None, ' ') if !current.is_empty() => args.push(std::mem::take(&mut current)),
            (None, ' ') => {}
            (None, ch) => current.push(ch),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

fn flag(enabled: bool) -> &'static str {
    if enabled { "1" } else { "0" }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn launch_options_keep_wrapper_and_suffix_argument_boundaries() {
        let (exe, before, after) = launch_options(
            PathBuf::from("/usr/bin/python3"),
            vec!["/tmp/umu-run".into()],
            r#""/tmp/my wrapper" --arg %COMMAND% "suffix value""#,
        );
        assert_eq!(exe, Path::new("/tmp/my wrapper"));
        assert_eq!(before, ["--arg", "/usr/bin/python3", "/tmp/umu-run"]);
        assert_eq!(after, ["suffix value"]);
    }
}
