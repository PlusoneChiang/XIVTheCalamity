import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const platformSuffixes = {
  'darwin-aarch64': '.app.tar.gz',
  'linux-x86_64': '.AppImage',
  'windows-x86_64': '-setup.exe',
};
const cargoPath = new URL('../backend/Cargo.toml', import.meta.url);
const lockPath = new URL('../backend/Cargo.lock', import.meta.url);
const tauriPath = new URL('../backend/tauri.conf.json', import.meta.url);
const releaseNotesPath = new URL('../RELEASE_NOTES.md', import.meta.url);
const packageSection = /^\[package\]\s*\r?\n([^[]+)/m;
const packageVersion = /^(version[ \t]*=[ \t]*")([^"\r\n]+)(")/m;

function parseVersion(version) {
  const match = typeof version === 'string' &&
    /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-beta(?:\.(0|[1-9]\d*))?)?$/.exec(version);
  if (!match || match[0] !== version) throw new Error(`不支援的版本「${version}」。`);
  const [, major, minor, patch, beta, build] = match;
  return [BigInt(major), BigInt(minor), BigInt(patch), beta ? 0n : 1n, BigInt(build ?? -1)];
}

function isNewer(version, previous) {
  const left = parseVersion(version);
  const right = parseVersion(previous);
  const difference = left.findIndex((value, index) => value !== right[index]);
  return difference >= 0 && left[difference] > right[difference];
}

function httpsUrl(value) {
  const url = new URL(value);
  if (url.protocol !== 'https:' || url.username || url.password) {
    throw new Error('更新下載網址必須使用 HTTPS。');
  }
  return url;
}

function readManifest(path) {
  let contents;
  try {
    contents = readFileSync(path, 'utf8');
  } catch (error) {
    if (error.code === 'ENOENT') return null;
    throw error;
  }
  const manifest = JSON.parse(contents);
  parseVersion(manifest?.version);
  for (const platform of Object.keys(platformSuffixes)) {
    const asset = manifest.platforms?.[platform];
    if (typeof asset?.url !== 'string' || typeof asset.signature !== 'string' || !asset.signature.trim()) {
      throw new Error(`${path} 缺少 ${platform} 的下載網址或簽章。`);
    }
    httpsUrl(asset.url);
  }
  return manifest;
}

function writeManifest(path, manifest) {
  writeFileSync(path, `${JSON.stringify(manifest, null, 2)}\n`);
}

function bump(version) {
  parseVersion(version);
  const cargo = readFileSync(cargoPath, 'utf8');
  const lock = readFileSync(lockPath, 'utf8');
  const tauri = readFileSync(tauriPath, 'utf8');
  if (!packageVersion.test(packageSection.exec(cargo)?.[1] ?? '')) {
    throw new Error('找不到 Cargo.toml 的 [package] 版號。');
  }
  const config = JSON.parse(tauri);
  config.version = version;
  const updatedCargo = cargo.replace(packageSection, (section) =>
    section.replace(packageVersion, (_, before, current, after) => `${before}${version}${after}`));
  try {
    writeFileSync(cargoPath, updatedCargo);
    execFileSync('cargo', ['update', '--manifest-path', fileURLToPath(cargoPath), '--workspace'], { stdio: 'inherit' });
    writeFileSync(tauriPath, `${JSON.stringify(config, null, 2)}\n`);
  } catch (error) {
    writeFileSync(cargoPath, cargo);
    writeFileSync(lockPath, lock);
    writeFileSync(tauriPath, tauri);
    throw error;
  }
  console.log(`版號已同步為 ${version}，發布標籤為 v${version}。`);
}

function validate(tag) {
  const version = tag.slice(1);
  const config = JSON.parse(readFileSync(tauriPath, 'utf8'));
  const cargo = readFileSync(cargoPath, 'utf8');
  const cargoVersion = packageVersion.exec(packageSection.exec(cargo)?.[1] ?? '')?.[2];
  if (config.version !== version || cargoVersion !== version) {
    throw new Error(`標籤 ${tag} 必須與 tauri.conf.json 和 Cargo.toml 的版號一致。`);
  }
}

function releaseNotesFor(tag) {
  let contents;
  try {
    contents = readFileSync(releaseNotesPath, 'utf8');
  } catch (error) {
    if (error.code === 'ENOENT') return '';
    throw error;
  }
  const section = contents.replaceAll('\r\n', '\n').split(/^##[ \t]+(?=v\d)/m)
    .slice(1).find((entry) => entry.split('\n', 1)[0].trimEnd() === tag);
  return section?.slice(tag.length).trim() ?? '';
}

function prepare(tag, repository, artifactDir, outputDir) {
  validate(tag);
  const version = tag.slice(1);

  const releaseUrl = httpsUrl(`${repository.replace(/\/$/, '')}/releases/download/${tag}/`);
  const files = readdirSync(artifactDir, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(entry.parentPath, entry.name));
  const platforms = {};
  for (const [platform, suffix] of Object.entries(platformSuffixes)) {
    const assets = files.filter((file) => file.endsWith(suffix));
    if (assets.length !== 1 || !statSync(assets[0]).size) {
      throw new Error(`${platform} 應有一份非空的 ${suffix} 更新套件。`);
    }
    const asset = assets[0];
    const signature = readFileSync(`${asset}.sig`, 'utf8').trim();
    if (!signature) throw new Error(`${basename(asset)} 缺少有效的簽章內容。`);
    platforms[platform] = { signature, url: new URL(encodeURIComponent(basename(asset)), releaseUrl).href };
  }

  const notes = releaseNotesFor(tag);
  mkdirSync(outputDir, { recursive: true });
  writeFileSync(join(outputDir, 'release-notes.md'), notes ? `${notes}\n` : '');
  writeManifest(join(outputDir, 'manifest.json'), {
    version, notes: notes || undefined, pub_date: new Date().toISOString(), platforms,
  });
}

function promote(tag, manifestPath, feedDir) {
  const manifest = readManifest(manifestPath);
  if (manifest?.version !== tag.slice(1)) throw new Error(`更新資訊與標籤 ${tag} 不一致。`);

  const stablePath = join(feedDir, 'release.json');
  const previewPath = join(feedDir, 'pre-release.json');
  let stable = readManifest(stablePath);
  const preview = readManifest(previewPath);
  if (stable?.version.includes('-beta')) throw new Error('正式通道已包含測試版。');

  mkdirSync(feedDir, { recursive: true });
  if (!manifest.version.includes('-beta') && (!stable || isNewer(manifest.version, stable.version))) {
    writeManifest(stablePath, manifest);
    stable = manifest;
  }

  const candidate = stable && isNewer(stable.version, manifest.version) ? stable : manifest;
  if (!preview || isNewer(candidate.version, preview.version)) writeManifest(previewPath, candidate);
}

const [command, versionOrTag, ...args] = process.argv.slice(2);
try {
  if (command === 'bump' && !args.length) {
    bump(versionOrTag);
  } else {
    const tag = versionOrTag;
    if (!tag?.startsWith('v')) throw new Error('版本標籤須以 v 開頭。');
    parseVersion(tag.slice(1));
    if (command === 'validate' && !args.length) validate(tag);
    else if (command === 'prepare' && args.length === 3) prepare(tag, ...args);
    else if (command === 'promote' && args.length === 2) promote(tag, ...args);
    else throw new Error('請使用 bump VERSION、validate TAG、prepare TAG REPOSITORY_URL ARTIFACTS_DIR OUTPUT_DIR 或 promote TAG MANIFEST_JSON FEED_DIR。');
  }
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
