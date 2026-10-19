// Bounded parent-granted C4 batch; no workspace or consumer acceptance.
const fs = require('node:fs');
const path = require('node:path');
const { spawn } = require('node:child_process');
const crypto = require('node:crypto');
const evidence = __dirname;
const target = '/tmp/minipi-host-c4-target';
const cwd = process.cwd();
const commands = [
  ['public', ['test', '-p', 'minipi-ui-framework', '--test', 'architecture', '--test', 'public_registration', '--locked', '--offline', '-j1', '--', '--test-threads=1']],
  ['doc', ['test', '-p', 'minipi-ui-framework', '--doc', '--locked', '--offline', '-j1']],
];
async function run(name, args) {
  const started = new Date().toISOString();
  const log = path.join(evidence, `focused-${name}.log`);
  const out = fs.openSync(log, 'w');
  const child = spawn('cargo', args, { cwd, env: { ...process.env, CARGO_TARGET_DIR: target }, stdio: ['ignore', out, out] });
  const result = await new Promise(resolve => {
    child.on('error', error => resolve({ exit: null, error: String(error) }));
    child.on('close', (exit, signal) => resolve({ exit, signal }));
  });
  fs.closeSync(out);
  fs.writeFileSync(path.join(evidence, `focused-${name}.receipt.json`), JSON.stringify({
    command: ['cargo', ...args], cwd, target, started, finished: new Date().toISOString(), ...result,
    inputManifest: 'focused-input-sha256.json',
    logSha256: crypto.createHash('sha256').update(fs.readFileSync(log)).digest('hex'),
  }, null, 2) + '\n');
}
(async () => { for (const [name, args] of commands) await run(name, args); })().catch(error => { console.error(error); process.exitCode = 1; });
