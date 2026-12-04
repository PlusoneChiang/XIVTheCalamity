use anyhow::{Context, Result, ensure};
use reqwest::blocking::{Client, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

use super::archive::relative_path;

const RELEASES: &str =
    "https://api.github.com/repos/PlusoneChiang/Dalamud-TC-Patcher/releases?per_page=100";
const ASSETS: &str = "https://plusonechiang.github.io/DalamudAssets/asset.json";

#[derive(Deserialize)]
struct Release {
    draft: bool,
    prerelease: bool,
    tag_name: String,
    name: Option<String>,
    published_at: Option<String>,
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

impl Release {
    fn asset(&self, name: &str) -> Result<&str> {
        let mut matching = self.assets.iter().filter(|asset| asset.name == name);
        let found = matching.next().context("Dalamud 發布缺少必要附件")?;
        ensure!(matching.next().is_none(), "Dalamud 發布附件名稱重複");
        Ok(&found.browser_download_url)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseInfo {
    id: String,
    upstream_version: String,
    game_version: String,
    release_tag: String,
    runtime_requirements: Value,
}

pub(super) struct Remote {
    pub(super) version: String,
    pub(super) game_version: String,
    pub(super) runtime_version: String,
    pub(super) url: String,
    pub(super) sha256: String,
    pub(super) record: Value,
}

fn https_url(url: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(url)?;
    ensure!(
        url.scheme() == "https" && url.username().is_empty() && url.password().is_none(),
        "Dalamud 下載網址必須使用 HTTPS"
    );
    ensure!(url.host_str().is_some(), "Dalamud 下載網址缺少主機");
    Ok(url)
}

pub(super) fn request(client: &Client, url: &str, timeout: Duration) -> Result<Response> {
    let url = https_url(url)?;
    let response = client
        .get(url)
        .header("User-Agent", "XIVTheCalamity")
        .timeout(timeout)
        .send()?
        .error_for_status()?;
    ensure!(
        response.url().scheme() == "https",
        "Dalamud 下載轉址必須使用 HTTPS"
    );
    Ok(response)
}

fn metadata(client: &Client, url: &str) -> Result<Response> {
    request(client, url, Duration::from_secs(30))
}

fn version_parts(version: &str, count: usize) -> bool {
    let parts: Vec<_> = version.split('.').collect();
    parts.len() == count
        && parts.iter().all(|part| {
            part.parse::<u32>()
                .is_ok_and(|number| number <= i32::MAX as u32 && number.to_string() == *part)
        })
}

pub(super) fn remote_version(client: &Client, pre_release: bool) -> Result<Remote> {
    let mut releases = Vec::new();
    for page in 1.. {
        let batch: Vec<Release> = metadata(client, &format!("{RELEASES}&page={page}"))?.json()?;
        let last_page = batch.len() < 100;
        releases.extend(batch.into_iter().filter(|release| !release.draft));
        if last_page {
            break;
        }
    }
    releases.sort_by(|first, second| second.published_at.cmp(&first.published_at));
    let release = pre_release
        .then(|| releases.iter().find(|release| release.prerelease))
        .flatten()
        .or_else(|| releases.iter().find(|release| !release.prerelease))
        .context("找不到所選 Dalamud 發布版本")?;
    let manifest: ReleaseInfo = metadata(client, release.asset("versionInfo.json")?)?.json()?;
    let name = format!("dalamud-{}.zip", manifest.id);
    let checksum = metadata(client, release.asset(&format!("{name}.sha256"))?)?.text()?;
    parse_release(release, manifest, &checksum)
}

fn parse_release(release: &Release, manifest: ReleaseInfo, checksum: &str) -> Result<Remote> {
    let (upstream, revisions) = manifest
        .id
        .split_once("-tc.")
        .context("Dalamud 版本格式無效")?;
    let (tc, rc) = revisions
        .split_once("-rc.")
        .map_or((revisions, None), |(tc, rc)| (tc, Some(rc)));
    let revision = |part: &str| {
        part.parse::<i32>()
            .ok()
            .filter(|v| *v > 0 && v.to_string() == part)
            .context("Dalamud 修補版次無效")
    };
    let tc = revision(tc)?;
    let rc = rc.map(revision).transpose()?;
    ensure!(
        version_parts(upstream, 4)
            && upstream == manifest.upstream_version
            && manifest.release_tag == release.tag_name
            && manifest.release_tag == format!("v{}", manifest.id)
            && release.prerelease == rc.is_some()
            && !manifest.game_version.trim().is_empty(),
        "Dalamud 版本資訊與發布不一致"
    );
    let file = format!("dalamud-{}.zip", manifest.id);
    let checksum: Vec<_> = checksum.split_whitespace().collect();
    ensure!(
        checksum.len() == 2 && checksum[1] == file && is_hex(checksum[0], 64),
        "Dalamud SHA-256 附件格式無效"
    );

    let injector =
        &manifest.runtime_requirements["Dalamud.Injector.runtimeconfig.json"]["framework"];
    let runtime = injector["version"]
        .as_str()
        .context("Dalamud 缺少 Runtime 版本")?;
    let frameworks = manifest.runtime_requirements["Dalamud.runtimeconfig.json"]["frameworks"]
        .as_array()
        .context("Dalamud 缺少 Runtime 需求")?;
    ensure!(
        injector["name"] == "Microsoft.NETCore.App"
            && version_parts(runtime, 3)
            && frameworks.len() == 2
            && ["Microsoft.NETCore.App", "Microsoft.WindowsDesktop.App"]
                .iter()
                .all(|name| {
                    frameworks.iter().any(|framework| {
                        framework["name"] == *name && framework["version"] == runtime
                    })
                }),
        "Dalamud 與 Injector 必須使用同版 .NET 與 Windows Desktop Runtime"
    );
    let url = release.asset(&file)?;
    https_url(url)?;
    let record = json!({
        "assemblyVersion": manifest.id,
        "upstreamVersion": upstream,
        "tcRevision": tc,
        "preReleaseRevision": rc,
        "supportedGameVer": manifest.game_version,
        "runtimeRequired": true,
        "runtimeVersion": runtime,
        "downloadUrl": url,
        "sha256": checksum[0],
        "track": if release.prerelease { "pre-release" } else { "stable" },
        "displayName": release.name.as_deref().unwrap_or(&release.tag_name),
    });
    Ok(Remote {
        version: manifest.id,
        game_version: manifest.game_version,
        runtime_version: runtime.to_owned(),
        url: url.to_owned(),
        sha256: checksum[0].to_owned(),
        record,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct AssetManifest {
    pub(super) version: u64,
    pub(super) assets: Vec<Asset>,
    pub(super) package: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Asset {
    pub(super) url: String,
    pub(super) file_name: String,
    #[serde(default)]
    pub(super) hash: String,
}

pub(super) fn assets_manifest(client: &Client) -> Result<AssetManifest> {
    let manifest: AssetManifest = metadata(client, ASSETS)?.json()?;
    let mut names = HashSet::new();
    ensure!(
        manifest.version > 0 && !manifest.assets.is_empty(),
        "Dalamud 資源清單無效"
    );
    for asset in &manifest.assets {
        let path = relative_path(&asset.file_name)?;
        ensure!(
            names.insert(path.to_string_lossy().to_lowercase()),
            "Dalamud 資源路徑重複"
        );
        ensure!(
            asset.hash.is_empty() || is_hex(&asset.hash, 40),
            "Dalamud 資源 SHA-1 格式無效"
        );
    }
    Ok(manifest)
}

fn is_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_manifest_checks_runtime_and_digest_target() {
        let id = "13.0.0.16-tc.2";
        let archive = format!("dalamud-{id}.zip");
        let tag = format!("v{id}");
        let release = Release {
            draft: false,
            prerelease: false,
            tag_name: tag.clone(),
            name: None,
            published_at: None,
            assets: vec![ReleaseAsset {
                name: archive.clone(),
                browser_download_url: "https://example.com/package.zip".into(),
            }],
        };
        let manifest = || ReleaseInfo {
            id: id.into(),
            upstream_version: "13.0.0.16".into(),
            game_version: "2026.01.01.0000.0000".into(),
            release_tag: tag.clone(),
            runtime_requirements: json!({
                "Dalamud.Injector.runtimeconfig.json": {"framework": {"name": "Microsoft.NETCore.App", "version": "9.0.3"}},
                "Dalamud.runtimeconfig.json": {"frameworks": [
                    {"name": "Microsoft.NETCore.App", "version": "9.0.3"},
                    {"name": "Microsoft.WindowsDesktop.App", "version": "9.0.3"}
                ]}
            }),
        };
        let good = format!("{}  {archive}\n", "a".repeat(64));
        let remote = parse_release(&release, manifest(), &good).unwrap();
        assert_eq!(remote.runtime_version, "9.0.3");
        assert_eq!(remote.version, id);
        let wrong = format!("{}  unrelated.zip", "a".repeat(64));
        assert!(parse_release(&release, manifest(), &wrong).is_err());
    }
}
