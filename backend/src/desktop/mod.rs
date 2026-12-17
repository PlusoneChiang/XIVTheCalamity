mod commands;
mod ipc;
mod restart;
mod window;
#[cfg(target_os = "windows")]
mod windows_origin;

use anyhow::Result;
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::PathBuf,
    process::Child,
    sync::{Arc, Mutex, atomic::AtomicBool},
    time::Duration,
};
use tauri::ipc::Channel;
use tauri_plugin_updater::Update;
use xivthecalamity::{config, game::process::GameProcess};

use ipc::Key;

pub(super) use window::run;

struct Desktop {
    root: PathBuf,
    main_window_shown: Mutex<bool>,
    http: Client,
    games: Mutex<HashMap<String, TrackedGame>>,
    subscribers: Mutex<HashMap<Key, Channel<Value>>>,
    pending: Mutex<HashMap<Key, Arc<AtomicBool>>>,
    config_write: Mutex<()>,
    updating: AtomicBool,
    dalamud_updating: AtomicBool,
    environment_preparing: AtomicBool,
    launcher_update: Mutex<Option<(Update, Option<Vec<u8>>)>>,
}

enum TrackedGame {
    Child(Child),
    Benchmark(xivthecalamity::game::benchmark::BenchmarkRun),
    External(GameProcess),
}

impl TrackedGame {
    fn pid(&self) -> u32 {
        match self {
            Self::Child(child) => child.id(),
            Self::Benchmark(run) => run.child.id(),
            Self::External(process) => process.pid,
        }
    }

    fn exit_code(&mut self) -> std::io::Result<Option<i32>> {
        match self {
            Self::Benchmark(run) => run.exit_code(),
            Self::Child(child) => Ok(child.try_wait()?.map(|status| status.code().unwrap_or(-1))),
            Self::External(process) => Ok((!process.is_running()).then_some(0)),
        }
    }
}

impl Desktop {
    fn new() -> Result<Self> {
        Ok(Self {
            root: config::root()?,
            main_window_shown: Mutex::new(false),
            http: Client::builder()
                .user_agent("XIVTheCalamity")
                .connect_timeout(Duration::from_secs(20))
                .build()?,
            games: Mutex::new(HashMap::new()),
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
