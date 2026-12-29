use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use xivthecalamity::{
    config, dalamud, discord,
    game::{
        self,
        process::{await_dalamud, ffxiv_uses_installation, launch_id},
        update,
    },
    platform::environment,
};

fn game_path(config: &Value) -> Result<&Path> {
    config["game"]["gamePath"]
        .as_str()
        .filter(|path| !path.trim().is_empty())
        .map(Path::new)
        .context("請先設定遊戲目錄")
}

fn check_cancelled(cancel: &AtomicBool) -> Result<()> {
    ensure!(!cancel.load(Ordering::Acquire), "操作已取消");
    Ok(())
}

#[derive(Clone, Debug)]
pub(super) enum Stage {
    Wine(Value),
    Preparing(&'static str, Option<f32>),
    Starting,
    Running,
}

impl Stage {
    pub fn is_update(&self) -> bool {
        matches!(self, Self::Preparing(..) | Self::Wine(_))
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct DalamudCheck {
    enabled: bool,
    preview: bool,
    failed: [bool; 2],
    pub pending: bool,
}

impl DalamudCheck {
    fn preview_channel(config: &Value) -> bool {
        config["launcher"]["developmentMode"] == true
            && config["dalamud"]["useLatestPreRelease"] == true
    }

    pub fn reload(&mut self, config: &Value, game_running: bool) {
        let enabled = config["dalamud"]["enabled"] == true;
        self.preview = Self::preview_channel(config);
        self.pending = enabled
            && !game_running
            && !self.failed[self.preview as usize]
            && (self.pending || !self.enabled);
        self.enabled = enabled;
    }

    fn apply_to_launch(&self, config: &mut Value) {
        if self.failed[Self::preview_channel(config) as usize] {
            config["dalamud"]["enabled"] = json!(false);
        }
    }

    pub fn begin(&mut self) {
        self.pending = false;
        self.failed[self.preview as usize] = true;
    }

    pub fn complete(&mut self) {
        self.failed[self.preview as usize] = false;
    }
}

pub(super) enum Action {
    Dalamud,
    Wine,
    Prepare,
    Test,
    Play(String, Instant),
}

impl Action {
    fn initial_stage(&self) -> Stage {
        match self {
            Self::Test | Self::Play(..) => Stage::Starting,
            Self::Dalamud => Stage::Preparing("正在更新 Dalamud", None),
            Self::Prepare | Self::Wine => Stage::Preparing("正在準備遊戲環境", None),
        }
    }
}

pub(super) enum Outcome {
    DalamudReady,
    Prepared {
        game_updated: bool,
        completion: Option<(&'static str, Instant)>,
    },
    Exited(i32),
}

pub(super) struct Job {
    pub test_launch: bool,
    stage: Arc<Mutex<Stage>>,
    cancel: Arc<AtomicBool>,
    pub handle: thread::JoinHandle<Result<Outcome>>,
}

impl Job {
    pub fn start(action: Action, dalamud_check: DalamudCheck) -> std::io::Result<Self> {
        let test_launch = matches!(action, Action::Test);
        let stage = Arc::new(Mutex::new(action.initial_stage()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (state, stop) = (stage.clone(), cancel.clone());
        let handle =
            thread::Builder::new().spawn(move || run(action, dalamud_check, &stop, &state))?;
        Ok(Self {
            test_launch,
            stage,
            cancel,
            handle,
        })
    }
    pub fn stage(&self) -> Stage {
        self.stage.lock().unwrap().clone()
    }
    pub fn observe(&self, previous: &mut Option<Job>) -> Stage {
        let stage = self.stage();
        // A failed launch must not replace the last successfully started game.
        if matches!(stage, Stage::Running)
            && let Some(old) = previous.take()
        {
            old.cancel.store(true, Ordering::Release);
        }
        stage
    }
    pub fn cancel(&self) {
        let stage = self.stage.lock().unwrap();
        if stage.is_update() {
            self.cancel.store(true, Ordering::Release);
        }
    }
}

fn run(
    action: Action,
    dalamud_check: DalamudCheck,
    cancel: &AtomicBool,
    state: &Mutex<Stage>,
) -> Result<Outcome> {
    check_cancelled(cancel)?;
    if let Action::Play(session, expires) = &action {
        ensure!(!session.trim().is_empty() && session != "0", "請先登入遊戲");
        ensure!(Instant::now() < *expires, "工作階段已逾時，請重新登入");
    }
    let root = config::root()?;
    let profile = config::active(&root)?;
    let mut config = config::load(&root, &profile)?;
    config["activeProfile"] = json!(profile);
    let debug = config["launcher"]["developmentMode"] == true;
    let started = Instant::now();
    let operation = match action {
        Action::Dalamud => "dalamud",
        Action::Wine => "wine",
        Action::Prepare => "prepare",
        Action::Test => "test",
        Action::Play(..) => "play",
    };
    if matches!(action, Action::Play(..) | Action::Test) {
        dalamud_check.apply_to_launch(&mut config);
    }
    let prerelease = DalamudCheck::preview_channel(&config);
    super::log::debug(
        &root,
        debug,
        format_args!(
            "Game worker: action={operation} dalamud={} prerelease={prerelease}",
            config["dalamud"]["enabled"] == true
        ),
    );
    let client = || {
        Client::builder()
            .user_agent("XIVTheCalamity")
            .connect_timeout(Duration::from_secs(20))
            .build()
    };
    let initialize = |client: &Client| -> Result<_> {
        let key = environment::initialize(client, &root, &config, cancel, &mut |kind, data| {
            if kind == "progress" {
                *state.lock().unwrap() = Stage::Wine(data);
            }
        })?;
        check_cancelled(cancel)?;
        Ok((!cfg!(windows)).then(|| (key, Instant::now())))
    };
    if matches!(action, Action::Wine) {
        if let Ok(path) = game_path(&config) {
            while ffxiv_uses_installation(path)? {
                *state.lock().unwrap() = Stage::Preparing("等待遊戲結束後切換 Wine...", None);
                thread::sleep(Duration::from_millis(500));
                check_cancelled(cancel)?;
            }
        }
        return Ok(Outcome::Prepared {
            game_updated: false,
            completion: initialize(&client()?)?,
        });
    }
    let path = game_path(&config)?;
    game::validate_game_directory(path)
        .map_err(|_| anyhow::anyhow!("請在設定中選擇有效的遊戲目錄"))?;
    let path = path.canonicalize().context("找不到遊戲目錄")?;
    if matches!(action, Action::Prepare | Action::Dalamud) {
        let mut event = |_: &str, data: Value| {
            if let Some(percent) = data["percentage"].as_f64()
                && let Stage::Preparing(_, progress) = &mut *state.lock().unwrap()
            {
                *progress = Some((percent as f32 / 100.).clamp(0., 1.));
            }
        };
        let in_use = ffxiv_uses_installation(&path)?;
        if matches!(action, Action::Dalamud) {
            // Both hook channels share runtime and assets with running games.
            if in_use || config["dalamud"]["enabled"] != true {
                return Ok(Outcome::DalamudReady);
            }
            dalamud::install(&client()?, &root, prerelease, cancel, &mut event)?;
            check_cancelled(cancel)?;
            super::log::debug(
                &root,
                debug,
                format_args!(
                    "Dalamud update completed: elapsed_ms={}",
                    started.elapsed().as_millis()
                ),
            );
            return Ok(Outcome::DalamudReady);
        }
        ensure!(!in_use, "請先關閉正在使用這個遊戲目錄的 FFXIV");
        let client = client()?;
        let completion = initialize(&client)?;
        super::log::debug(
            &root,
            debug,
            format_args!(
                "Environment initialized: elapsed_ms={}",
                started.elapsed().as_millis()
            ),
        );
        *state.lock().unwrap() = Stage::Preparing("正在更新遊戲", None);
        update::install(
            &client,
            &path,
            cancel,
            |installation| {
                ensure!(
                    !ffxiv_uses_installation(installation)?,
                    "請先關閉正在使用這個遊戲目錄的 FFXIV"
                );
                Ok(())
            },
            &mut event,
        )?;

        check_cancelled(cancel)?;
        super::log::debug(
            &root,
            debug,
            format_args!(
                "Game update completed: elapsed_ms={}",
                started.elapsed().as_millis()
            ),
        );
        return Ok(Outcome::Prepared {
            game_updated: true,
            completion,
        });
    }
    let session = match action {
        Action::Wine | Action::Prepare | Action::Dalamud => unreachable!(),
        Action::Test => {
            ensure!(!ffxiv_uses_installation(&path)?, "遊戲正在執行");
            "0".to_owned()
        }
        Action::Play(session, expires) => {
            ensure!(Instant::now() < expires, "工作階段已逾時，請重新登入");
            session
        }
    };
    check_cancelled(cancel)?;
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    environment::ensure_wine_ready(&root, &config)?;
    if cfg!(target_os = "macos") && config["discordRpc"]["enabled"].as_bool() == Some(true) {
        let _ = discord::refresh_ipc_path(&root);
    }
    check_cancelled(cancel)?;
    let id = launch_id();
    let child = game::launch(&path, &root, &config, &json!({"sessionId":session}), &id)?;
    let entrypoint = config["dalamud"]["enabled"].as_bool() == Some(true)
        && config["dalamud"]["useEntryPoint"].as_bool().unwrap_or(true);
    super::log::debug(
        &root,
        debug,
        format_args!(
            "Game process started: entrypoint={entrypoint} elapsed_ms={}",
            started.elapsed().as_millis()
        ),
    );
    if entrypoint && cfg!(any(target_os = "macos", target_os = "windows")) {
        let process = await_dalamud(child, &id, cancel)?;
        *state.lock().unwrap() = Stage::Running;
        while !cancel.load(Ordering::Acquire) && process.is_running() {
            thread::sleep(Duration::from_millis(400));
        }
        return Ok(Outcome::Exited(0));
    }

    let mut child = child;
    *state.lock().unwrap() = Stage::Running;
    // Reap direct children even after the UI has detached from an older launch.
    Ok(Outcome::Exited(child.wait()?.code().unwrap_or(-1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enabling_dalamud_queues_a_check_when_idle() {
        let mut check = DalamudCheck::default();
        let mut cfg = json!({"activeProfile":"default","dalamud":{"enabled":true}});
        check.reload(&cfg, false);
        assert!(check.pending);
        check.begin();
        check.complete();
        cfg["activeProfile"] = json!("second");
        cfg["dalamud"]["useLatestPreRelease"] = json!(true);
        cfg["dalamud"]["safeMode"] = json!(true);
        check.reload(&cfg, false);
        assert!(!check.pending);
        check.reload(&json!({"dalamud":{"enabled":false}}), true);
        assert!(!check.pending && !check.enabled);
        check.reload(&cfg, true);
        assert!(!check.pending);
    }

    #[test]
    fn failed_channel_only_disables_dalamud_for_that_launch_without_retry() {
        let mut check = DalamudCheck::default();
        let mut cfg = json!({"launcher":{"developmentMode":true},"dalamud":{"enabled":true}});
        check.reload(&cfg, false);
        check.begin();
        for preview in [false, true, false] {
            cfg["dalamud"]["useLatestPreRelease"] = json!(preview);
            check.reload(&cfg, false);
            let mut launch = cfg.clone();
            check.apply_to_launch(&mut launch);
            assert_eq!(launch["dalamud"]["enabled"], preview);
            assert_eq!(cfg["dalamud"]["enabled"], true);
            assert!(!check.pending);
            check.reload(&json!({"dalamud":{"enabled":false}}), false);
            if !preview {
                check.reload(&cfg, false);
            }
        }
    }

    #[test]
    fn launches_never_start_in_the_update_stage() {
        assert!(matches!(
            Action::Play("test".into(), Instant::now()).initial_stage(),
            Stage::Starting
        ));
        assert!(matches!(Action::Test.initial_stage(), Stage::Starting));
        assert!(matches!(
            Action::Prepare.initial_stage(),
            Stage::Preparing(..)
        ));
    }

    #[test]
    fn only_a_successful_launch_replaces_the_previous_monitor() {
        let job = |stage| Job {
            test_launch: false,
            stage: Arc::new(Mutex::new(stage)),
            cancel: Arc::new(AtomicBool::new(false)),
            handle: thread::spawn(|| Ok(Outcome::Exited(0))),
        };
        let mut previous = Some(job(Stage::Running));
        let old_stop = previous.as_ref().unwrap().cancel.clone();
        let next = job(Stage::Starting);
        assert!(!next.observe(&mut previous).is_update());
        assert!(!old_stop.load(Ordering::Acquire));
        *next.stage.lock().unwrap() = Stage::Running;
        assert!(!next.observe(&mut previous).is_update());
        assert!(previous.is_none());
        assert!(old_stop.load(Ordering::Acquire));
        assert!(!next.cancel.load(Ordering::Acquire));
    }

    #[test]
    fn cancelled_preparation_exits_before_reading_settings() {
        let result = run(
            Action::Play("test".into(), Instant::now()),
            DalamudCheck::default(),
            &AtomicBool::new(true),
            &Mutex::new(Stage::Starting),
        );
        assert_eq!(result.err().unwrap().to_string(), "操作已取消");
    }

    #[test]
    fn expired_session_stops_before_updates() {
        let result = run(
            Action::Play("test".into(), Instant::now()),
            DalamudCheck::default(),
            &AtomicBool::new(false),
            &Mutex::new(Stage::Starting),
        );
        assert_eq!(
            result.err().unwrap().to_string(),
            "工作階段已逾時，請重新登入"
        );
    }

    #[test]
    fn a_placeholder_session_cannot_start_the_game() {
        let result = run(
            Action::Play("0".into(), Instant::now()),
            DalamudCheck::default(),
            &AtomicBool::new(false),
            &Mutex::new(Stage::Starting),
        );
        assert_eq!(result.err().unwrap().to_string(), "請先登入遊戲");
    }
}
