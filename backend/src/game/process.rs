pub fn ffxiv_pid() -> Option<u32> {
    find_ffxiv_pid(0)
}

pub fn find_ffxiv_pid(expected: u32) -> Option<u32> {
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
