// Source/evidence audit only. No Cargo, builds, tests or repository writes.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { spawnSync } = require('node:child_process');
const assert = require('node:assert/strict');
const baseline = '/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/baseline';
const cwd = process.cwd();
const out = '/tmp/minipi-c4-acceptance';
fs.mkdirSync(out, { recursive: true });
const sha = bytes => crypto.createHash('sha256').update(bytes).digest('hex');
function walk(root, relative = '') {
  return fs.readdirSync(path.join(root, relative), { withFileTypes: true })
    .filter(e => !['.git', 'target'].includes(e.name))
    .flatMap(e => e.isDirectory() ? walk(root, path.join(relative, e.name)) : [path.join(relative, e.name)]);
}
const oldFiles = walk(baseline), newFiles = walk(cwd);
const product = [
  'crates/minipi-ui-framework/tests/architecture.rs',
  'crates/minipi-ui-framework/tests/public_registration.rs',
  'crates/minipi-ui-framework/docs/adding-a-page.md',
];
const all = [...new Set([...oldFiles, ...newFiles])].sort();
const delta = [], patches = [];
for (const relative of all) {
  const oldPath = path.join(baseline, relative), newPath = path.join(cwd, relative);
  const before = fs.existsSync(oldPath) ? fs.readFileSync(oldPath) : null;
  const after = fs.existsSync(newPath) ? fs.readFileSync(newPath) : null;
  const beforeMode = before && (fs.statSync(oldPath).mode & 0o777);
  const afterMode = after && (fs.statSync(newPath).mode & 0o777);
  if (before && after && before.equals(after) && beforeMode === afterMode) continue;
  assert(product.includes(relative) || relative.startsWith('docs/plans/10-18-ui-host-acceptance/research/'), `outside C4 grant: ${relative}`);
  const diff = spawnSync('git', ['diff', '--no-ext-diff', '--no-textconv', '--no-index', '--binary', '--', before ? oldPath : '/dev/null', after ? relative : '/dev/null'], { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 });
  assert([0, 1].includes(diff.status), diff.stderr);
  const lines = diff.stdout.split('\n');
  const additions = lines.filter(line => line.startsWith('+') && !line.startsWith('+++')).length;
  const deletions = lines.filter(line => line.startsWith('-') && !line.startsWith('---')).length;
  const patch = lines.map(line => line.startsWith('diff --git ') ? `diff --git a/${relative} b/${relative}`
    : line.startsWith('--- ') && before ? `--- a/${relative}`
    : line.startsWith('+++ ') && after ? `+++ b/${relative}` : line).join('\n');
  patches.push({ relative, patch });
  delta.push({ path: relative, role: product.includes(relative) ? 'test-or-guide' : 'C4-research-evidence', beforeSha256: before && sha(before), afterSha256: after && sha(after), beforeMode, afterMode, additions, deletions });
}
fs.writeFileSync(path.join(out, 'delta.json'), JSON.stringify({ baseline, cwd, baselineFiles: oldFiles.length, candidateFiles: newFiles.length, delta }, null, 2) + '\n');
fs.writeFileSync(path.join(out, 'baseline-relative.patch'), patches.map(p => p.patch).join(''));
fs.writeFileSync(path.join(out, 'product-baseline-relative.patch'), patches.filter(p => product.includes(p.relative)).map(p => p.patch).join(''));
const inventory = JSON.parse(fs.readFileSync('docs/plans/10-18-ui-host-acceptance/research/original-test-inventory.json'));
assert.equal(inventory.entries.length, 107);
assert(inventory.entries.every(e => e.preservation !== 'needs-review'));
const original = JSON.parse(fs.readFileSync('docs/plans/10-18-ui-host-acceptance/research/focused-input-sha256.json'));
const sourceDiff = Object.keys(original).filter(p => original[p] !== sha(fs.readFileSync(p)));
assert.deepEqual(sourceDiff, ['crates/minipi-ui-framework/tests/public_registration.rs']);
const r2 = JSON.parse(fs.readFileSync('docs/plans/10-18-ui-host-acceptance/research/focused-public-r2.receipt.json'));
assert.equal(r2.exit, 0);
assert.deepEqual(r2.changesDuringCommand, []);
const verbose = fs.readFileSync('docs/plans/10-18-ui-host-acceptance/research/focused-public-r2.log', 'utf8');
assert(verbose.includes('rustc --crate-name public_registration'));
assert(verbose.includes(`(${cwd}/crates/minipi-ui-framework)`));
assert(verbose.includes('5 passed; 0 failed'));
const depInfo = '/tmp/minipi-host-c4-target/debug/build/minipi-ui-framework/4739933a8ab1e764/out/public_registration-4739933a8ab1e764.d';
assert(fs.existsSync(depInfo));
assert(fs.readFileSync(depInfo, 'utf8').includes('crates/minipi-ui-framework/tests/public_registration.rs'));
fs.copyFileSync(depInfo, path.join(out, 'public_registration.d'));
const git = args => { const r = spawnSync('git', args, { encoding: 'utf8' }); assert.equal(r.status, 0, r.stderr); return r.stdout.trim(); };
assert.equal(git(['diff', '--cached', '--name-only']), '');
const reverse = spawnSync('git', ['apply', '--reverse', '--check', '--whitespace=error', path.join(out, 'product-baseline-relative.patch')], { encoding: 'utf8' });
assert.equal(reverse.status, 0, reverse.stderr);
fs.writeFileSync(path.join(out, 'static-receipt.json'), JSON.stringify({
  baseline, cwd, head: git(['rev-parse', 'HEAD']), noStagedFiles: true,
  baselineFiles: oldFiles.length, candidateFiles: newFiles.length,
  changedPaths: delta.length, productPaths: product.length,
  productAdditions: delta.filter(d => d.role === 'test-or-guide').reduce((s, d) => s + d.additions, 0),
  productDeletions: delta.filter(d => d.role === 'test-or-guide').reduce((s, d) => s + d.deletions, 0),
  unchangedFiles: oldFiles.length - delta.filter(d => d.beforeSha256).length,
  rawIndexInitialHashAvailable: false,
  oldFocusedSourceDiff: sourceDiff,
  provenance: 'Initial focused target built c4 local packages; final test explicitly recompiled c4 test with verbose rustc, original target retained. Dep-info copied; bounded inventory is not exact compile graph.',
  toolingCorrection: 'Original r2 inventory filter omitted .lock and falsely listed Cargo.lock in changedFromPriorFocusedInventory. Original receipt preserved. Direct byte/hash comparison proves unchanged Cargo.lock equal to original focused inventory and baseline; only public_registration.rs differs. Runner filter corrected after execution; no test or product source changed after PASS.',
  cargoLockSha256: sha(fs.readFileSync('Cargo.lock')),
  baselineJsonSha256: sha(fs.readFileSync(path.join(baseline, '..', 'baseline.json'))),
  reversePatchCheck: { exit: reverse.status, stdout: reverse.stdout, stderr: reverse.stderr },
}, null, 2) + '\n');
const evidence = Object.fromEntries(walk(path.join(cwd, 'docs/plans/10-18-ui-host-acceptance/research')).map(p => [p, sha(fs.readFileSync(path.join(cwd, 'docs/plans/10-18-ui-host-acceptance/research', p)))]));
fs.writeFileSync(path.join(out, 'evidence-sha256.json'), JSON.stringify(evidence, null, 2) + '\n');
console.log(JSON.stringify({ result: 'PASS', evidence: out, changedPaths: delta.length, productPaths: product.length, product: delta.filter(d => d.role === 'test-or-guide'), productPatchSha256: sha(fs.readFileSync(path.join(out, 'product-baseline-relative.patch'))), allPatchSha256: sha(fs.readFileSync(path.join(out, 'baseline-relative.patch'))) }, null, 2));
