use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use reqwest::Url;
use reqwest::blocking::Client;
use semver::Version;
use serde::Deserialize;
use serde_json::Value;
use std::time::{Duration, Instant};
use std::{
    io::Read,
    path::Path,
    sync::{Arc, Mutex},
    thread::JoinHandle,
};

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GitHubReleaseAsset>,
}

#[derive(Deserialize)]
struct GitHubReleaseAsset {
    name: String,
    browser_download_url: String,
}

fn update_endpoint<'a>(
    stable: Option<&'a str>,
    preview: Option<&'a str>,
    enable_pre_release: bool,
) -> Option<&'a str> {
    preview
        .filter(|url| enable_pre_release && !url.is_empty())
        .or_else(|| stable.filter(|url| !url.is_empty()))
}

fn github_releases(http: &Client, url: &str) -> Result<Vec<GitHubRelease>> {
    let mut releases = Vec::new();
    for page in 1.. {
        let batch: Vec<GitHubRelease> = http
            .get(url)
            .query(&[("per_page", 100), ("page", page)])
            .timeout(Duration::from_secs(30))
            .send()?
            .error_for_status()?
            .json()?;
        let is_last_page = batch.len() < 100;
        releases.extend(batch);
        if is_last_page {
            break;
        }
    }
    Ok(releases)
}

fn github_update_endpoint(
    releases: Vec<GitHubRelease>,
    current: &Version,
    enable_pre_release: bool,
) -> Result<Option<Url>> {
    let mut newest_version = current.clone();
    let mut endpoint = None;
    for release in releases {
        if release.draft || (release.prerelease && !enable_pre_release) {
            continue;
        }
        let filename = if release.prerelease {
            "pre-release.json"
        } else {
            "release.json"
        };
        if let Some(version) = release
            .tag_name
            .strip_prefix('v')
            .and_then(|tag| tag.parse::<Version>().ok())
            && version > newest_version
            && let Some(asset) = release
                .assets
                .into_iter()
                .find(|asset| asset.name == filename)
        {
            newest_version = version;
            endpoint = Some(asset.browser_download_url);
        }
    }
    endpoint
        .map(|url| Url::parse(&url))
        .transpose()
        .context("更新資訊附件網址無效")
}

#[cfg(test)]
mod tests {
    use super::{
        GitHubRelease, GitHubReleaseAsset, Version, github_update_endpoint, update_endpoint,
    };

    fn release(
        version: &str,
        prerelease: bool,
        draft: bool,
        attachment: Option<&str>,
    ) -> GitHubRelease {
        GitHubRelease {
            tag_name: format!("v{version}"),
            draft,
            prerelease,
            assets: attachment
                .into_iter()
                .map(|name| GitHubReleaseAsset {
                    name: name.into(),
                    browser_download_url: format!("https://example.invalid/v{version}/{name}"),
                })
                .collect(),
        }
    }

    fn package(version: &str) -> Version {
        version.parse().unwrap()
    }

    #[test]
    fn update_channel_follows_the_saved_preference() {
        let stable = Some("https://example.invalid/release.json");
        let preview = Some("https://example.invalid/pre-release.json");

        assert_eq!(update_endpoint(stable, preview, true), preview);
        assert_eq!(update_endpoint(stable, preview, false), stable);
        assert_eq!(update_endpoint(stable, Some(""), true), stable);
        assert_eq!(update_endpoint(None, preview, false), None);
    }

    #[test]
    fn github_releases_require_matching_assets_and_a_newer_version() {
        let releases = || {
            vec![
                release("3.1.0-beta.10", true, false, Some("pre-release.json")),
                release("3.1.0-beta.2", true, false, Some("pre-release.json")),
                release("3.2.0", false, true, Some("release.json")),
                release("3.1.0", false, false, None),
                release("3.0.0", false, false, Some("release.json")),
            ]
        };
        let endpoint = |version, preview| {
            github_update_endpoint(releases(), &package(version), preview).unwrap()
        };

        assert_eq!(
            endpoint("2.4.0", false).unwrap().path(),
            "/v3.0.0/release.json"
        );
        assert_eq!(
            endpoint("2.4.0", true).unwrap().path(),
            "/v3.1.0-beta.10/pre-release.json"
        );
        assert!(endpoint("3.1.0", true).is_none());
    }

    #[test]
    fn github_preview_channel_can_upgrade_to_the_stable_release() {
        let releases = vec![
            release("3.0.0-beta.11", true, false, Some("pre-release.json")),
            release("3.0.0", false, false, Some("release.json")),
        ];
        let endpoint = github_update_endpoint(releases, &package("3.0.0-beta.10"), true)
            .unwrap()
            .unwrap();
        assert_eq!(endpoint.path(), "/v3.0.0/release.json");
    }
}

const KEY: Option<&str> = option_env!("XIVTC_RUST_UPDATE_PUBKEY");
#[cfg(target_os = "macos")]
const PLATFORM: &str = "darwin-aarch64";
#[cfg(target_os = "linux")]
const PLATFORM: &str = "linux-x86_64";
#[cfg(windows)]
const PLATFORM: &str = "windows-x86_64";

#[derive(Clone)]
struct Update {
    version: Version,
    url: Url,
    signature: String,
    notes: String,
}

fn http() -> Result<Client> {
    Ok(Client::builder()
        .user_agent(concat!("XIVTheCalamity/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .build()?)
}

fn check(preview: bool) -> Result<Option<Update>> {
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    let client = http()?;
    let endpoint = if let Some(url) = update_endpoint(
        option_env!("XIVTC_RUST_UPDATE_ENDPOINT"),
        option_env!("XIVTC_RUST_UPDATE_PRE_RELEASE_ENDPOINT"),
        preview,
    ) {
        Url::parse(url)?
    } else {
        let url = option_env!("XIVTC_RUST_UPDATE_RELEASES").context("未設定更新來源")?;
        let Some(endpoint) =
            github_update_endpoint(github_releases(&client, url)?, &current, preview)?
        else {
            return Ok(None);
        };
        endpoint
    };
    let response = client
        .get(endpoint)
        .timeout(Duration::from_secs(30))
        .send()?
        .error_for_status()?;
    if response.status() == reqwest::StatusCode::NO_CONTENT {
        return Ok(None);
    }
    let data: Value = serde_json::from_reader(response.take(2_000_000))?;
    let version = Version::parse(
        data["version"]
            .as_str()
            .context("缺少版號")?
            .trim_start_matches('v'),
    )?;
    if version <= current || (!preview && !version.pre.is_empty()) {
        return Ok(None);
    }
    let asset = &data["platforms"][PLATFORM];
    let url = Url::parse(asset["url"].as_str().context("找不到此平台的更新檔")?)?;
    ensure!(
        url.scheme() == "https" && url.username().is_empty() && url.password().is_none(),
        "更新網址無效"
    );
    Ok(Some(Update {
        version,
        url,
        signature: asset["signature"].as_str().context("缺少更新簽章")?.into(),
        notes: data["notes"].as_str().unwrap_or("").to_owned(),
    }))
}

fn verify(bytes: &[u8], key: &str, update: &Update) -> Result<()> {
    let key = PublicKey::decode(std::str::from_utf8(&STANDARD.decode(key.trim())?)?)?;
    let signature = Signature::decode(std::str::from_utf8(
        &STANDARD.decode(update.signature.trim())?,
    )?)?;
    key.verify(bytes, &signature, false)?;
    verify_target(signature.trusted_comment(), &update.version)
}

fn verify_target(comment: &str, version: &Version) -> Result<()> {
    let field = |name: &str| comment.split('\t').find_map(|s| s.strip_prefix(name));
    ensure!(
        field("version:") == Some(version.to_string().as_str())
            && field("platform:") == Some(PLATFORM),
        "更新簽章的版本或平台不符"
    );
    Ok(())
}

#[derive(Default, Clone, Copy)]
struct DownloadProgress {
    percent: usize,
    mb_per_sec: f64,
}

impl DownloadProgress {
    fn sample(received: u64, total: u64, elapsed: Duration) -> Self {
        Self {
            percent: if total > 0 {
                (received as f64 * 100. / total as f64).round().min(99.) as usize
            } else {
                0
            },
            mb_per_sec: received as f64 / (1024. * 1024.) / elapsed.as_secs_f64().max(0.001),
        }
    }

    fn label(self, english: bool) -> (String, f32) {
        let name = if english {
            "Downloading update"
        } else {
            "下載更新中"
        };
        (
            format!("{name} {}% ({:.1} MB/s)", self.percent, self.mb_per_sec),
            self.percent as f32 / 100.,
        )
    }
}

fn download(update: &Update, progress: Arc<Mutex<DownloadProgress>>) -> Result<Vec<u8>> {
    let mut file = http()?
        .get(update.url.clone())
        .timeout(Duration::from_secs(300))
        .send()?
        .error_for_status()?;
    let total = file.content_length().unwrap_or(0);
    let mut bytes = Vec::new();
    let mut buffer = [0; 64 * 1024];
    let started = Instant::now();
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        ensure!(bytes.len() + n <= 512 * 1024 * 1024, "更新檔過大");
        bytes.extend_from_slice(&buffer[..n]);
        *progress.lock().unwrap() =
            DownloadProgress::sample(bytes.len() as u64, total, started.elapsed());
    }
    verify(&bytes, KEY.context("缺少更新公鑰")?, update)?;
    *progress.lock().unwrap() = DownloadProgress {
        percent: 100,
        mb_per_sec: 0.,
    };
    Ok(bytes)
}

#[cfg(target_os = "macos")]
fn install(bytes: &[u8]) -> Result<()> {
    use super::relaunch;
    use std::{fs, process::Command};
    let exe = std::env::current_exe()?;
    let bundle = relaunch::bundle_path(&exe).context("請從已安裝的應用程式執行更新")?;
    let stage = tempfile::tempdir_in(bundle.parent().context("找不到應用程式目錄")?)?;
    tar::Archive::new(flate2::read::GzDecoder::new(bytes)).unpack(stage.path())?;
    let new = stage.path().join("XIVTheCalamity.app");
    ensure!(
        new.join("Contents/MacOS/XIVTheCalamity").is_file()
            && Command::new("/usr/bin/codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&new)
                .status()?
                .success(),
        "更新檔簽署驗證失敗"
    );
    let backup = stage.path().join("previous.app");
    fs::rename(bundle, &backup)?;
    if let Err(err) = fs::rename(&new, bundle) {
        if fs::rename(&backup, bundle).is_err() {
            anyhow::bail!("無法還原原始程式，備份位於 {}", stage.keep().display())
        }
        return Err(err.into());
    }
    relaunch::queue_relaunch(bundle)
}

#[cfg(target_os = "linux")]
fn install(bytes: &[u8]) -> Result<()> {
    use std::{io::Write, os::unix::fs::PermissionsExt};
    let path =
        std::path::PathBuf::from(std::env::var_os("APPIMAGE").context("更新需要從 AppImage 執行")?);
    ensure!(
        path.is_absolute()
            && path.is_file()
            && path.extension().is_some_and(|ext| ext == "AppImage"),
        "無效的 AppImage 路徑"
    );
    let parent = path.parent().context("找不到安裝目錄")?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file()
        .set_permissions(std::fs::Permissions::from_mode(0o755))?;
    file.as_file().sync_all()?;
    drop(file.persist(&path)?);
    let mut restart = std::process::Command::new(&path);
    // Do not retain the old AppImage mount after replacing the executable.
    if let (Some(appdir), Some(dirs)) = (
        std::env::var_os("APPDIR"),
        std::env::var_os("XDG_DATA_DIRS"),
    ) {
        let dirs = std::env::split_paths(&dirs).filter(|dir| !dir.starts_with(&appdir));
        restart.env("XDG_DATA_DIRS", std::env::join_paths(dirs)?);
    }
    restart
        .current_dir(parent)
        .env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env_remove("GSETTINGS_SCHEMA_DIR")
        .env_remove("GIO_MODULE_DIR")
        .env_remove("WEBKIT_INJECTED_BUNDLE_PATH")
        .spawn()?;
    Ok(())
}

#[cfg(windows)]
fn install(bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut file = tempfile::Builder::new().suffix("-setup.exe").tempfile()?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    let (file, path) = file.keep()?;
    drop(file);
    std::process::Command::new(path).arg("/UPDATE").spawn()?;
    Ok(())
}

const DIALOG: &str = "launcher-update";

#[derive(Default)]
pub(super) struct Updater {
    prerelease: bool,
    debug: bool,
    check: Option<JoinHandle<Result<Option<Update>>>>,
    update: Option<Update>,
    download: Option<JoinHandle<Result<Vec<u8>>>>,
    downloaded: Option<Arc<Vec<u8>>>,
    install: Option<JoinHandle<Result<()>>>,
    progress: Arc<Mutex<DownloadProgress>>,
    message: String,
    prompt: bool,
}

impl Updater {
    pub fn configure(&mut self, launcher: &Value) {
        self.debug = launcher["developmentMode"] == true;
        let prerelease = self.debug && launcher["enablePreRelease"] == true;
        if self.prerelease != prerelease {
            // A check in flight may finish, but its old channel must not offer an update.
            self.check = None;
            self.update = None;
            self.downloaded = None;
            self.prompt = false;
            self.message.clear();
            self.prerelease = prerelease;
        }
    }

    pub fn check(&mut self, root: &Path) {
        if self.check.is_some() || self.busy() {
            return;
        }
        if self.update.is_some() {
            self.prompt = true;
            return;
        }
        if KEY.is_none_or(str::is_empty) {
            self.message = "此建置未設定更新公鑰".into();
            return;
        }
        let root = root.to_owned();
        self.message.clear();
        let preview = self.prerelease;
        let debug = self.debug;
        self.check = Some(std::thread::spawn(move || {
            super::log::debug(
                &root,
                debug,
                format_args!("Launcher update check: prerelease={preview}"),
            );
            check(preview)
        }));
    }

    pub fn busy(&self) -> bool {
        self.download.is_some() || self.install.is_some()
    }

    pub fn checking(&self) -> bool {
        self.check.is_some()
    }

    pub fn progress(&self, english: bool) -> Option<(String, f32)> {
        if self.install.is_some() {
            let name = if english {
                "Installing launcher update..."
            } else {
                "正在安裝啟動器更新..."
            };
            return Some((name.to_owned(), 1.));
        }
        self.download
            .as_ref()
            .map(|_| self.progress.lock().unwrap().label(english))
    }

    pub fn modal(&self) -> bool {
        self.prompt && self.update.is_some()
    }

    pub fn minimized(&self) -> bool {
        !self.prompt && self.update.is_some()
    }

    pub fn poll(&mut self, ui: &mut cpui::Ui) {
        if self
            .check
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
        {
            match self.check.take().unwrap().join() {
                Ok(Ok(update)) => {
                    self.prompt = update.is_some();
                    self.update = update;
                    if self.update.is_none() {
                        self.message = "已是最新版本".into();
                    }
                }
                Ok(Err(e)) => self.message = e.to_string(),
                Err(_) => self.message = "無法檢查更新".into(),
            }
        }
        if self
            .download
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
        {
            match self.download.take().unwrap().join() {
                Ok(Ok(bytes)) => self.downloaded = Some(Arc::new(bytes)),
                Ok(Err(e)) => self.message = format!("下載更新失敗：{e}"),
                Err(_) => self.message = "無法下載更新".into(),
            }
        }
        if self
            .install
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
        {
            match self.install.take().unwrap().join() {
                Ok(Ok(())) => ui.close_window(),
                Ok(Err(e)) => self.message = format!("更新失敗：{e}"),
                Err(_) => self.message = "無法安裝更新".into(),
            }
        }
        if self.check.is_some() || self.busy() {
            ui.request_repaint_after(Duration::from_millis(200));
        }
    }

    pub fn overlay(
        &mut self,
        ui: &mut cpui::Ui,
        theme: usize,
        editable: bool,
        english: bool,
        setup_reminder: bool,
    ) {
        let Some(update) = &self.update else { return };
        let tr = |zh, en| if english { en } else { zh };
        let ready = self.downloaded.is_some();
        let busy = self.busy();
        let ink = cpui::Color::hex(if theme == 1 { 0x222222 } else { 0xffffff });
        if self.minimized() {
            let label = if ready {
                tr(
                    "✅ 更新已就緒，點此重啟",
                    "✅ Update ready, click to restart",
                )
            } else {
                tr("🔔 發現新版本", "🔔 Update available")
            };
            let width: f32 = if ready && english { 184. } else { 152. };
            let left = if setup_reminder {
                570.
            } else {
                730. - width / 2.
            };
            let width = if setup_reminder {
                width.min(160.)
            } else {
                width
            };
            let color = if ready { 0x22c55e } else { 0x667eea };
            if reminder_button(ui, label, theme, left, width, color) {
                self.prompt = true;
                ui.request_repaint();
            }
        }
        if self.modal() && !ui.is_dialog_open(DIALOG) {
            ui.open_dialog(DIALOG);
        }
        let text = if self.download.is_some() {
            tr("準備下載...", "Preparing download...").to_owned()
        } else if ready {
            if english {
                format!("Version {} is ready to install", update.version)
            } else {
                format!("版本 {} 已下載完成", update.version)
            }
        } else if english {
            format!("Version {} is available", update.version)
        } else {
            format!("新版本 {} 已發布", update.version)
        };
        let notes = release_notes(&update.notes, english);
        let notes_height = notes
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| 22 * line.chars().count().div_ceil(30).max(1))
            .sum::<usize>()
            .clamp(22, 160) as f32;
        let mut palette = ui.theme();
        let surface = cpui::Color::hex(match theme {
            1 => 0xf5f7fc,
            2 => 0x122640,
            _ => 0x1e1e1e,
        })
        .alpha(0.95);
        palette.surface = ink.alpha(0.);
        palette.shadow = ink.alpha(0.);
        palette.border = ink.alpha(0.);
        palette.foreground = ink;
        palette.spacing = 10.;
        palette.radius_lg = 12.;
        palette.radius = 8.;
        palette.scrim = ink.alpha(0.);
        palette.secondary = ink.alpha(0.10);

        let action = ui.with_theme(palette, |ui| {
            ui.dialog(DIALOG)
                .children(|ui| {
                    ui.column().w_fill().items_center().children(|ui| {
                        ui.column()
                            .w(340)
                            .px(28)
                            .py(24)
                            .gap(16)
                            .items_center()
                            .rounded(12)
                            .bg(surface)
                            .border(1, ink.alpha(0.15))
                            .shadow(32, 8, cpui::Color::hex(0).alpha(0.60))
                            .children(|ui| {
                                ui.text(if ready { "✅" } else { "🎉" }).text_size(28);
                                ui.text(&text).text_size(14).font_semibold();
                                if !ready && !notes.is_empty() {
                                    ui.column().w_fill().gap(6).children(|ui| {
                                        ui.text(tr("📋 更新內容", "📋 What's New"))
                                            .text_size(12)
                                            .muted();
                                        ui.column()
                                            .w_fill()
                                            .p(10)
                                            .bg(ink.alpha(0.05))
                                            .border(1, ink.alpha(0.10))
                                            .rounded(8)
                                            .children(|ui| {
                                                if notes_height == 160. {
                                                    ui.scroll()
                                                        .w_fill()
                                                        .h(160)
                                                        .children(|ui| render_notes(ui, notes));
                                                } else {
                                                    render_notes(ui, notes);
                                                }
                                            });
                                    });
                                }
                                if self.install.is_some() {
                                    ui.text(tr(
                                        "正在更新，請勿關閉啟動器",
                                        "Updating. Keep the launcher open.",
                                    ))
                                    .text_size(12);
                                    return None;
                                }
                                if busy {
                                    ui.text(format!(
                                        "{} {}%",
                                        tr("下載更新中", "Downloading update"),
                                        self.progress.lock().unwrap().percent
                                    ))
                                    .text_size(12);
                                    return None;
                                }
                                if !self.message.is_empty() {
                                    ui.text(&self.message).w_fill().text_size(12);
                                }
                                ui.row().w_fill().gap(10).children(|ui| {
                                    let (primary, later) = if ready {
                                        (
                                            tr("立即重啟更新", "Restart Now"),
                                            tr("稍後重新啟動", "Restart later"),
                                        )
                                    } else {
                                        (tr("下載更新", "Download Update"), tr("稍後提醒", "Later"))
                                    };
                                    let mut primary_theme =
                                        ui.theme().with_accent(cpui::Color::hex(if ready {
                                            0x16a34a
                                        } else {
                                            0xdc2626
                                        }));
                                    primary_theme.accent_foreground = cpui::Color::hex(0xffffff);
                                    let proceed = ui.with_theme(primary_theme, |ui| {
                                        ui.button(primary)
                                            .w_fill()
                                            .primary()
                                            .disabled(!editable)
                                            .clicked()
                                    });
                                    let minimize = ui.button(later).w_fill().clicked();
                                    if proceed {
                                        Some(true)
                                    } else if minimize {
                                        Some(false)
                                    } else {
                                        None
                                    }
                                })
                            })
                    })
                })
                .flatten()
        });
        if action == Some(false) || !busy && ui.dialog_dismissed(DIALOG) {
            self.prompt = false;
            ui.close_dialog(DIALOG);
            ui.request_repaint();
        } else if action == Some(true) {
            self.confirm();
            if !self.modal() {
                ui.close_dialog(DIALOG);
            }
            ui.request_repaint();
        }
    }

    fn confirm(&mut self) {
        let Some(update) = self.update.as_ref() else {
            return;
        };
        self.message.clear();
        if let Some(bytes) = &self.downloaded {
            let bytes = bytes.clone();
            self.install = Some(std::thread::spawn(move || install(&bytes)));
        } else {
            let update = update.clone();
            let progress = self.progress.clone();
            *progress.lock().unwrap() = DownloadProgress::default();
            self.download = Some(std::thread::spawn(move || download(&update, progress)));
        }
    }
}

pub(super) fn reminder_button(
    ui: &mut cpui::Ui,
    label: &str,
    theme: usize,
    left: f32,
    width: f32,
    color: u32,
) -> bool {
    let ink = cpui::Color::hex(if theme == 1 { 0x222222 } else { 0xffffff });
    let color = cpui::Color::hex(color);
    ui.row().pl(left).pt(634).children(|ui| {
        super::button(ui, width, 28., label, |p| {
            let bounds = cpui::Rect::new(0., 0., width, 28.);
            let opacity = if p.response().hovered() { 0.35 } else { 0.20 };
            p.rounded(bounds, 6., color.alpha(opacity));
            use std::f32::consts::{FRAC_PI_2, PI};
            let mut edge = cpui::Path::new();
            edge.arc((6., 6.), 5.5, PI, 3. * FRAC_PI_2)
                .arc((width - 6., 6.), 5.5, 3. * FRAC_PI_2, 2. * PI)
                .arc((width - 6., 22.), 5.5, 0., FRAC_PI_2)
                .arc((6., 22.), 5.5, FRAC_PI_2, PI)
                .close();
            p.stroke_path(&edge, cpui::StrokeStyle::new(1.), color.alpha(0.5));
            let font = cpui::Font::ui(12.);
            let length = p.measure(font, label);
            let font = cpui::Font::ui((12. * (width - 12.) / length.max(1.)).min(12.));
            p.text(
                font,
                ((width - p.measure(font, label)) / 2., 6.),
                label,
                ink.alpha(0.85),
            );
        })
        .0
    })
}

fn release_notes(notes: &str, english: bool) -> &str {
    let mut localized_start = None;
    let mut end = notes.len();
    let locale = if english {
        "#### 🇺🇸 English"
    } else {
        "#### 🇹🇼 zh-TW"
    };
    // Release feeds put the localized changelog before the download links.
    let mut offset = 0;
    for raw in notes.split_inclusive('\n') {
        let line = raw.trim();
        if line == "---" || (localized_start.is_some() && line.starts_with("#### ")) {
            end = offset;
            break;
        }
        offset += raw.len();
        if line == locale {
            localized_start = Some(offset);
        }
    }
    // Some update feeds use plain notes without language headings.
    let notes_before_links = &notes[..end];
    match localized_start {
        Some(start) => notes_before_links[start..].trim(),
        None if notes_before_links
            .lines()
            .any(|line| line.starts_with("#### 🇹🇼") || line.starts_with("#### 🇺🇸")) =>
        {
            ""
        }
        None => notes_before_links.trim(),
    }
}

fn render_notes(ui: &mut cpui::Ui, notes: &str) {
    ui.column().w_fill().gap(4).children(|ui| {
        for line in notes.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let text = line
                .trim_start_matches("### ")
                .replace("**", "")
                .replace('`', "");
            if line.starts_with("### ") {
                ui.text(text).w_fill().font_semibold();
            } else if let Some(line) = text.strip_prefix("- ") {
                ui.text(format!("• {line}")).w_fill();
            } else {
                ui.text(text).w_fill();
            }
        }
    });
}

#[test]
fn signature_must_bind_platform_and_version() {
    let version = Version::new(3, 2, 2);
    let comment = format!("version:3.2.2\tplatform:{PLATFORM}");
    assert!(verify_target(&comment, &version).is_ok());
    assert!(verify_target(&comment, &Version::new(3, 2, 3)).is_err());
    assert!(verify_target("version:3.2.2\tplatform:other", &version).is_err());
    assert!(verify_target("version:3.2.2", &version).is_err());
}

#[cfg(test)]
fn pending_update() -> Updater {
    Updater {
        update: Some(Update {
            version: Version::new(99, 0, 0),
            url: Url::parse("https://example.invalid/update").unwrap(),
            signature: String::new(),
            notes: String::new(),
        }),
        ..Default::default()
    }
}

#[test]
fn download_progress_keeps_average_speed_and_rounded_percentage() {
    let mb = 1024 * 1024;
    let progress = DownloadProgress::sample(3 * mb, 8 * mb, Duration::from_secs(2));
    assert_eq!(
        progress.label(false),
        ("下載更新中 38% (1.5 MB/s)".into(), 0.38)
    );
    assert_eq!(progress.label(true).0, "Downloading update 38% (1.5 MB/s)");
    assert_eq!(
        DownloadProgress::sample(mb, 0, Duration::from_secs(1)).percent,
        0
    );
    assert_eq!(
        DownloadProgress::sample(mb, mb, Duration::from_secs(1)).percent,
        99
    );
}

#[test]
fn checking_again_reopens_pending_update_without_network() {
    let mut updater = pending_update();
    assert!(updater.minimized());
    updater.check(Path::new("/unused"));
    assert!(updater.modal());
    assert!(!updater.checking());
    assert!(!updater.busy());
}

#[test]
fn localized_notes_skip_other_languages_and_download_links() {
    let notes = "#### 🇹🇼 zh-TW\r\n### 變更\r\n- 修正問題\r\n#### 🇺🇸 English\r\n- Fixed an issue\r\n---\r\nDownload";
    assert_eq!(release_notes(notes, false), "### 變更\r\n- 修正問題");
    assert_eq!(release_notes(notes, true), "- Fixed an issue");
    assert_eq!(release_notes("#### 🇺🇸 English\n- Fixed", false), "");
    assert_eq!(
        release_notes("Plain notes\n---\nDownload", false),
        "Plain notes"
    );
}

#[test]
fn minimized_reminder_can_reopen_update() {
    struct View(Updater);
    impl cpui::App for View {
        fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
            ui.stack().fill().children(|ui| {
                self.0.overlay(ui, 0, true, true, true);
            });
        }
    }

    let mut updater = pending_update();
    updater.downloaded = Some(Arc::new(Vec::new()));
    let mut view = View(updater);
    let mut ctx = cpui::Context::new(cpui::Theme::dark());
    let mut surface = cpui::Offscreen::new(910., 682., 1.).unwrap();
    ctx.frame(&mut surface, &mut view);
    // The neighboring setup reminder must not hit the update reminder.
    ctx.input.pointer = Some((736., 648.));
    ctx.input.pressed = true;
    ctx.input.released = true;
    ctx.frame(&mut surface, &mut view);
    assert!(view.0.minimized());

    ctx.input.pointer = Some((648., 648.));
    ctx.input.pressed = true;
    ctx.input.released = true;
    ctx.frame(&mut surface, &mut view);
    assert!(view.0.modal());
    assert!(!view.0.checking());
    assert!(!view.0.busy());
}

#[test]
fn switching_to_stable_discards_pending_preview() {
    let mut updater = Updater::default();
    updater.configure(&serde_json::json!({"developmentMode":true,"enablePreRelease":false}));
    assert!(!updater.prerelease);
    updater.configure(&serde_json::json!({"developmentMode":true,"enablePreRelease":true}));
    assert!(updater.prerelease);
    updater.update = pending_update().update;
    updater.downloaded = Some(Arc::new(Vec::new()));
    updater.prompt = true;
    updater.configure(&serde_json::json!({"developmentMode":false,"enablePreRelease":true}));
    assert!(!updater.prerelease && !updater.modal() && !updater.minimized());
    assert!(updater.downloaded.is_none());
}
