use std::{
    ffi::OsString,
    fs,
    path::Path,
    process::{Child, Command},
};

use anyhow::{Context, Result, ensure};
use serde_json::Value;

use crate::{dalamud::inject as dalamud, platform};

pub(super) fn user_path_arg(config_dir: &Path, use_wine: bool) -> Result<String> {
    let config_dir = config_dir
        .to_str()
        .context("遊戲設定路徑含有無法轉換的字元。")?;
    let user_path = if use_wine {
        format!("Z:{}", config_dir.replace('/', "\\"))
    } else {
        config_dir.to_owned()
    };
    Ok(format!("UserPath={user_path}"))
}

fn game_args(session: &str, config_dir: &Path, use_wine: bool) -> Result<Vec<OsString>> {
    Ok([
        "DEV.LobbyHost01=neolobby01.ffxiv.com.tw".into(),
        "DEV.LobbyPort01=54994".into(),
        "DEV.GMServerHost=frontier.ffxiv.com.tw".into(),
        format!("DEV.TestSID={session}"),
        "SYS.resetConfig=0".into(),
        "DEV.SaveDataBankHost=config-dl.ffxiv.com.tw".into(),
        user_path_arg(config_dir, use_wine)?,
    ]
    .into_iter()
    .map(OsString::from)
    .collect())
}

pub fn launch(
    game_path: &Path,
    data_dir: &Path,
    config: &Value,
    body: &Value,
    launch_id: &str,
) -> Result<Child> {
    // 傳入 "0" 使用既有的測試啟動模式。
    let session = body
        .get("sessionId")
        .and_then(Value::as_str)
        .filter(|session| !session.is_empty())
        .context("缺少遊戲工作階段。")?;
    let working_dir = platform::effective_path(game_path, config)?.join("game");
    let exe = working_dir.join("ffxiv_dx11.exe");
    ensure!(exe.is_file(), "找不到遊戲執行檔 {}", exe.display());

    let data_dir = platform::effective_path(data_dir, config)?;
    let profile = match config["activeProfile"].as_str() {
        Some(name) => name.to_owned(),
        None => crate::config::active(&data_dir)?,
    };
    let profile_dir = crate::config::profile_dir(&data_dir, &profile)?;
    let user_dir = profile_dir.join("ffxivConfig");
    let args = game_args(session, &user_dir, !cfg!(windows))?;

    let dalamud_enabled = config["dalamud"]["enabled"].as_bool().unwrap_or(false);
    let entrypoint = config["dalamud"]["useEntryPoint"].as_bool().unwrap_or(true);
    let mut command = if dalamud_enabled && entrypoint {
        dalamud::command(
            &data_dir,
            &profile_dir,
            dalamud::Mode::EntryPoint(&exe, args),
            config,
        )?
    } else {
        let mut direct = direct_command(&data_dir, config, &exe, args)?;
        direct.current_dir(working_dir);
        if dalamud_enabled {
            // 傳統注入的 Dalamud.Boot 在遊戲程序內載入 .NET。
            dalamud::set_runtime_environment(&mut direct, &data_dir, config)?;
            #[cfg(unix)]
            direct.env("DOTNET_EnableWriteXorExecute", "0");
            #[cfg(target_os = "linux")]
            direct.envs([
                ("DALAMUD_FORCE_MINHOOK", "true"),
                ("COMPlus_EnableAlternateStackCheck", "0"),
                ("COMPlus_gcAllowVeryLargeObjects", "1"),
            ]);
        }
        direct
    };
    fs::create_dir_all(&user_dir).context("無法建立遊戲設定目錄。")?;
    let child =
        spawn_logged(&mut command, &data_dir, launch_id, "game.log").context("無法啟動遊戲。")?;
    if dalamud_enabled && !entrypoint {
        let config = config.clone();
        let id = child.id();
        std::thread::spawn(move || {
            if let Err(error) = dalamud::inject(&data_dir, &profile_dir, &config, id) {
                eprintln!("Dalamud 注入失敗：{error}");
            }
        });
    }
    Ok(child)
}

pub(super) fn spawn_logged(
    command: &mut Command,
    data_dir: &Path,
    launch_id: &str,
    log_file: &str,
) -> Result<Child> {
    #[cfg(windows)]
    let _ = (data_dir, log_file);
    // 發布版應用程式沒有終端機，直接將相容層輸出保存在目前後端的日誌目錄。
    #[cfg(unix)]
    {
        let logs = data_dir.join("logs");
        fs::create_dir_all(&logs)?;
        let log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(logs.join(log_file))?;
        command
            .stdout(std::process::Stdio::from(log.try_clone()?))
            .stderr(std::process::Stdio::from(log));
    }

    Ok(command
        .env(super::process::GAME_LAUNCH_ID, launch_id)
        .spawn()?)
}

pub(super) fn direct_command(
    data_dir: &Path,
    config: &Value,
    exe: &Path,
    args: Vec<OsString>,
) -> Result<Command> {
    #[cfg(windows)]
    {
        let _ = (data_dir, config);
        let mut command = Command::new(exe);
        command.args(args);
        Ok(command)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    platform::command(data_dir, config, exe, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taiwan_args_keep_user_path_as_one_argument() {
        let args = game_args("0", Path::new("/tmp/Launcher Data/ffxivConfig"), true).unwrap();
        assert_eq!(args[3], "DEV.TestSID=0");
        assert_eq!(args[6], r"UserPath=Z:\tmp\Launcher Data\ffxivConfig");
    }
}
