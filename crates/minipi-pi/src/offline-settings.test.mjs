import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import test from 'node:test';

const source = fs.readFileSync(new URL('./offline-settings.mjs', import.meta.url), 'utf8');
const packageName = '@earendil-works/pi-coding-agent';
const binaryName = process.platform === 'win32' ? 'pi.cmd' : 'pi';

function fixture(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'minipi-sdk-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const home = path.join(root, 'home');
  const cwd = path.join(root, 'workspace');
  fs.mkdirSync(home);
  fs.mkdirSync(cwd);
  const history = path.join(root, 'session.jsonl');
  const contents = JSON.stringify({ type: 'session', id: 'fixture-session' }) + '\n';
  fs.writeFileSync(history, contents);
  const sentinel = path.join(root, 'launcher-executed');
  const write = (file, content) => {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, content);
    return file;
  };
  const sdk = (directory, marker) => {
    write(path.join(directory, 'package.json'), JSON.stringify({ name: packageName, type: 'module', main: 'dist/core/session-manager.js' }));
    write(path.join(directory, 'dist/core/session-manager.js'),
      `export function migrateSessionEntries(entries) { entries.push({ marker: ${JSON.stringify(marker)} }); }`);
    return directory;
  };
  const managed = (install, marker, version = '1.0.2') => {
    write(path.join(install, 'current-version'), version + '\n');
    return sdk(path.join(install, 'releases', version, 'node_modules', packageName), marker);
  };
  const launcher = (file) => {
    write(file, `#!/bin/sh\nprintf executed > '${sentinel}'\nexit 99\n`);
    fs.chmodSync(file, 0o755);
    return file;
  };
  const run = (env = {}) => {
    const snapshot = (directory) => fs.readdirSync(directory, { withFileTypes: true })
      .flatMap((entry) => {
        const file = path.join(directory, entry.name);
        if (entry.isDirectory()) return snapshot(file);
        const stat = fs.lstatSync(file);
        return [[file, stat.mtimeMs, entry.isSymbolicLink()
          ? fs.readlinkSync(file) : fs.readFileSync(file).toString('base64')]];
      });
    const before = snapshot(root);
    const result = spawnSync(process.execPath,
      ['--input-type=module', '--eval', source, '--', '--history', history, 'fixture-session'],
      { cwd, env: { HOME: home, USERPROFILE: home, PATH: '', ...env }, encoding: 'utf8', timeout: 5000 });
    assert.ifError(result.error);
    assert.equal(fs.existsSync(sentinel), false, 'discovery executed a launcher');
    assert.equal(fs.readFileSync(history, 'utf8'), contents, 'helper wrote session history');
    assert.deepEqual(snapshot(root), before, 'helper changed fixture files or stores');
    return result;
  };
  const expect = (marker, env) => {
    const result = run(env);
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(JSON.parse(result.stdout), { entries: [{ marker }] });
  };
  return { root, home, cwd, write, sdk, managed, launcher, run, expect,
    install: path.join(home, '.pi/agent/install') };
}

test('default home managed installation without a launcher', (t) => {
  const f = fixture(t);
  f.managed(f.install, 'home');
  f.expect('home');
});

test('custom managed root precedes default home', (t) => {
  const f = fixture(t);
  f.managed(f.install, 'home');
  const custom = path.join(f.root, 'custom/install');
  f.managed(custom, 'custom');
  f.expect('custom', { PI_MANAGED_INSTALL_ROOT: custom });
});

for (const symlink of [false, true]) {
  test(`${symlink ? 'symlinked' : 'direct'} PATH managed launcher precedes home and managed hint`, (t) => {
    const f = fixture(t);
    f.managed(f.install, 'home');
    const install = path.join(f.root, 'selected/install');
    f.managed(install, 'selected');
    let binary = f.launcher(path.join(f.root, 'selected/bin', binaryName));
    if (symlink) {
      const alias = path.join(f.root, 'aliases', binaryName);
      fs.mkdirSync(path.dirname(alias));
      fs.symlinkSync(binary, alias);
      binary = alias;
    }
    f.expect('selected', { PATH: path.dirname(binary), PI_MANAGED_INSTALL_ROOT: f.install });
  });
}

test('MINIPI_PI_PATH managed launcher precedes PATH installation', (t) => {
  const f = fixture(t);
  f.managed(f.install, 'home');
  f.managed(path.join(f.root, 'selected/install'), 'selected');
  const selected = f.launcher(path.join(f.root, 'selected/bin', binaryName));
  const other = f.launcher(path.join(f.home, '.pi/agent/bin', binaryName));
  f.expect('selected', { MINIPI_PI_PATH: selected, PATH: path.dirname(other) });
});

for (const symlink of [false, true]) {
  test(`${symlink ? 'npm symlink' : 'direct legacy'} package executable`, (t) => {
    const f = fixture(t);
    f.managed(f.install, 'home');
    f.sdk(path.join(f.cwd, 'node_modules', packageName), 'workspace');
    const sdk = f.sdk(path.join(f.root, 'legacy'), 'legacy');
    let binary = f.launcher(path.join(sdk, 'dist/cli.js'));
    if (symlink) {
      const alias = path.join(f.root, 'npm-bin', binaryName);
      fs.mkdirSync(path.dirname(alias));
      fs.symlinkSync(binary, alias);
      binary = alias;
    }
    f.expect('legacy', { MINIPI_PI_PATH: binary, PI_MANAGED_INSTALL_ROOT: f.install });
    if (symlink) f.expect('legacy', { PATH: path.dirname(binary), PI_MANAGED_INSTALL_ROOT: f.install });
  });
}

test('explicit SDK overrides retain priority', (t) => {
  const f = fixture(t);
  f.managed(f.install, 'home');
  const explicit = f.sdk(path.join(f.root, 'explicit'), 'explicit');
  const packageDir = f.sdk(path.join(f.root, 'package-dir'), 'package-dir');
  f.expect('explicit', { MINIPI_PI_SDK_PATH: explicit, PI_PACKAGE_DIR: packageDir });
  f.expect('package-dir', { PI_PACKAGE_DIR: packageDir });
});

for (const hint of ['MINIPI_PI_SDK_PATH', 'PI_PACKAGE_DIR']) {
  test(`invalid ${hint} fails despite valid home installation`, (t) => {
    const f = fixture(t);
    f.managed(f.install, 'home');
    const result = f.run({ [hint]: path.join(f.root, 'missing') });
    assert.equal(result.status, 1);
    assert.equal(result.stdout, '');
    assert.match(result.stderr, /ENOENT|Cannot locate installed Pi SDK/);
    const wrong = f.sdk(path.join(f.root, 'wrong-package'), 'wrong');
    f.write(path.join(wrong, 'package.json'), '{"name":"another-package","type":"module"}');
    const rejected = f.run({ [hint]: wrong });
    assert.equal(rejected.status, 1);
    assert.equal(rejected.stdout, '');
    assert.match(rejected.stderr, /Cannot locate installed Pi SDK/);
  });
}

test('workspace npm fallback imports migration module', (t) => {
  const f = fixture(t);
  f.sdk(path.join(f.cwd, 'node_modules', packageName), 'workspace');
  f.expect('workspace');
});

test('workspace npm installation precedes unrelated default home', (t) => {
  const f = fixture(t);
  f.managed(f.install, 'home');
  f.sdk(path.join(f.cwd, 'node_modules', packageName), 'workspace');
  f.expect('workspace');
  f.expect('home', { PI_MANAGED_INSTALL_ROOT: f.install });
});

test('active version is re-read on each invocation and accepts launcher-safe names', (t) => {
  const f = fixture(t);
  f.managed(f.install, 'first');
  f.expect('first');
  f.managed(f.install, 'second', '2.0.0_preview+build-1');
  f.expect('second');
});

const invalidCases = [
  ['missing version', null], ['empty version', ''], ['dot', '.'], ['parent', '..'],
  ['traversal', '../escape'], ['slash', 'a/b'], ['backslash', 'a\\b'],
  ['space', '1.0.2 '], ['embedded newline', '1.0\n2'], ['punctuation', '1:2'],
  ['tab', '1.0.2\t'], ['extra newline', '1.0.2\n\n'],
  ['missing release', '9.9.9'], ['malformed manifest', 'malformed'],
  ['wrong package name', 'wrong'], ['incomplete release', 'incomplete'],
];
for (const [name, version] of invalidCases) {
  test(`invalid automatic candidate: ${name}, with failure and npm fallback`, (t) => {
    const f = fixture(t);
    if (version !== null) f.write(path.join(f.install, 'current-version'), version);
    const candidate = path.join(f.install, 'releases', version ?? 'unused', 'node_modules', packageName);
    if (version !== null && !['9.9.9', 'malformed', 'wrong', 'incomplete'].includes(version)) {
      f.sdk(candidate, 'unsafe-version');
    }
    if (version === 'malformed') f.write(path.join(candidate, 'package.json'), '{');
    if (version === 'wrong') f.write(path.join(candidate, 'package.json'), '{"name":"another-package"}');
    if (version === 'incomplete') fs.mkdirSync(candidate, { recursive: true });
    // A different complete release must never be selected by scanning.
    f.sdk(path.join(f.install, 'releases', 'unselected', 'node_modules', packageName), 'unselected');
    const result = f.run();
    assert.equal(result.status, 1);
    assert.equal(result.stdout, '');
    assert.match(result.stderr, /Pi SDK is unavailable/);
    f.sdk(path.join(f.cwd, 'node_modules', packageName), 'fallback');
    f.expect('fallback');
  });
}

test('invalid selected launcher and managed hint fall back to valid home', (t) => {
  const f = fixture(t);
  f.managed(f.install, 'home');
  const binary = f.launcher(path.join(f.root, 'invalid/bin', binaryName));
  f.expect('home', { MINIPI_PI_PATH: binary, PATH: path.dirname(binary),
    PI_MANAGED_INSTALL_ROOT: path.join(f.root, 'missing'), PI_CODING_AGENT_DIR: path.join(f.root, 'config') });
});
