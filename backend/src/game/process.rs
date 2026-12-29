use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use sysinfo::{
    Pid, Process, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind,
};

pub const GAME_LAUNCH_ID: &str = "XIVTC_GAME_LAUNCH_ID";

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GameProcess {
    pub pid: u32,
    started_at: u64,
}

impl GameProcess {
    pub fn is_running(self) -> bool {
        let mut system = System::new();
        let pid = Pid::from_u32(self.pid);
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing(),
        );
        system
            .process(pid)
            .is_some_and(|process| process.start_time() == self.started_at && is_alive(process))
    }
}

pub fn await_dalamud(
    mut launched: std::process::Child,
    launch_id: &str,
    cancel: &std::sync::atomic::AtomicBool,
) -> anyhow::Result<GameProcess> {
    use std::{
        sync::atomic::Ordering,
        time::{Duration, Instant},
    };
    let launcher_pid = launched.id();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut status = launched.try_wait()?;
    let mut tracked = None;
    while status.is_none() && Instant::now() < deadline && !cancel.load(Ordering::Acquire) {
        if tracked.is_none() {
            tracked = find_launched_game(launcher_pid, launch_id);
        }
        std::thread::sleep(Duration::from_millis(250));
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
        if let Some(process) = tracked.or_else(|| find_launched_game(launcher_pid, launch_id)) {
            return Ok(process);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    anyhow::bail!("無法辨認此次 Dalamud 啟動的遊戲程序");
}

pub fn launch_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}-{}", std::process::id(), now.as_nanos())
}

pub fn ffxiv_uses_installation(installation: &Path) -> io::Result<bool> {
    let executable = match fs::canonicalize(installation.join("game/ffxiv_dx11.exe")) {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let mut system = process_snapshot();
    let candidates: Vec<_> = system
        .processes()
        .values()
        .filter(|process| is_ffxiv(process))
        .map(Process::pid)
        .collect();
    if candidates.is_empty() {
        return Ok(false);
    }
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&candidates),
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cwd(UpdateKind::Always),
    );
    Ok(candidates
        .into_iter()
        .filter_map(|pid| system.process(pid))
        .any(|process| {
            let reported_image = process.exe().filter(|path| is_game_name(path.as_os_str()));
            let command_image = process
                .cmd()
                .iter()
                .take(3)
                .filter(|argument| is_game_name(argument))
                .find_map(|argument| host_game_path(argument));
            let image = reported_image
                .map(Path::to_path_buf)
                .or(command_image)
                .or_else(|| process.cwd().map(|cwd| cwd.join("ffxiv_dx11.exe")));
            is_alive(process)
                && image.and_then(|path| fs::canonicalize(path).ok()).as_ref() == Some(&executable)
        }))
}

fn host_game_path(argument: &OsStr) -> Option<PathBuf> {
    let path = Path::new(argument);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    #[cfg(unix)]
    {
        let path = argument.to_string_lossy();
        let (drive, rest) = path.split_once(':')?;
        if drive.eq_ignore_ascii_case("z") && rest.starts_with(['/', '\\']) {
            return Some(PathBuf::from(rest.replace('\\', "/")));
        }
    }
    None
}

pub fn find_launched_game(launcher_pid: u32, launch_id: &str) -> Option<GameProcess> {
    let root = Pid::from_u32(launcher_pid);
    let mut system = process_snapshot();
    let candidates: Vec<_> = system
        .processes()
        .values()
        .filter(|process| is_ffxiv(process))
        .map(Process::pid)
        .collect();
    if candidates.is_empty() {
        return None;
    }
    // Wine may reparent the game after the injector exits. Check the launch marker
    // for candidates only, without reading unrelated process environments.
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&candidates),
        true,
        ProcessRefreshKind::nothing().with_environ(UpdateKind::Always),
    );
    let marker = format!("{GAME_LAUNCH_ID}={launch_id}");
    candidates
        .into_iter()
        .filter_map(|pid| system.process(pid))
        .filter(|process| {
            is_alive(process)
                && (process
                    .environ()
                    .iter()
                    .any(|entry| entry == OsStr::new(&marker))
                    || descends_from(&system, process, root))
        })
        .max_by_key(|process| (is_game_name(process.name()), process.pid()))
        .map(|process| GameProcess {
            pid: process.pid().as_u32(),
            started_at: process.start_time(),
        })
}

fn process_snapshot() -> System {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    system
}

fn descends_from(system: &System, process: &Process, root: Pid) -> bool {
    let mut parent = process.parent();
    // Allow for Wine wrappers, but bound the walk if process IDs change during a snapshot.
    for _ in 0..16 {
        let Some(pid) = parent else { break };
        if pid == root {
            return true;
        }
        parent = system.process(pid).and_then(Process::parent);
    }
    false
}

fn is_alive(process: &Process) -> bool {
    !matches!(
        process.status(),
        ProcessStatus::Zombie | ProcessStatus::Dead
    )
}

fn is_ffxiv(process: &Process) -> bool {
    is_alive(process)
        && (is_game_name(process.name())
            || process.cmd().iter().take(3).any(|arg| is_game_name(arg)))
}

fn is_game_name(value: &OsStr) -> bool {
    value
        .to_string_lossy()
        .rsplit(['/', '\\'])
        .next()
        .is_some_and(|name| {
            name.eq_ignore_ascii_case("ffxiv_dx11.exe") || name.eq_ignore_ascii_case("ffxiv_dx11")
        })
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{
        process::{Child, Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    struct TestGame(Child);

    impl Drop for TestGame {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    #[ignore = "spawned as a child of the process tracking regression test"]
    fn stay_running() {
        thread::sleep(Duration::from_secs(30));
    }

    #[test]
    fn tracks_the_launch_pid_without_adopting_a_second_process_with_the_same_name() {
        let directory = tempfile::tempdir().unwrap();
        let installation = |name: &str| {
            let root = directory.path().join(name);
            std::fs::create_dir_all(root.join("game")).unwrap();
            std::fs::copy(
                std::env::current_exe().unwrap(),
                root.join("game/ffxiv_dx11.exe"),
            )
            .unwrap();
            root
        };
        let owned_installation = installation("owned");
        let other_installation = installation("other");
        let id = launch_id();
        let spawn = |root: &Path, marker: &str| {
            TestGame(
                Command::new(root.join("game/ffxiv_dx11.exe"))
                    .args(["--ignored", "--exact", "game::process::tests::stay_running"])
                    .env(GAME_LAUNCH_ID, marker)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            )
        };
        let mut owned = spawn(&owned_installation, &id);
        let mut other = spawn(&other_installation, "another-launcher");
        let deadline = Instant::now() + Duration::from_secs(5);
        let tracked = loop {
            if let Some(process) = find_launched_game(owned.0.id(), &id) {
                break process;
            }
            assert!(
                Instant::now() < deadline,
                "the owned game PID was not detected"
            );
            thread::sleep(Duration::from_millis(100));
        };
        assert_eq!(tracked.pid, owned.0.id());
        assert!(tracked.is_running());
        assert!(ffxiv_uses_installation(&owned_installation).unwrap());
        owned.0.kill().unwrap();
        owned.0.wait().unwrap();
        assert!(!tracked.is_running());
        assert!(other.0.try_wait().unwrap().is_none());
        assert!(!ffxiv_uses_installation(&owned_installation).unwrap());
        assert!(ffxiv_uses_installation(&other_installation).unwrap());
        assert!(find_launched_game(owned.0.id(), &id).is_none());
    }
}
