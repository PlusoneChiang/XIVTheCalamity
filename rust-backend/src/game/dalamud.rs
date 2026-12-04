use std::{ffi::OsString, fs, path::Path, process::Command};

use anyhow::{Context, Result, ensure};
use serde_json::Value;

pub(super) fn entrypoint(
    data: &Path,
    profile: &Path,
    game: &Path,
    args: Vec<OsString>,
    config: &Value,
) -> Result<Command> {
    let settings = &config["dalamud"];
    ensure!(
        settings["useEntryPoint"].as_bool().unwrap_or(true),
        "Rust 版的 Dalamud 啟動目前需要 EntryPoint 模式。"
    );
    let common = data.join("dalamud");
    let channel = if settings["useLatestPreRelease"].as_bool().unwrap_or(false) {
        "dev"
    } else {
        "release"
    };
    let hook = common.join("hooks").join(channel);
    let injector = hook.join("Dalamud.Injector.exe");
    let runtime = common.join("runtime");
    ensure!(
        injector.is_file() && runtime.is_dir(),
        "尚未安裝此通道的 Dalamud 或執行環境。"
    );

    let profile = profile.join("dalamud");
    let conf = profile.join("config");
    let plugins = profile.join("installedPlugins");
    let assets = common.join("assets/dev");
    let logs = data.join("logs/dalamud");
    for directory in [&conf, &plugins, &logs] {
        fs::create_dir_all(directory)?;
    }

    let mut argv = vec![
        "launch".into(),
        "-g".into(),
        platform_path(game)?.into(),
        "-m".into(),
        "entrypoint".into(),
        path_arg("--dalamud-working-directory", &hook)?,
        path_arg(
            "--dalamud-configuration-path",
            &conf.join("dalamudConfig.json"),
        )?,
        path_arg("--logpath", &logs)?,
        path_arg("--dalamud-plugin-directory", &plugins)?,
        path_arg("--dalamud-asset-directory", &assets)?,
        "--dalamud-client-language=4".into(),
        "--dalamud-delay-initialize=0".into(),
    ];
    if settings["safeMode"].as_bool().unwrap_or(false) {
        argv.extend([
            OsString::from("--no-plugin"),
            OsString::from("--no-3rd-plugin"),
        ]);
    }
    argv.push("--".into());
    argv.extend(args);

    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new(&injector);
        command.args(argv);
        command
    };

    #[cfg(unix)]
    let mut command = {
        let prefix = data.join("wineprefix");
        ensure!(
            prefix.join("drive_c").is_dir(),
            "尚未初始化 Wine 相容層目錄。"
        );
        if let Some(user) = std::env::var_os("USER").filter(|user| !user.is_empty()) {
            let user = Path::new(&user);
            if matches!(
                user.components().next(),
                Some(std::path::Component::Normal(_))
            ) && user.components().count() == 1
            {
                ensure_symlink(
                    &prefix
                        .join("drive_c/users")
                        .join(user)
                        .join("AppData/Roaming/XIVLauncherTC"),
                    &conf,
                    data,
                )?;
            }
        }
        #[cfg(target_os = "macos")]
        ensure_symlink(&prefix.join("drive_c/Program Files/dotnet"), &runtime, data)?;
        let mut command = super::environment::wine_command(data, config, &injector, argv)?;
        command.envs([
            ("DOTNET_EnableWriteXorExecute", "0"),
            ("COMPlus_EnableAlternateStackCheck", "0"),
            ("COMPlus_gcAllowVeryLargeObjects", "1"),
        ]);
        command
    };

    let runtime = platform_path(&runtime)?;
    command
        .current_dir(&hook)
        .env("DALAMUD_RUNTIME", &runtime)
        .env("DOTNET_ROOT", &runtime);
    if let Some(repo) = settings["pluginRepoUrl"]
        .as_str()
        .filter(|url| !url.trim().is_empty())
    {
        command.env("DALAMUD_MAIN_REPO_URL", repo);
    }
    Ok(command)
}

fn path_arg(flag: &str, path: &Path) -> Result<OsString> {
    Ok(format!("{flag}={}", platform_path(path)?).into())
}

fn platform_path(path: &Path) -> Result<String> {
    let path = path.to_str().context("Dalamud 路徑含有無法轉換的字元。")?;
    Ok(if cfg!(windows) {
        path.into()
    } else {
        format!("Z:{}", path.replace('/', "\\"))
    })
}

#[cfg(unix)]
fn ensure_symlink(path: &Path, target: &Path, data: &Path) -> Result<()> {
    use std::{io::ErrorKind, os::unix::fs::symlink};

    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_symlink() => {
            if fs::read_link(path)? == target {
                return Ok(());
            }
            // 只更新本程式所屬的連結。已存在的目錄或使用者連結原樣保留。
            let previous = fs::read_link(path)?;
            if previous.starts_with(data) {
                let parent = path.parent().context("找不到連結目錄。")?;
                let stage = tempfile::tempdir_in(parent)?;
                let replacement = stage.path().join("link");
                symlink(target, &replacement)?;
                fs::rename(replacement, path)?;
            }
        }
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::create_dir_all(path.parent().context("找不到連結目錄。")?)?;
            symlink(target, path)?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_flags_remain_one_argument_with_spaces() {
        let path = Path::new("/tmp/Profile Data/config.json");
        let expected = if cfg!(windows) {
            "--dalamud-configuration-path=/tmp/Profile Data/config.json"
        } else {
            r"--dalamud-configuration-path=Z:\tmp\Profile Data\config.json"
        };
        assert_eq!(
            path_arg("--dalamud-configuration-path", path).unwrap(),
            expected
        );
    }
}
