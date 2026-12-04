use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tauri::WebviewWindow;
use xivthecalamity::news;

use super::{field, unsupported};

fn allowed_external(url: &reqwest::Url) -> bool {
    news::official_web(url)
        || matches!(
            url.as_str(),
            "https://github.com/PlusoneChiang/XIVTheCalamity"
                | "https://plusone.bobaboba.me/"
                | "https://www.apple.com/legal/sla/"
        )
}

fn open(target: &str) -> Result<()> {
    let mut command = if cfg!(target_os = "windows") {
        let mut command = Command::new("explorer.exe");
        command.arg(target);
        command
    } else {
        let mut command = Command::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        });
        command.arg(target);
        command
    };
    command.spawn()?;
    Ok(())
}

pub(super) fn dispatch(
    window: &WebviewWindow,
    root: &Path,
    method: &str,
    path: &str,
    body: &Value,
) -> Result<(u16, Value)> {
    let response = match (method, path) {
        ("GET", "/api/app/get-version") => {
            json!({"version":env!("CARGO_PKG_VERSION"),"appName":"XIVTheCalamity"})
        }
        ("POST", "/api/window/start-drag") => {
            window.start_dragging()?;
            json!({"success":true})
        }
        ("POST", "/api/window/close") => {
            window.close()?;
            json!({"success":true})
        }
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        ("POST", "/api/window/minimize") => {
            window.minimize()?;
            json!({"success":true})
        }
        ("POST", "/api/app/select-directory") => {
            let mut dialog = rfd::FileDialog::new();
            if let Some(title) = body["title"].as_str() {
                dialog = dialog.set_title(title);
            }
            if let Some(path) = body["defaultPath"].as_str() {
                dialog = dialog.set_directory(path);
            }
            match dialog.pick_folder() {
                Some(path) => json!({"success":true,"path":path}),
                None => json!({"success":false,"canceled":true}),
            }
        }
        ("POST", "/api/dialog/show-message-box") => {
            rfd::MessageDialog::new()
                .set_title(body["title"].as_str().unwrap_or("XIVTheCalamity"))
                .set_description(body["message"].as_str().unwrap_or(""))
                .show();
            json!({"response":0})
        }
        ("POST", "/api/shell/open-external") => {
            let url = reqwest::Url::parse(field(body, "url")?)?;
            if !allowed_external(&url) {
                return Ok((
                    400,
                    json!({"success":false,"message":"此連結不在啟動器支援的 HTTPS 網址中。"}),
                ));
            }
            open(url.as_str())?;
            json!({"success":true})
        }
        ("POST", "/api/app/open-log-folder") => {
            let logs = root.join("logs");
            fs::create_dir_all(&logs)?;
            open(logs.to_str().context("資料路徑無效")?)?;
            json!({"success":true})
        }
        ("POST", "/api/app/create-directory") => {
            let path = Path::new(field(body, "url")?);
            anyhow::ensure!(path.is_absolute(), "遊戲目錄必須是絕對路徑");
            fs::create_dir_all(path.join("game"))?;
            fs::create_dir_all(path.join("boot"))?;
            json!({"success":true,"path":path})
        }
        ("POST", "/api/app/validate-game-directory") => {
            let path = Path::new(field(body, "url")?);
            if path.join("game").is_dir() && path.join("boot").is_dir() && path.is_absolute() {
                json!({"valid":true})
            } else {
                json!({"valid":false,"reason":"遊戲目錄缺少 game 或 boot"})
            }
        }
        _ => return Ok(unsupported(method, path)),
    };
    Ok((200, response))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_frontend_links_without_widening_the_news_policy() {
        for value in [
            "https://www.ffxiv.com.tw/news",
            "https://github.com/PlusoneChiang/XIVTheCalamity",
            "https://plusone.bobaboba.me",
            "https://www.apple.com/legal/sla/",
        ] {
            assert!(allowed_external(&value.parse().unwrap()));
        }
        for value in [
            "http://www.ffxiv.com.tw/news",
            "https://foo.ffxiv.com.tw.invalid/",
            "https://github.com/another/repository",
            "https://plusone.bobaboba.me/?redirect=elsewhere",
        ] {
            assert!(!allowed_external(&value.parse().unwrap()));
        }
    }
}
