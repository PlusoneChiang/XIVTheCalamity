#[cfg(target_os = "windows")]
mod windows_origin;

use anyhow::{Context, Result};
use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, ipc::Channel};
use tauri_plugin_updater::{Update, UpdaterExt};
use xivthecalamity::{config, dalamud, discord, game, news, update};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    #[serde(rename = "type")]
    kind: String,
    id: String,
    client_id: String,
    method: Option<String>,
    path: Option<String>,
    #[serde(default)]
    body: Value,
}

type Key = (String, String);

struct Desktop {
    root: PathBuf,
    http: Client,
    child: Mutex<Option<Child>>,
    external_game_pid: AtomicU32,
    subscribers: Mutex<HashMap<Key, Channel<Value>>>,
    pending: Mutex<HashMap<Key, Arc<AtomicBool>>>,
    config_write: Mutex<()>,
    updating: AtomicBool,
    dalamud_updating: AtomicBool,
    environment_preparing: AtomicBool,
    launcher_update: Mutex<Option<(Update, Option<Vec<u8>>)>>,
}

impl Desktop {
    fn new() -> Result<Self> {
        Ok(Self {
            root: config::root()?,
            http: Client::builder()
                .user_agent("XIVTheCalamity")
                .connect_timeout(Duration::from_secs(20))
                .build()?,
            child: Mutex::new(None),
            external_game_pid: AtomicU32::new(0),
            subscribers: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            config_write: Mutex::new(()),
            updating: AtomicBool::new(false),
            dalamud_updating: AtomicBool::new(false),
            environment_preparing: AtomicBool::new(false),
            launcher_update: Mutex::new(None),
        })
    }

    fn broadcast(&self, event: &str, data: Value) {
        self.subscribers.lock().unwrap().retain(|(client_id, id), channel| {
            channel.send(json!({"type":"event","id":id,"clientId":client_id,"eventType":"message","data":{"eventName":event,"data":data}})).is_ok()
        });
    }

    fn current_config(&self) -> Result<Value> {
        config::load(&self.root, &config::active(&self.root)?)
    }

    fn write_log(&self, level: &str, message: &str) -> std::io::Result<()> {
        let now = chrono::Local::now();
        let logs = self.root.join("logs");
        fs::create_dir_all(&logs)?;
        let path = logs.join(format!("backend-{}.log", now.format("%Y%m%d")));
        let new_day = !path.is_file();
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let line = format!("{} [{level}] [Rust] {message}\n", now.to_rfc3339());
        log.write_all(line.as_bytes())?;
        if new_day {
            self.prune_logs()?;
        }
        Ok(())
    }

    fn prune_logs(&self) -> std::io::Result<()> {
        let directory = self.root.join("logs");
        fs::create_dir_all(&directory)?;
        let mut daily = Vec::new();
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry.file_name();
            if entry.file_type()?.is_file()
                && name
                    .to_str()
                    .and_then(|name| name.strip_prefix("backend-"))
                    .and_then(|name| name.strip_suffix(".log"))
                    .is_some_and(|date| {
                        date.len() == 8 && date.bytes().all(|byte| byte.is_ascii_digit())
                    })
            {
                daily.push(entry.path());
            }
        }
        daily.sort_unstable();
        for path in daily.iter().rev().skip(30) {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

impl Message {
    fn key(&self) -> Key {
        (self.client_id.clone(), self.id.clone())
    }

    fn send(
        &self,
        channel: &Channel<Value>,
        kind: &str,
        status: u16,
        event: Option<&str>,
        data: Value,
    ) {
        let _ = channel.send(json!({"type":kind,"id":self.id,"clientId":self.client_id,"status":status,"eventType":event,"data":data}));
    }
}

fn ok(data: Value) -> Value {
    json!({"success":true,"data":data})
}

fn trusted_url(url: &reqwest::Url) -> bool {
    if !matches!(url.path(), "/login.html" | "/settings.html")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return false;
    }
    #[cfg(target_os = "windows")]
    return windows_origin::is_local_page(url);
    #[cfg(not(target_os = "windows"))]
    matches!(
        (url.scheme(), url.host_str()),
        ("xivtc", Some("user.ffxiv.com.tw"))
    )
}

fn allowed_navigation(url: &reqwest::Url) -> bool {
    // WebKit 的導航回呼也包含子框架，需放行驗證用 iframe。
    // 桌面 IPC 仍由 trusted_url 單獨檢查，Google 頁面不持有執行權限。
    url.as_str() == "about:blank"
        || trusted_url(url)
        || (url.scheme() == "https"
            && url.host_str() == Some("www.google.com")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && matches!(
                url.path(),
                "/recaptcha/enterprise/anchor" | "/recaptcha/enterprise/bframe"
            ))
}

fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value[name]
        .as_str()
        .filter(|s| !s.is_empty())
        .with_context(|| format!("缺少欄位 {name}"))
}

fn game_path(config: &Value) -> Result<&Path> {
    Ok(Path::new(field(&config["game"], "gamePath")?))
}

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

fn ffxiv_pid() -> Option<u32> {
    find_ffxiv_pid(0)
}

fn find_ffxiv_pid(expected: u32) -> Option<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    system
        .processes()
        .iter()
        .filter_map(|(pid, process)| {
            if expected != 0 && expected != pid.as_u32() {
                return None;
            }
            let game_name = |value: &std::ffi::OsStr| {
                let value = value.to_string_lossy();
                value.rsplit(['/', '\\']).next().is_some_and(|name| {
                    name.eq_ignore_ascii_case("ffxiv_dx11.exe")
                        || name.eq_ignore_ascii_case("ffxiv_dx11")
                })
            };
            (game_name(process.name()) || process.cmd().iter().take(3).any(|arg| game_name(arg)))
                .then(|| pid.as_u32())
        })
        .max()
}

fn dispatch_route(
    state: &Desktop,
    window: &WebviewWindow,
    message: &Message,
    channel: &Channel<Value>,
    cancel: &AtomicBool,
) -> Result<(u16, Value)> {
    let raw_path = message.path.as_deref().context("缺少命令路徑")?;
    anyhow::ensure!(raw_path.starts_with("/api/"), "無效的命令路徑");
    let url = reqwest::Url::parse(&format!("http://ipc.invalid{raw_path}"))?;
    let path = url.path().trim_end_matches('/');
    let method = message.method.as_deref().unwrap_or("GET");
    let body = &message.body;
    let root = &state.root;
    let mut event = |name: &str, data| message.send(channel, "event", 200, Some(name), data);
    let requested_profile = url
        .query_pairs()
        .find(|(k, _)| k == "profile")
        .map(|(_, v)| v.into_owned());
    let profile = || {
        requested_profile
            .clone()
            .map_or_else(|| config::active(root), Ok)
    };
    let prerelease = || -> Result<bool> {
        match url
            .query_pairs()
            .find(|(key, _)| key == "useLatestPreRelease")
        {
            Some((_, value)) => Ok(value.parse::<bool>()?),
            None => Ok(state.current_config()?["dalamud"]["useLatestPreRelease"]
                .as_bool()
                .unwrap_or(false)),
        }
    };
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
        ("POST", "/api/storage/save" | "/api/storage/load" | "/api/storage/delete") => {
            let file = config::storage_path(root, field(body, "type")?)?;
            let _guard = state.config_write.lock().unwrap();
            match path {
                "/api/storage/save" => {
                    config::write(&file, &body["data"])?;
                    json!({"success":true})
                }
                "/api/storage/load" => json!({"success":true,"data":config::read(&file)?}),
                _ => {
                    if file.exists() {
                        fs::remove_file(file)?;
                    }
                    json!({"success":true})
                }
            }
        }
        ("GET", "/api/config") => ok(config::load(root, &profile()?)?),
        ("GET", "/api/config/global") => ok(config::global(root)?),
        ("GET", "/api/config/profiles") => ok(config::profiles(root)?),
        ("GET", "/api/config/path") => {
            ok(json!({"path":config::profile_dir(root,&profile()?)?.join("config.json")}))
        }
        ("PUT", "/api/config/dalamud") => {
            let Some(enabled) = body["enabled"].as_bool() else {
                return Ok((
                    400,
                    json!({"success":false,"error":{"code":"CONFIG_INVALID","message":"Dalamud 啟用狀態必須為布林值"}}),
                ));
            };
            let _guard = state.config_write.lock().unwrap();
            let value = config::set_dalamud_enabled(root, enabled)?;
            state.broadcast("config-updated", value.clone());
            ok(value)
        }
        ("PUT", "/api/config/global") => {
            let valid = body.as_object().is_some_and(|fields| {
                fields.iter().all(|(field, value)| match field.as_str() {
                    "gamePath" => value.is_string(),
                    "developmentMode" | "enablePreRelease" | "showDalamudTab" => value.is_boolean(),
                    _ => false,
                })
            }) && body["gamePath"]
                .as_str()
                .is_some_and(|game| game.is_empty() || Path::new(game).is_absolute());
            if !valid {
                return Ok((
                    400,
                    json!({"success":false,"error":{"code":"CONFIG_INVALID","message":"全域設定欄位無效，遊戲目錄必須為空或絕對路徑"}}),
                ));
            }
            let _guard = state.config_write.lock().unwrap();
            config::write(&root.join("global.json"), body)?;
            state.broadcast("config-updated", state.current_config()?);
            ok(body.clone())
        }
        ("PUT" | "PATCH", "/api/config") => {
            let patch = method == "PATCH";
            let update = match config::validate_profile_update(body, patch) {
                Ok(update) => update,
                Err(error) => {
                    return Ok((
                        400,
                        json!({"success":false,"error":{"code":"CONFIG_INVALID","message":error.to_string()}}),
                    ));
                }
            };
            let _guard = state.config_write.lock().unwrap();
            let name = profile()?;
            let value = config::save_profile_update(root, &name, update, patch)?;
            if name == config::active(root)? {
                state.broadcast("config-updated", value.clone());
            }
            ok(value)
        }
        ("POST", "/api/config/reset") => {
            let _guard = state.config_write.lock().unwrap();
            let name = profile()?;
            config::write(
                &config::profile_dir(root, &name)?.join("config.json"),
                &config::defaults(),
            )?;
            ok(config::load(root, &name)?)
        }
        ("POST", "/api/config/profiles") => {
            let _guard = state.config_write.lock().unwrap();
            config::create_profile(
                root,
                field(body, "name")?,
                body["copyDefault"].as_bool().unwrap_or(false),
            )?;
            ok(config::profiles(root)?)
        }
        ("POST", "/api/config/profiles/switch") => {
            let _guard = state.config_write.lock().unwrap();
            config::switch(root, field(body, "name")?)?;
            ok(state.current_config()?)
        }
        ("DELETE", path) if path.starts_with("/api/config/profiles/") => {
            let _guard = state.config_write.lock().unwrap();
            let name = &path["/api/config/profiles/".len()..];
            anyhow::ensure!(name != "default", "無法刪除預設設定檔");
            let target = config::profile_dir(root, name)?;
            if name == config::active(root)? {
                config::switch(root, "default")?;
            }
            if target.exists() {
                fs::remove_dir_all(target)?;
            }
            ok(config::profiles(root)?)
        }
        ("POST", "/api/events/broadcast") => {
            state.broadcast(field(body, "eventName")?, body["data"].clone());
            Value::Null
        }
        ("GET", "/api/dalamud/status") => ok(dalamud::status(&state.http, root, prerelease()?)),
        ("GET", "/api/dalamud/paths") => {
            ok(dalamud::paths(root, &config::active(root)?, prerelease()?)?)
        }
        ("GET", "/api/dalamud/update-stream") => {
            anyhow::ensure!(message.kind == "stream", "Dalamud 更新需要進度通道");
            let _guard = UpdateGuard::claim(&state.dalamud_updating, "Dalamud 更新正在執行")?;
            dalamud::install(&state.http, root, prerelease()?, cancel, event)?;
            Value::Null
        }
        ("GET", "/api/discord-rpc/status") => ok(discord::status(root)),
        ("POST", "/api/discord-rpc/install") => ok(discord::install(root)?),
        ("POST", "/api/discord-rpc/remove") => ok(discord::remove(root)?),
        ("GET", "/api/environment/initialize") => {
            anyhow::ensure!(message.kind == "stream", "環境初始化需要進度通道");
            let _guard = UpdateGuard::claim(&state.environment_preparing, "遊戲環境正在準備")?;
            if let Err(error) = game::environment::initialize(
                &state.http,
                root,
                &state.current_config()?,
                cancel,
                &mut event,
            ) {
                if let Some(error) = error.downcast_ref::<game::environment::EnvironmentError>() {
                    event(
                        "error",
                        json!({"errorMessageKey":error.key,"code":error.code,"message":error.to_string()}),
                    );
                } else if cancel.load(Ordering::Acquire) {
                    event("cancelled", json!({"message":"已取消環境準備"}));
                } else {
                    return Err(error);
                }
            }
            Value::Null
        }
        ("POST", "/api/environment/install-rosetta") => game::environment::install_rosetta()?,
        ("POST", "/api/environment/restart") => {
            anyhow::ensure!(
                game::environment::rosetta_available(),
                "Rosetta 尚未準備完成"
            );
            let app = window.app_handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                app.restart();
            });
            ok(Value::Null)
        }
        ("POST", "/api/wine/apply-settings") => {
            game::environment::apply_settings(root, &state.current_config()?)?
        }
        ("POST", route)
            if route.starts_with("/api/wine/launch/")
                || route.starts_with("/api/environment/launch-tool/") =>
        {
            game::environment::launch_tool(
                root,
                &state.current_config()?,
                route.rsplit('/').next().unwrap(),
            )?
        }
        ("GET", "/api/news") => ok(news::fetch(&state.http)?),
        ("GET", "/api/update/version") => {
            ok(update::versions(game_path(&state.current_config()?)?)?)
        }
        ("GET", "/api/update/check") => {
            let mut pending = state.launcher_update.lock().unwrap();
            if pending.is_none()
                && let (Some(endpoint), Some(pubkey)) = (
                    option_env!("XIVTC_RUST_UPDATE_ENDPOINT").filter(|value| !value.is_empty()),
                    option_env!("XIVTC_RUST_UPDATE_PUBKEY").filter(|value| !value.is_empty()),
                )
            {
                let updater = window
                    .updater_builder()
                    .endpoints(vec![endpoint.parse()?])?
                    .pubkey(pubkey)
                    .timeout(Duration::from_secs(30))
                    .build()?;
                *pending =
                    tauri::async_runtime::block_on(updater.check())?.map(|update| (update, None));
            }
            ok(match pending.as_ref() {
                Some((update, _)) => {
                    json!({"updateAvailable":true,"version":update.version,"releaseNotes":update.body})
                }
                None => json!({"updateAvailable":false}),
            })
        }
        ("POST", "/api/update/download") => {
            let mut pending = state.launcher_update.lock().unwrap();
            let (update, bytes) = pending.as_mut().context("請先檢查啟動器更新。")?;
            if bytes.is_none() {
                let started = Instant::now();
                let mut received = 0u64;
                *bytes = Some(tauri::async_runtime::block_on(update.download(|chunk, total| {
                    received += chunk as u64;
                    let percent = total.filter(|total| *total > 0)
                        .map_or(0., |total| (received as f64 / total as f64 * 100.).min(99.));
                    state.broadcast("app-update:download-progress", json!({
                        "percent":percent,"bytesPerSecond":received as f64 / started.elapsed().as_secs_f64().max(0.001)
                    }));
                }, || {}))?);
            }
            state.broadcast(
                "app-update:download-progress",
                json!({"percent":100,"bytesPerSecond":0}),
            );
            ok(Value::Null)
        }
        ("POST", "/api/update/install") => {
            let pending = state.launcher_update.lock().unwrap();
            let (update, bytes) = pending.as_ref().context("請先檢查啟動器更新。")?;
            let bytes = bytes.as_ref().context("請先下載啟動器更新。")?;
            let mut child = state.child.lock().unwrap();
            if let Some(existing) = child.as_mut() {
                anyhow::ensure!(existing.try_wait()?.is_some(), "請先關閉執行中的 FFXIV");
            }
            anyhow::ensure!(ffxiv_pid().is_none(), "請先關閉執行中的 FFXIV");
            let _guard = UpdateGuard::claim(&state.updating, "遊戲更新正在執行")?;
            update.install(bytes)?;
            let app = window.app_handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                app.restart();
            });
            ok(Value::Null)
        }
        ("GET", "/api/update/install") => {
            anyhow::ensure!(message.kind == "stream", "遊戲更新需要進度通道");
            let selected = state.current_config()?;
            let game = game_path(&selected)?;
            if let Some((_, path)) = url.query_pairs().find(|(k, _)| k == "gamePath") {
                anyhow::ensure!(Path::new(path.as_ref()) == game, "遊戲目錄已變更");
            }
            let mut child = state.child.lock().unwrap();
            if let Some(existing) = child.as_mut() {
                anyhow::ensure!(existing.try_wait()?.is_some(), "遊戲仍在執行");
            }
            anyhow::ensure!(ffxiv_pid().is_none(), "請先關閉執行中的 FFXIV");
            let _guard = UpdateGuard::claim(&state.updating, "遊戲更新正在執行")?;
            drop(child);
            let result = update::install(&state.http, game, cancel, event);
            if let Err(error) = result {
                if cancel.load(Ordering::Acquire) {
                    event("cancelled", json!({"message":"已取消更新"}));
                } else {
                    return Err(error);
                }
            }
            Value::Null
        }
        ("POST", "/api/auth/login") => ok(game::login(&game::login_client()?, body)?),
        ("POST", "/api/game/launch" | "/api/game/fake-launch") => {
            let mut child = state.child.lock().unwrap();
            anyhow::ensure!(!state.updating.load(Ordering::Acquire), "遊戲更新正在執行");
            if let Some(existing) = child.as_mut() {
                anyhow::ensure!(existing.try_wait()?.is_some(), "遊戲已在執行中");
            }
            anyhow::ensure!(ffxiv_pid().is_none(), "遊戲已在執行中");
            let config = state.current_config()?;
            let profile = config::active(root)?;
            let mut launch_config = config.clone();
            launch_config["activeProfile"] = json!(profile);
            let request = if path.ends_with("fake-launch") {
                json!({"sessionId":"0"})
            } else {
                body.clone()
            };
            if cfg!(target_os = "macos")
                && launch_config["discordRpc"]["enabled"].as_bool() == Some(true)
            {
                let _ = discord::refresh_ipc_path(root);
            }
            let mut launched = game::launch(game_path(&config)?, root, &launch_config, &request)?;
            *child = None;
            state.external_game_pid.store(0, Ordering::Release);
            let entrypoint = launch_config["dalamud"]["enabled"].as_bool() == Some(true)
                && launch_config["dalamud"]["useEntryPoint"]
                    .as_bool()
                    .unwrap_or(true);
            if entrypoint && cfg!(any(target_os = "macos", target_os = "windows")) {
                let deadline = Instant::now() + Duration::from_secs(30);
                let mut status = launched.try_wait()?;
                while status.is_none()
                    && Instant::now() < deadline
                    && !cancel.load(Ordering::Acquire)
                {
                    std::thread::sleep(Duration::from_millis(100));
                    status = launched.try_wait()?;
                }
                if status.is_none() {
                    std::thread::spawn(move || {
                        let _ = launched.wait();
                    });
                }
                anyhow::ensure!(!cancel.load(Ordering::Acquire), "已取消等待 Dalamud 啟動");
                if cfg!(windows) {
                    anyhow::ensure!(
                        status.is_some_and(|status| status.success()),
                        "Dalamud Injector 啟動失敗或逾時"
                    );
                }
                for _ in 0..10 {
                    anyhow::ensure!(!cancel.load(Ordering::Acquire), "已取消等待遊戲程序");
                    if let Some(pid) = ffxiv_pid() {
                        state.external_game_pid.store(pid, Ordering::Release);
                        return Ok((200, ok(json!({"processId":pid}))));
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                anyhow::ensure!(!cfg!(windows), "找不到 Dalamud 啟動的遊戲程序");
                return Ok((200, ok(json!({"processId":0}))));
            }
            let pid = launched.id();
            *child = Some(launched);
            ok(json!({"processId":pid}))
        }
        ("GET", "/api/game/status") => {
            let mut child = state.child.lock().unwrap();
            let tracked = if let Some(child) = child.as_mut() {
                child.try_wait()?.is_none().then(|| child.id())
            } else {
                None
            };
            let expected = state.external_game_pid.load(Ordering::Acquire);
            let process = tracked.or_else(|| find_ffxiv_pid(expected));
            ok(json!({"isRunning":process.is_some(),"processId":process}))
        }
        ("GET", "/api/game/wait-exit") => {
            let mut exit = None;
            let expected = state.external_game_pid.load(Ordering::Acquire);
            loop {
                anyhow::ensure!(!cancel.load(Ordering::Acquire), "已取消等待遊戲結束");
                let has_child = {
                    let mut child = state.child.lock().unwrap();
                    if let Some(existing) = child.as_mut()
                        && let Some(status) = existing.try_wait()?
                    {
                        exit = Some(status.code().unwrap_or(-1));
                        *child = None;
                    }
                    child.is_some()
                };
                if !has_child && find_ffxiv_pid(expected).is_none() {
                    if expected != 0 {
                        let _ = state.external_game_pid.compare_exchange(
                            expected,
                            0,
                            Ordering::AcqRel,
                            Ordering::Relaxed,
                        );
                    }
                    break ok(json!({"exitCode":exit.unwrap_or(0)}));
                }
                std::thread::sleep(Duration::from_millis(400));
            }
        }
        _ => {
            return Ok((
                501,
                json!({"success":false,"error":{"code":"NOT_IMPLEMENTED","message":format!("Rust 後端尚未移植 {method} {path}")}}),
            ));
        }
    };
    Ok((200, response))
}

struct UpdateGuard<'a>(&'a AtomicBool);

impl<'a> UpdateGuard<'a> {
    fn claim(flag: &'a AtomicBool, reason: &str) -> Result<Self> {
        anyhow::ensure!(
            flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok(),
            "{reason}"
        );
        Ok(Self(flag))
    }
}
impl Drop for UpdateGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[tauri::command]
async fn dispatch(
    window: WebviewWindow,
    state: tauri::State<'_, Arc<Desktop>>,
    message: Message,
    channel: Channel<Value>,
) -> Result<(), String> {
    if window.label() != "main" || !window.url().is_ok_and(|url| trusted_url(&url)) {
        return Err("此頁面無法使用桌面 IPC".into());
    }
    let state = state.inner().clone();
    let key = message.key();
    match message.kind.as_str() {
        "ready" => message.send(&channel, "ready", 200, None, Value::Null),
        "ack" => {}
        "cancel" | "release" => {
            let matches = |candidate: &Key| {
                candidate.0 == key.0 && (message.kind == "release" || candidate.1 == key.1)
            };
            state.subscribers.lock().unwrap().retain(|k, _| !matches(k));
            for (id, flag) in state.pending.lock().unwrap().iter() {
                if matches(id) {
                    flag.store(true, Ordering::Release);
                }
            }
        }
        "stream" if message.path.as_deref() == Some("/api/events/stream") => {
            state
                .subscribers
                .lock()
                .unwrap()
                .insert(key, channel.clone());
            message.send(&channel, "event", 200, Some("open"), Value::Null);
        }
        "request" | "stream" => {
            let cancel = Arc::new(AtomicBool::new(false));
            {
                let mut pending = state.pending.lock().unwrap();
                if pending.contains_key(&key) {
                    return Err("重複的 IPC 訊息識別碼".into());
                }
                pending.insert(key.clone(), cancel.clone());
            }
            let stream = message.kind == "stream";
            if stream {
                message.send(&channel, "event", 200, Some("open"), Value::Null);
            }
            tauri::async_runtime::spawn_blocking(move || {
                let result = dispatch_route(&state,&window,&message,&channel,&cancel);
                state.pending.lock().unwrap().remove(&key);
                let (status, data) = match result {
                    Ok(response) => response,
                    Err(error) => {
                        let (status,code,description) = error.downcast_ref::<game::LoginError>()
                            .map(|e| (e.status,e.code.to_owned(),e.message.clone()))
                            .unwrap_or_else(|| (500,"INTERNAL_ERROR".into(),error.to_string()));
                        if status >= 500 {
                            let _ = state.write_log("ERR", "桌面 IPC 命令執行失敗");
                        }
                        (status,json!({"success":false,"message":description,"error":{"code":code,"message":description}}))
                    }
                };
                message.send(&channel,if stream {"end"} else {"response"},status,None,data);
            }).await.map_err(|err| err.to_string())?;
        }
        _ => return Err("未知的 IPC 訊息".into()),
    }
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol("xivtc", |context, request| {
            use tauri::http::{Response, StatusCode, header};
            if let Ok(url) = reqwest::Url::parse(&request.uri().to_string())
                && url.scheme() == "xivtc"
                && url.host_str() == Some("user.ffxiv.com.tw")
                && matches!(url.path(), "/login.html" | "/settings.html")
                && let Some(asset) = context
                    .app_handle()
                    .asset_resolver()
                    .get(url.path().trim_start_matches('/').into())
            {
                return Response::builder()
                    .header(header::CONTENT_TYPE, asset.mime_type)
                    .body(asset.bytes)
                    .unwrap();
            }
            Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Vec::<u8>::new())
                .unwrap()
        })
        .invoke_handler(tauri::generate_handler![dispatch])
        .setup(|app| {
            let state = Arc::new(Desktop::new()?);
            fs::create_dir_all(&state.root)?;
            if state
                .current_config()
                .is_ok_and(|config| config["launcher"]["developmentMode"].as_bool() == Some(true))
                && let Err(error) =
                    state.write_log("INF", concat!("啟動器版本 ", env!("CARGO_PKG_VERSION")))
            {
                eprintln!("無法寫入後端日誌：{error}");
            }
            if let Err(error) = state.prune_logs() {
                eprintln!("無法清理舊版後端日誌：{error}");
            }
            app.manage(state);
            let os = if cfg!(target_os = "macos") {
                "darwin"
            } else if cfg!(target_os = "windows") {
                "win32"
            } else {
                "linux"
            };
            let page = if cfg!(target_os = "windows") {
                WebviewUrl::External("about:blank".parse()?)
            } else {
                WebviewUrl::CustomProtocol(
                    format!("xivtc://user.ffxiv.com.tw/login.html?platform={os}").parse()?,
                )
            };
            let builder = WebviewWindowBuilder::new(app, "main", page)
                .title("XIV The Calamity")
                .inner_size(910., 682.)
                .center()
                .resizable(false)
                .maximizable(!cfg!(target_os = "macos"))
                .decorations(cfg!(target_os = "macos"))
                .initialization_script(include_str!("bridge.js"))
                .on_navigation(allowed_navigation)
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
            #[cfg(target_os = "macos")]
            let builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
            let _window = builder.build()?;
            #[cfg(target_os = "windows")]
            {
                let assets = app.asset_resolver();
                let login = assets.get("login.html".into()).context("缺少登入頁資源")?;
                let settings = assets
                    .get("settings.html".into())
                    .context("缺少設定頁資源")?;
                windows_origin::open(&_window, login.bytes, settings.bytes)?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("無法啟動 XIVTheCalamity");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captcha_frames_can_navigate_without_desktop_ipc_access() {
        for path in ["anchor", "bframe"] {
            let frame = format!("https://www.google.com/recaptcha/enterprise/{path}?k=site");
            let url = frame.parse().unwrap();
            assert!(allowed_navigation(&url));
            assert!(!trusted_url(&url));
        }
        for url in [
            "http://www.google.com/recaptcha/enterprise/anchor",
            "https://www.google.com:444/recaptcha/enterprise/anchor",
            "https://www.google.com.invalid/recaptcha/enterprise/anchor",
            "https://user@www.google.com/recaptcha/enterprise/anchor",
            "https://www.google.com/search",
        ] {
            assert!(!allowed_navigation(&url.parse().unwrap()));
        }
    }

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
