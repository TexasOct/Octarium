// Resume grant: only the changed public-registration target; no wider gates.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { spawnSync } = require('node:child_process');
const hash = bytes => crypto.createHash('sha256').update(bytes).digest('hex');
function files(root) {
  return fs.readdirSync(root, { withFileTypes: true }).flatMap(e => e.isDirectory() ? files(path.join(root, e.name)) : [path.join(root, e.name)]);
}
const inputs = ['Cargo.toml', 'Cargo.lock', ...files('crates'), ...files('apps')]
  .filter(p => /\.(?:rs|toml|json|md|ftl|mjs|lock)$/.test(p)).sort();
const inventory = Object.fromEntries(inputs.map(p => [p, hash(fs.readFileSync(p))]));
const inventoryPath = path.join(__dirname, 'focused-r2-input-sha256.json');
fs.writeFileSync(inventoryPath, JSON.stringify(inventory, null, 2) + '\n');
const original = JSON.parse(fs.readFileSync(path.join(__dirname, 'focused-input-sha256.json')));
const priorChanged = Object.keys(original).filter(p => original[p] !== inventory[p]);
const args = ['test', '-p', 'minipi-ui-framework', '--test', 'public_registration', '--locked', '--offline', '-j1', '-v', '--', '--test-threads=1'];
const log = path.join(__dirname, 'focused-public-r2.log');
const fd = fs.openSync(log, 'w');
const started = new Date().toISOString();
const target = '/tmp/minipi-host-c4-target';
const result = spawnSync('cargo', args, { env: { ...process.env, CARGO_TARGET_DIR: target }, stdio: ['ignore', fd, fd] });
fs.closeSync(fd);
const afterChanged = inputs.filter(p => inventory[p] !== hash(fs.readFileSync(p)));
fs.writeFileSync(path.join(__dirname, 'focused-public-r2.receipt.json'), JSON.stringify({
  command: ['cargo', ...args], cwd: process.cwd(), target, started, finished: new Date().toISOString(),
  exit: result.status, signal: result.signal, error: result.error && String(result.error),
  inputManifest: path.basename(inventoryPath), inputManifestSha256: hash(fs.readFileSync(inventoryPath)),
  changedFromPriorFocusedInventory: priorChanged, changesDuringCommand: afterChanged,
  logSha256: hash(fs.readFileSync(log)),
  sourceProvenance: 'Original c4-owned target; no copied local-package cache. Verbose log must show local public_registration.rs rustc and c4 manifest. Inventory is bounded local source, not an exact dependency compile graph.',
}, null, 2) + '\n');
console.log(JSON.stringify({ exit: result.status, log, priorChanged, afterChanged }));
process.exitCode = result.status ?? 1;
