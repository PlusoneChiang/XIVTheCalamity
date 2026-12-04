#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod desktop;

fn main() {
    #[cfg(target_os = "macos")]
    {
        use xivthecalamity::{config, platform};
        let alias = (|| -> anyhow::Result<_> {
            let root = config::root()?;
            platform::prepare_home_alias(&config::load(&root, &config::active(&root)?)?)
        })();
        match alias {
            Ok(Some((home, alias))) => {
                // 在建立 Tauri 和 HTTP 執行緒前設定程序環境。
                unsafe {
                    std::env::set_var("XIV_REAL_HOME", home);
                    std::env::set_var("XIV_HOME_ALIAS", &alias);
                    std::env::set_var("XIV_USE_HOME_ALIAS", "1");
                    std::env::set_var("HOME", alias);
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("無法準備 Home Alias：{error}"),
        }
    }
    desktop::run();
}
