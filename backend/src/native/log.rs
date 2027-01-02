use std::{fs, io::Write};
pub(super) fn write(root: &std::path::Path, level: &str, message: &str) -> std::io::Result<()> {
    let now = chrono::Local::now();
    let logs = root.join("logs");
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
        prune_logs(root)?;
    }
    Ok(())
}

fn prune_logs(root: &std::path::Path) -> std::io::Result<()> {
    let directory = root.join("logs");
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

// Only pass operation names, timings, flags and numeric results, never request data or errors.
pub(super) fn debug(root: &std::path::Path, enabled: bool, message: impl std::fmt::Display) {
    if enabled {
        let _ = write(root, "DEBUG", &message.to_string());
    }
}

#[test]
fn debug_logging_is_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    debug(root, false, "skipped");
    assert!(!root.join("logs").exists());
    debug(root, true, "enabled");
    debug(root, false, "skipped");
    let file = fs::read_dir(root.join("logs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let lines = fs::read_to_string(file.path()).unwrap();
    assert!(lines.contains("[DEBUG] [Rust] enabled"));
    assert!(!lines.contains("skipped"));
}
