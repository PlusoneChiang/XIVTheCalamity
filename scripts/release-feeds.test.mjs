import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./release-feeds.mjs', import.meta.url));
const repository = 'https://github.com/example/launcher';

function run(...args) {
  return spawnSync(process.execPath, [script, ...args], { encoding: 'utf8' });
}

test('升版同步三個檔案，Cargo 失敗時恢復原版號', (t) => {
  const scratch = mkdtempSync(join(tmpdir(), 'release-bump-'));
  t.after(() => rmSync(scratch, { recursive: true, force: true }));
  const backend = join(scratch, 'backend');
  const scripts = join(scratch, 'scripts');
  const fixture = join(scripts, 'release-feeds.mjs');
  mkdirSync(join(backend, 'src'), { recursive: true });
  mkdirSync(scripts);
  copyFileSync(script, fixture);
  writeFileSync(join(backend, 'src', 'lib.rs'), '');
  const files = ['Cargo.toml', 'Cargo.lock', 'tauri.conf.json'].map((name) => join(backend, name));
  writeFileSync(files[0], '[package]\nname = "launcher"\nversion = "2.4.0"\nedition = "2024"\n');
  writeFileSync(files[1], 'version = 4\n\n[[package]]\nname = "launcher"\nversion = "2.4.0"\n');
  writeFileSync(files[2], '{"version":"2.4.0","identifier":"example.launcher"}\n');
  function bump(version) {
    return spawnSync(process.execPath, [fixture, 'bump', version], { encoding: 'utf8' });
  }

  const result = bump('3.0.0-beta.1');
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /v3\.0\.0-beta\.1/);
  const updated = files.map((file) => readFileSync(file, 'utf8'));
  assert.match(updated[0], /version = "3\.0\.0-beta\.1"/);
  assert.match(updated[1], /version = "3\.0\.0-beta\.1"/);
  assert.deepEqual(JSON.parse(updated[2]), { version: '3.0.0-beta.1', identifier: 'example.launcher' });

  rmSync(join(backend, 'src', 'lib.rs'));
  assert.equal(bump('3.0.0-beta.2').status, 1);
  assert.deepEqual(files.map((file) => readFileSync(file, 'utf8')), updated);
});

test('準備更新資訊時驗證三平台簽章並擷取指定版本的說明', (t) => {
  const scratch = mkdtempSync(join(tmpdir(), 'release-feeds-'));
  t.after(() => rmSync(scratch, { recursive: true, force: true }));
  const version = '3.0.0-beta.1';
  const tag = `v${version}`;
  const backend = join(scratch, 'backend');
  const scripts = join(scratch, 'scripts');
  const fixture = join(scripts, 'release-feeds.mjs');
  mkdirSync(backend);
  mkdirSync(scripts);
  copyFileSync(script, fixture);
  writeFileSync(join(backend, 'Cargo.toml'), `[package]\nversion = "${version}"\n`);
  writeFileSync(join(backend, 'tauri.conf.json'), JSON.stringify({ version }));
  const changelog = join(scratch, 'RELEASE_NOTES.md');
  const notes = '#### 🇹🇼 zh-TW\n- 更新說明\n\n#### 🇺🇸 English\n- Release notes';
  writeFileSync(changelog, ['# Release Notes', '', `## ${tag}0`, '- 另一個測試版', '', `## ${tag}`,
    notes, '', '## v2.4.0', '- 舊版說明', ''].join('\n').replaceAll('\n', '\r\n'));
  const artifacts = join(scratch, 'artifacts');
  const output = join(scratch, 'output');
  const manifestPath = join(output, 'manifest.json');
  const notesPath = join(output, 'release-notes.md');
  const assets = ['Launcher.app.tar.gz', 'Launcher.AppImage', 'Launcher-setup.exe'];
  for (const [index, asset] of assets.entries()) {
    const directory = join(artifacts, String(index));
    mkdirSync(directory, { recursive: true });
    writeFileSync(join(directory, asset), '測試套件');
    writeFileSync(join(directory, `${asset}.sig`), `簽章 ${index}\n`);
  }
  function runFixture(...args) {
    return spawnSync(process.execPath, [fixture, ...args], { encoding: 'utf8' });
  }
  function prepare(directory = output) {
    return runFixture('prepare', tag, repository, artifacts, directory);
  }

  assert.equal(runFixture('validate', tag).status, 0);
  assert.equal(runFixture('validate', 'v01.0.0').status, 1);
  const prepared = prepare();
  assert.equal(prepared.status, 0, prepared.stderr);
  const manifest = JSON.parse(readFileSync(manifestPath));
  assert.equal(manifest.version, version);
  assert.equal(manifest.notes, notes);
  assert.equal(readFileSync(notesPath, 'utf8'), `${notes}\n`);
  const platforms = ['darwin-aarch64', 'linux-x86_64', 'windows-x86_64'];
  for (const [index, platform] of platforms.entries()) {
    assert.deepEqual(manifest.platforms[platform], {
      url: `${repository}/releases/download/${tag}/${assets[index]}`,
      signature: `簽章 ${index}`,
    });
  }

  for (const contents of [`## ${tag}\n\n## v2.4.0\n- 舊版說明`, '## v2.4.0\n- 舊版說明']) {
    writeFileSync(changelog, contents);
    const preparedWithoutNotes = prepare();
    assert.equal(preparedWithoutNotes.status, 0, preparedWithoutNotes.stderr);
    assert.equal(Object.hasOwn(JSON.parse(readFileSync(manifestPath)), 'notes'), false);
    assert.equal(readFileSync(notesPath, 'utf8'), '');
  }

  rmSync(join(artifacts, '2', `${assets[2]}.sig`));
  assert.equal(prepare(join(scratch, 'invalid')).status, 1);
  assert.equal(existsSync(join(scratch, 'invalid', 'manifest.json')), false);
});

test('測試通道會升級到較新的正式版並防止舊工作覆蓋', (t) => {
  const scratch = mkdtempSync(join(tmpdir(), 'release-feeds-'));
  t.after(() => rmSync(scratch, { recursive: true, force: true }));
  const manifest = join(scratch, 'incoming.json');
  const feeds = join(scratch, 'feeds');
  const platforms = Object.fromEntries(['darwin-aarch64', 'linux-x86_64', 'windows-x86_64'].map((platform) => [
    platform, { url: `${repository}/${platform}`, signature: '測試簽章' },
  ]));
  function promote(version) {
    writeFileSync(manifest, JSON.stringify({ version, platforms }));
    const result = run('promote', `v${version}`, manifest, feeds);
    assert.equal(result.status, 0, result.stderr);
  }
  function versionOf(feed) {
    return JSON.parse(readFileSync(join(feeds, feed))).version;
  }

  promote('3.0.0-beta.2');
  promote('3.0.0-beta.10');
  promote('3.0.0-beta.3');
  assert.equal(versionOf('pre-release.json'), '3.0.0-beta.10');
  assert.equal(existsSync(join(feeds, 'release.json')), false);
  promote('3.0.0');
  promote('3.0.0-beta.11');
  promote('2.9.0');
  assert.equal(versionOf('pre-release.json'), '3.0.0');
  assert.equal(versionOf('release.json'), '3.0.0');
  promote('3.0.1-beta');
  assert.equal(versionOf('pre-release.json'), '3.0.1-beta');
  assert.equal(versionOf('release.json'), '3.0.0');
});
