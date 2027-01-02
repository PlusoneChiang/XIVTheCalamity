use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Result, ensure};
use serde_json::Value;

use crate::platform::flag;

pub(in crate::platform) fn gamemode_runner() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
    find_gamemode_runner(std::env::split_paths(&path))
}

fn find_gamemode_runner(dirs: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    dirs.filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("gamemoderun"))
        .find(|path| {
            path.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

pub(in crate::platform) fn build(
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
    let (base, prefix_args) = if settings["gameModeEnabled"].as_bool() == Some(true)
        && let Some(runner) = gamemode_runner()
    {
        let mut args = vec![base.into_os_string()];
        args.extend(prefix_args);
        (runner, args)
    } else {
        (base, prefix_args)
    };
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

fn sanitize_environment(command: &mut Command) {
    for name in [
        "LD_PRELOAD",
        "SDL_VIDEODRIVER",
        "QT_QPA_PLATFORM",
        "APPDIR",
        "APPIMAGE",
        // AppImage 的 Python 路徑會讓使用系統 Python 的 umu 讀不到標準函式庫。
        "PYTHONHOME",
        "PYTHONPATH",
        "ARGV0",
        "GSETTINGS_SCHEMA_DIR",
        "GIO_MODULE_DIR",
        "WEBKIT_INJECTED_BUNDLE_PATH",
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
    let appdir = std::env::var_os("APPDIR");
    for name in ["PATH", "XDG_DATA_DIRS"] {
        if let Some(value) = std::env::var_os(name) {
            let entries = std::env::split_paths(&value).filter(|part| {
                !appdir.as_ref().is_some_and(|dir| part.starts_with(dir))
                    && !part.to_string_lossy().contains(".mount_")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamemode_requires_an_executable_runner() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let runner = dir.path().join("gamemoderun");
        let detect = || find_gamemode_runner(std::iter::once(dir.path().to_owned()));
        assert_eq!(detect(), None);
        std::fs::write(&runner, "").unwrap();
        assert_eq!(detect(), None);
        std::fs::set_permissions(&runner, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(detect(), Some(runner));
    }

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
