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

function validateVersion(version) {
  const match = typeof version === 'string' &&
    /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-beta(?:\.(0|[1-9]\d*))?)?$/.exec(version);
  if (!match || match[0] !== version) throw new Error(`不支援的版本「${version}」。`);
}

function httpsUrl(value) {
  const url = new URL(value);
  if (url.protocol !== 'https:' || url.username || url.password) {
    throw new Error('更新下載網址必須使用 HTTPS。');
  }
  return url;
}

function bump(version) {
  validateVersion(version);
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
  const manifest = {
    version, notes: notes || undefined, pub_date: new Date().toISOString(), platforms,
  };
  writeFileSync(join(outputDir, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
}

const [command, versionOrTag, ...args] = process.argv.slice(2);
try {
  if (command === 'bump' && !args.length) {
    bump(versionOrTag);
  } else {
    const tag = versionOrTag;
    if (!tag?.startsWith('v')) throw new Error('版本標籤須以 v 開頭。');
    validateVersion(tag.slice(1));
    if (command === 'validate' && !args.length) validate(tag);
    else if (command === 'prepare' && args.length === 3) prepare(tag, ...args);
    else throw new Error('請使用 bump VERSION、validate TAG 或 prepare TAG REPOSITORY_URL ARTIFACTS_DIR OUTPUT_DIR。');
  }
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
