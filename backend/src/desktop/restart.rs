use anyhow::Result;
use std::{thread, time::Duration};
use tauri::AppHandle;

pub(super) fn restart_after_response(app: &AppHandle) -> Result<()> {
    #[cfg(target_os = "macos")]
    let relaunch_queued = macos::queue_relaunch(app)?;

    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        #[cfg(target_os = "macos")]
        if relaunch_queued {
            app.exit(0);
            return;
        }
        app.restart();
    });
    Ok(())
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{
        os::unix::process::CommandExt,
        path::Path,
        process::{self, Command, Stdio},
    };

    use anyhow::{Context, Result};
    use tauri::{AppHandle, Manager};

    pub(super) fn queue_relaunch(app: &AppHandle) -> Result<bool> {
        let env = app.env();
        let executable = tauri::process::current_binary(&env).context("無法取得啟動器位置")?;
        let Some(bundle) = bundle_path(&executable) else {
            return Ok(false);
        };
        after_exit_command(process::id())
            .args(["/usr/bin/open", "-g"])
            .arg(bundle)
            .arg("--args")
            .args(env.args_os.iter().skip(1))
            .spawn()
            .context("無法安排啟動器重新開啟")?;
        Ok(true)
    }

    fn bundle_path(executable: &Path) -> Option<&Path> {
        let macos = executable.parent()?;
        let contents = macos.parent()?;
        let bundle = contents.parent()?;
        (macos.file_name()? == "MacOS"
            && contents.file_name()? == "Contents"
            && bundle.extension()?.eq_ignore_ascii_case("app"))
        .then_some(bundle)
    }

    fn after_exit_command(pid: u32) -> Command {
        let mut command = Command::new("/bin/sh");
        // LaunchServices 必須等舊實例退出，才能沿用原本的 Dock 圖示。
        command
            .args([
                "-c",
                r#"
while kill -0 "$1" 2>/dev/null; do /bin/sleep 0.1; done
shift
exec "$@"
"#,
                "xivtc-relaunch",
            ])
            .arg(pid.to_string())
            .current_dir("/")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{thread, time::Duration};

        #[test]
        fn only_relaunches_app_bundles() {
            let bundle = Path::new("/Applications/XIV The Calamity.app");
            let executable = bundle.join("Contents/MacOS/xivthecalamity");
            assert_eq!(bundle_path(&executable), Some(bundle));
            assert_eq!(bundle_path(Path::new("/tmp/release/xivthecalamity")), None);
        }

        #[test]
        fn relaunch_waits_until_the_previous_process_exits() {
            let temp = tempfile::tempdir().unwrap();
            let marker = temp.path().join("app relaunched");
            let mut previous = Command::new("/bin/sleep").arg("5").spawn().unwrap();
            let mut relaunch = after_exit_command(previous.id())
                .arg("/usr/bin/touch")
                .arg(&marker)
                .spawn()
                .unwrap();

            thread::sleep(Duration::from_millis(250));
            assert!(relaunch.try_wait().unwrap().is_none());
            assert!(!marker.exists());
            previous.kill().unwrap();
            previous.wait().unwrap();
            assert!(relaunch.wait().unwrap().success());
            assert!(marker.is_file());
        }
    }
}
