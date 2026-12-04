mod auth;
mod dalamud;
pub mod environment;
#[cfg(target_os = "macos")]
mod game_mode;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod platform;

pub use auth::{LoginError, login, login_client};

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Child,
};

use anyhow::{Context, Result, ensure};
use serde_json::Value;

#[cfg(target_os = "macos")]
pub fn prepare_home_alias(config: &Value) -> Result<Option<(PathBuf, PathBuf)>> {
    if config["wine"]["useHomeAlias"].as_bool() != Some(true) {
        return Ok(None);
    }
    let home = dirs::home_dir().context("找不到使用者家目錄。")?;
    let alias = PathBuf::from(format!("/tmp/xivtc-home-{}", unsafe { libc::getuid() }));
    match std::os::unix::fs::symlink(&home, &alias) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            ensure!(
                fs::read_link(&alias).ok().as_ref() == Some(&home),
                "Home Alias 路徑已被其他檔案或連結占用：{}",
                alias.display()
            );
        }
        Err(error) => return Err(error).context("無法建立 Home Alias。"),
    }
    Ok(Some((home, alias)))
}

#[cfg(target_os = "macos")]
fn home_alias() -> Option<(PathBuf, PathBuf)> {
    Some((
        std::env::var_os("XIV_REAL_HOME")?.into(),
        std::env::var_os("XIV_HOME_ALIAS")?.into(),
    ))
}

#[cfg(target_os = "macos")]
fn effective_path(path: &Path, _: &Value) -> Result<PathBuf> {
    if let Some((real, alias)) = home_alias()
        && let Ok(relative) = path.strip_prefix(real)
    {
        return Ok(alias.join(relative));
    }
    Ok(path.to_path_buf())
}

#[cfg(not(target_os = "macos"))]
fn effective_path(path: &Path, _: &Value) -> Result<PathBuf> {
    Ok(path.to_path_buf())
}

fn game_args(session: &str, config_dir: &Path, use_wine: bool) -> Result<Vec<OsString>> {
    let config_dir = config_dir
        .to_str()
        .context("遊戲設定路徑含有無法轉換的字元。")?;
    let user_path = if use_wine {
        format!("Z:{}", config_dir.replace('/', "\\"))
    } else {
        config_dir.to_owned()
    };
    Ok([
        "DEV.LobbyHost01=neolobby01.ffxiv.com.tw".into(),
        "DEV.LobbyPort01=54994".into(),
        "DEV.GMServerHost=frontier.ffxiv.com.tw".into(),
        format!("DEV.TestSID={session}"),
        "SYS.resetConfig=0".into(),
        "DEV.SaveDataBankHost=config-dl.ffxiv.com.tw".into(),
        format!("UserPath={user_path}"),
    ]
    .into_iter()
    .map(OsString::from)
    .collect())
}

pub fn launch(game_path: &Path, data_dir: &Path, config: &Value, body: &Value) -> Result<Child> {
    // 傳入 "0" 使用既有的測試啟動模式。
    let session = body
        .get("sessionId")
        .and_then(Value::as_str)
        .filter(|session| !session.is_empty())
        .context("缺少遊戲工作階段。")?;
    let working_dir = effective_path(game_path, config)?.join("game");
    let exe = working_dir.join("ffxiv_dx11.exe");
    ensure!(exe.is_file(), "找不到遊戲執行檔 {}", exe.display());

    let data_dir = effective_path(data_dir, config)?;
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
    // 發布版應用程式沒有終端機，直接將相容層輸出保存在目前後端的日誌目錄。
    #[cfg(unix)]
    {
        let logs = data_dir.join("logs");
        fs::create_dir_all(&logs)?;
        let log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(logs.join("game.log"))?;
        command
            .stdout(std::process::Stdio::from(log.try_clone()?))
            .stderr(std::process::Stdio::from(log));
    }

    let child = command.spawn().context("無法啟動遊戲。")?;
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

fn direct_command(
    data_dir: &Path,
    config: &Value,
    exe: &Path,
    args: Vec<OsString>,
) -> Result<std::process::Command> {
    #[cfg(windows)]
    {
        let _ = (data_dir, config);
        let mut command = std::process::Command::new(exe);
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
