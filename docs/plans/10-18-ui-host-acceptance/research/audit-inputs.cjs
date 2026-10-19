// Read-only source/assertion inventory; never invokes Cargo or executes tests.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const baseline = '/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/baseline';
const current = process.cwd();
const out = __dirname;
const sha = bytes => crypto.createHash('sha256').update(bytes).digest('hex');
const owners = ['minipi-ui-framework', 'minipi-ui', 'minipi-workspace-ui', 'minipi-shell-ui', 'minipi-app-ui', 'minipi-sessions-ui', 'minipi-terminal-ui', 'minipi-files-ui', 'minipi-subagents-ui'];
function walk(root) {
  return fs.readdirSync(root, { withFileTypes: true }).flatMap(e => e.isDirectory() ? walk(path.join(root, e.name)) : [path.join(root, e.name)]);
}
const entries = [];
for (const owner of owners) {
  for (const oldPath of walk(path.join(baseline, 'crates', owner)).filter(p => p.endsWith('.rs'))) {
    const bytes = fs.readFileSync(oldPath), text = bytes.toString();
    // Lexical identities only. Exact file/prefix equality below is the evidence
    // that complete original test bodies and assertions survived in this lane.
    const names = [...text.matchAll(/#\[(?:gpui_kit::)?test(?:\([^\]]*\))?\][\s\S]*?\b(?:async\s+)?fn\s+(\w+)\s*\(/g)].map(m => m[1]);
    if (!names.length) continue;
    const relative = path.relative(baseline, oldPath);
    const newPath = path.join(current, relative);
    const after = fs.existsSync(newPath) ? fs.readFileSync(newPath) : null;
    const preserved = after && bytes.equals(after) ? 'exact-file' : after && after.subarray(0, bytes.length).equals(bytes) ? 'exact-prefix' : after && relative.endsWith('/tests/architecture.rs') && after.toString().includes(text.slice(text.indexOf('///'))) ? 'exact-original-test-after-import-additions' : 'needs-review';
    entries.push({ path: relative, baselineSha256: sha(bytes), currentSha256: after && sha(after), preservation: preserved, originalTestNames: names,
      candidateOwner: owner === 'minipi-workspace-ui' && /src\/(dock|registration|snapshot)/.test(relative) ? 'framework tests; C1/C3 must map exact bodies/assertions before source retirement' : 'same current owner; no C4 move',
    });
  }
}
fs.writeFileSync(path.join(out, 'original-test-inventory.json'), JSON.stringify({ baseline, current, scope: 'Original Rust test-bearing files in nine host-related packages; lexical test names, exact bytes/prefix preservation. Not execution or semantic migration proof.', entries }, null, 2) + '\n');
const sourceRetirements = [
 ['crates/minipi-workspace-ui/src/registration.rs', 'crates/minipi-ui-framework/src/registry.rs'],
 ['crates/minipi-workspace-ui/src/registration/placeholder.rs', 'crates/minipi-ui-framework/src/dock/placeholder.rs'],
 ['crates/minipi-workspace-ui/src/dock/presentation.rs', 'crates/minipi-ui-framework/src/panel/presentation.rs'],
 ['crates/minipi-workspace-ui/src/dock/material.rs', 'crates/minipi-ui-framework/src/dock/skin.rs'],
 ['crates/minipi-workspace-ui/src/snapshot.rs', 'crates/minipi-ui-framework/src/snapshot.rs'],
];
fs.writeFileSync(path.join(out, 'source-retirements.json'), JSON.stringify(sourceRetirements.map(([old, destination]) => ({ old, destination, oldExists: fs.existsSync(old), destinationExists: fs.existsSync(destination), verdict: 'open: byte presence is not adoption/retirement proof' })), null, 2) + '\n');
const incoming = ['all-tests', 'check', 'clippy', 'doc', 'fmt', 'remaining', 'scoped-fmt', 'session-focused'];
const receipts = incoming.map(name => {
  const source = `/tmp/minipi-host-adoption-${name}.log`;
  if (!fs.existsSync(source)) return { source, available: false };
  const bytes = fs.readFileSync(source), text = bytes.toString();
  const failures = [...text.matchAll(/thread '([^']+)'[^\n]*panicked at ([^\n]+)/g)].map(m => ({ test: m[1], at: m[2] }));
  // Preserve the complete failed suite in the lane's durable evidence.
  fs.copyFileSync(source, path.join(out, `incoming-${name}.log`));
  const exitPath = source.replace(/\.log$/, '.exit');
  return { source, copiedLog: `incoming-${name}.log`, sha256: sha(bytes), exit: fs.existsSync(exitPath) ? Number(fs.readFileSync(exitPath, 'utf8').trim()) : null, testResults: text.match(/^test result:.*$/gm) || [], failures, provenance: 'incoming C1 raw receipt; not a C4 execution or exact-current-source control' };
});
fs.writeFileSync(path.join(out, 'incoming-evidence.json'), JSON.stringify(receipts, null, 2) + '\n');
console.log(JSON.stringify({ files: entries.length, originalTestIdentities: entries.reduce((sum, e) => sum + e.originalTestNames.length, 0), preservation: entries.reduce((counts, e) => ({ ...counts, [e.preservation]: (counts[e.preservation] || 0) + 1 }), {}), incomingLogs: receipts.length }, null, 2));
