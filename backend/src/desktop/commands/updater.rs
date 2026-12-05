use anyhow::{Context, Result};
use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tauri::{Manager, PackageInfo, Url, WebviewWindow};
use tauri_plugin_updater::UpdaterExt;
use xivthecalamity::{config, game::process::ffxiv_pid};

use super::{Desktop, UpdateGuard, ok, unsupported};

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
    current: &PackageInfo,
    enable_pre_release: bool,
) -> Result<Option<Url>> {
    let mut newest_version = current.version.clone();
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
            .and_then(|tag| tag.parse().ok())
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

pub(super) fn dispatch(
    state: &Desktop,
    window: &WebviewWindow,
    method: &str,
    path: &str,
) -> Result<(u16, Value)> {
    let response = match (method, path) {
        ("GET", "/api/update/check") => {
            let mut pending = state.launcher_update.lock().unwrap();
            *pending = None;
            if let Some(pubkey) =
                option_env!("XIVTC_RUST_UPDATE_PUBKEY").filter(|value| !value.is_empty())
            {
                let enable_pre_release =
                    config::global(&state.root)?["enablePreRelease"].as_bool() == Some(true);
                let endpoint = if let Some(endpoint) = update_endpoint(
                    option_env!("XIVTC_RUST_UPDATE_ENDPOINT"),
                    option_env!("XIVTC_RUST_UPDATE_PRE_RELEASE_ENDPOINT"),
                    enable_pre_release,
                ) {
                    Some(endpoint.parse()?)
                } else if let Some(url) = option_env!("XIVTC_RUST_UPDATE_RELEASES") {
                    github_update_endpoint(
                        github_releases(&state.http, url)?,
                        window.package_info(),
                        enable_pre_release,
                    )?
                } else {
                    None
                };
                if let Some(endpoint) = endpoint {
                    let updater = window
                        .updater_builder()
                        .endpoints(vec![endpoint])?
                        .pubkey(pubkey)
                        .timeout(Duration::from_secs(30))
                        .build()?;
                    *pending = tauri::async_runtime::block_on(updater.check())?
                        .map(|update| (update, None));
                }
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
        _ => return Ok(unsupported(method, path)),
    };
    Ok((200, response))
}

#[cfg(test)]
mod tests {
    use super::{
        GitHubRelease, GitHubReleaseAsset, PackageInfo, github_update_endpoint, update_endpoint,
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

    fn package(version: &str) -> PackageInfo {
        PackageInfo {
            name: "XIVTheCalamity".into(),
            version: version.parse().unwrap(),
            authors: "",
            description: "",
            crate_name: "xivthecalamity",
        }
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
