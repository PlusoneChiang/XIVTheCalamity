use std::{ffi::OsString, fs, path::Path, process::Command, thread, time::Duration};

use anyhow::{Context, Result, ensure};
use serde_json::Value;

pub(super) enum Mode<'a> {
    EntryPoint(&'a Path, Vec<OsString>),
    Inject(u32),
}

pub(super) fn command(
    data: &Path,
    profile: &Path,
    mode: Mode<'_>,
    config: &Value,
) -> Result<Command> {
    let settings = &config["dalamud"];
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
    #[cfg(target_os = "linux")]
    if matches!(mode, Mode::Inject(_)) {
        let cache = hook.join("cachedSigs");
        if fs::symlink_metadata(&cache).is_ok_and(|info| info.is_dir()) {
            for entry in fs::read_dir(cache)?.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.ends_with(".json")
                    && !name.eq_ignore_ascii_case("cs.json")
                    && entry.file_type().is_ok_and(|kind| kind.is_file())
                {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }

    let profile = profile.join("dalamud");
    let conf = profile.join("config");
    let plugins = profile.join("installedPlugins");
    let assets = common.join("assets/dev");
    let logs = data.join("logs/dalamud");
    for directory in [&conf, &plugins, &logs] {
        fs::create_dir_all(directory)?;
    }

    let mut argv = match &mode {
        Mode::EntryPoint(game, _) => vec![
            "launch".into(),
            "-g".into(),
            platform_path(game)?.into(),
            "-m".into(),
            "entrypoint".into(),
        ],
        Mode::Inject(pid) => vec!["inject".into(), pid.to_string().into()],
    };
    argv.extend([
        path_arg("--dalamud-working-directory", &hook)?,
        path_arg(
            "--dalamud-configuration-path",
            &conf.join("dalamudConfig.json"),
        )?,
        path_arg("--logpath", &logs)?,
        path_arg("--dalamud-plugin-directory", &plugins)?,
        path_arg("--dalamud-asset-directory", &assets)?,
        "--dalamud-client-language=4".into(),
        format!(
            "--dalamud-delay-initialize={}",
            match mode {
                Mode::EntryPoint(..) => 0,
                Mode::Inject(_) => injection_delay(settings),
            }
        )
        .into(),
    ]);
    if settings["safeMode"].as_bool().unwrap_or(false) {
        argv.extend([
            OsString::from("--no-plugin"),
            OsString::from("--no-3rd-plugin"),
        ]);
    }
    #[cfg(target_os = "macos")]
    let entrypoint = matches!(mode, Mode::EntryPoint(..));
    if let Mode::EntryPoint(_, args) = mode {
        argv.push("--".into());
        argv.extend(args);
    }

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
        #[cfg(target_os = "macos")]
        let mut command = if entrypoint {
            super::platform::command(data, config, &injector, argv)?
        } else {
            super::environment::wine_command(data, config, &injector, argv)?
        };
        #[cfg(target_os = "linux")]
        let mut command = super::environment::wine_command(data, config, &injector, argv)?;
        command.envs([
            ("DOTNET_EnableWriteXorExecute", "0"),
            ("COMPlus_EnableAlternateStackCheck", "0"),
            ("COMPlus_gcAllowVeryLargeObjects", "1"),
        ]);
        command
    };

    set_runtime_environment(&mut command, data, config)?;
    command.current_dir(&hook);
    Ok(command)
}

pub(super) fn set_runtime_environment(
    command: &mut Command,
    data: &Path,
    config: &Value,
) -> Result<()> {
    let runtime = platform_path(&data.join("dalamud/runtime"))?;
    command
        .env("DALAMUD_RUNTIME", &runtime)
        .env("DOTNET_ROOT", &runtime);
    if let Some(repo) = config["dalamud"]["pluginRepoUrl"]
        .as_str()
        .filter(|url| !url.trim().is_empty())
    {
        command.env("DALAMUD_MAIN_REPO_URL", repo);
    }
    Ok(())
}

fn injection_delay(settings: &Value) -> u64 {
    settings["injectDelay"]
        .as_u64()
        .filter(|delay| *delay > 0)
        .unwrap_or(5000)
}

pub(super) fn inject(data: &Path, profile: &Path, config: &Value, child_id: u32) -> Result<()> {
    #[cfg(windows)]
    let pid = child_id;
    #[cfg(unix)]
    let pid = {
        let _ = child_id;
        let mut found = None;
        for _ in 0..20 {
            found = query_wine_game_pid(data, config)?;
            if found.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(500));
        }
        found.context("找不到 Wine 內的遊戲程序。")?
    };
    thread::sleep(Duration::from_millis(injection_delay(&config["dalamud"])));
    #[cfg(windows)]
    {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
        let id = Pid::from_u32(pid);
        let mut processes = System::new();
        processes.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[id]),
            true,
            ProcessRefreshKind::nothing(),
        );
        ensure!(
            processes
                .process(id)
                .is_some_and(|process| process.name().eq_ignore_ascii_case("ffxiv_dx11.exe")),
            "遊戲程序已結束或變更。"
        );
    }
    #[cfg(unix)]
    ensure!(
        query_wine_game_pid(data, config)? == Some(pid),
        "Wine 遊戲程序已變更。"
    );
    let status = command(data, profile, Mode::Inject(pid), config)?.status()?;
    ensure!(status.success(), "Dalamud 注入失敗（{status}）。");
    Ok(())
}

#[cfg(unix)]
fn query_wine_game_pid(data: &Path, config: &Value) -> Result<Option<u32>> {
    use std::{io::Read, process::Stdio, time::Instant};
    let mut output = tempfile::tempfile()?;
    let mut debugger = super::environment::wine_command(
        data,
        config,
        Path::new("winedbg"),
        vec!["--command".into(), "info proc".into()],
    )?
    .stdin(Stdio::null())
    .stdout(output.try_clone()?)
    .stderr(Stdio::null())
    .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = debugger.try_wait()? {
            if !status.success() {
                return Ok(None);
            }
            use std::io::Seek;
            output.rewind()?;
            let mut text = String::new();
            output.take(1024 * 1024).read_to_string(&mut text)?;
            return Ok(wine_game_pid(&text));
        }
        if start.elapsed() >= Duration::from_secs(3) {
            let _ = debugger.kill();
            let _ = debugger.wait();
            anyhow::bail!("查詢 Wine 遊戲程序逾時。");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
fn wine_game_pid(output: &str) -> Option<u32> {
    let mut matches = output.lines().filter_map(|line| {
        let mut columns = line
            .trim_start_matches(|c: char| c.is_whitespace() || c == '>')
            .split_whitespace();
        let pid = u32::from_str_radix(columns.next()?, 16).ok()?;
        let image = columns.last()?.trim_matches(['\'', '"']);
        (pid != 0 && image.eq_ignore_ascii_case("ffxiv_dx11.exe")).then_some(pid)
    });
    let pid = matches.next()?;
    matches.next().is_none().then_some(pid)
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

    #[cfg(unix)]
    #[test]
    fn debugger_requires_one_matching_game_process() {
        let game = " 000000ac 0 'ffxiv_dx11.exe'";
        assert_eq!(wine_game_pid(game), Some(0xac));
        assert_eq!(
            wine_game_pid(&format!("{game}\n>000000ad 0 \"FFXIV_DX11.EXE\"")),
            None
        );
        assert_eq!(wine_game_pid(" 000000ac 0 'other_ffxiv_dx11.exe'"), None);
    }

    #[test]
    fn runtime_environment_reaches_the_target_command() {
        let mut command = Command::new("ffxiv_dx11.exe");
        let data = Path::new("/tmp/Data With Spaces");
        let config =
            serde_json::json!({"dalamud":{"pluginRepoUrl":"https://example.com/repo.json"}});
        set_runtime_environment(&mut command, data, &config).unwrap();
        let runtime = platform_path(&data.join("dalamud/runtime")).unwrap();
        let env = command
            .get_envs()
            .collect::<std::collections::HashMap<_, _>>();
        for name in ["DALAMUD_RUNTIME", "DOTNET_ROOT"] {
            assert_eq!(
                env[std::ffi::OsStr::new(name)],
                Some(std::ffi::OsStr::new(&runtime))
            );
        }
        assert_eq!(
            env[std::ffi::OsStr::new("DALAMUD_MAIN_REPO_URL")],
            Some(std::ffi::OsStr::new("https://example.com/repo.json"))
        );
    }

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
