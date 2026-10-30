#!/usr/bin/env node
import { readFileSync, writeFileSync, existsSync, mkdirSync, unlinkSync } from 'node:fs';
import { resolve, dirname, join } from 'node:path';
import { homedir } from 'node:os';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';

export const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const once = (source, old, replacement) => {
  if (source.split(old).length !== 2) throw new Error(`Monitoring replacement count mismatch: ${old.slice(0, 100)}`);
  return source.replace(old, () => replacement);
};
export function patchContent(path, input) {
  let source = input;
  const bundle = path.startsWith('bundle/');
  const importPath = bundle ? '../src/minipi-monitoring.js' : path.includes('/extension/') ? '../minipi-monitoring.js' : '../../minipi-monitoring.js';
  const isRpc = path === 'src/extension/rpc.js' || path === 'bundle/chunk-V3BIUPLU.js';
  const isForeground = path === 'src/runs/foreground/execution.js' || path === 'bundle/chunk-XMFLCKMQ.js';
  const isLaunch = path === 'src/runs/background/async-execution.js' || path === 'bundle/chunk-XMFLCKMQ.js';
  const isChild = path === 'src/runs/background/run-child-session.js';
  if (isRpc) {
    source = `import { monitoringCapabilities, attachMonitoring, monitoringQuery, withInventoryCompanion } from ${JSON.stringify(importPath)};\n` + source;
    const statusCall = 'buildAsyncStatusSnapshotForState(options.state, sessionId, projectionOptions)';
    if (source.split(statusCall).length !== 3) throw new Error('Expected both full inventory RPC branches');
    source = source.replaceAll(statusCall, `withInventoryCompanion(${statusCall}, sessionId)`);
    source = once(source, 'function pingData(ctx, options) {', 'function pingData(ctx, options) {');
    // The injection is scoped to ping's capabilities object, shared by ready.
    const position = source.indexOf('function pingData(ctx, options) {');
    source = source.slice(0, position) + once(source.slice(position), 'capabilities: {', 'capabilities: { ...monitoringCapabilities(ctx),');
    source = once(source, '"ping", "status", "manage", "spawn", "steer", "interrupt", "stop", "resume", "cost"', '"ping", "observe", "inspect", "status", "manage", "spawn", "steer", "interrupt", "stop", "resume", "cost"');
    source = once(source, 'async function handleRequest(request, options, fleetKeys) {', `async function handleRequest(request, options, fleetKeys) {\n  if (request.method === "observe" || request.method === "inspect") return monitoringQuery(request, options, ${bundle ? 'readSessionHistoryTail' : 'readMonitoringHistory'});`);
    if (!bundle) source = 'import { readSessionHistoryTail as readMonitoringHistory } from "../runs/background/fleet-view.js";\n' + source;
    source = once(source, 'function registerSubagentRpcBridge(options) {', 'function registerSubagentRpcBridge(options) {\n  const monitoring = attachMonitoring(options);');
    source = once(source, 'request = parseRequest(raw);', 'request = parseRequest(raw);\n      if (request.method === "ping") monitoring.attach();');
    source = once(source, 'emitReady: (ctx) => {', 'emitReady: (ctx) => {\n      monitoring.attach();');
    source = once(source, bundle ? 'dispose: () => {\n      if (typeof unsubscribe === "function") unsubscribe();' : 'dispose: () => {\n            if (typeof unsubscribe === "function")', bundle ? 'dispose: () => {\n      monitoring.dispose();\n      if (typeof unsubscribe === "function") unsubscribe();' : 'dispose: () => {\n            monitoring.dispose();\n            if (typeof unsubscribe === "function")');
  }
  if (isForeground || isChild) {
    source = `import { createMonitoringCapture } from ${JSON.stringify(importPath)};\n` + source;
    const name = isChild ? 'raw' : 'evt';
    source = once(source, `const processEvent = (${name}) => {`, `let minipiCapture;\n        const processEvent = (${name}) => {\n            minipiCapture?.event(${name});`);
    source = once(source, 'session = created;', `session = created;\n        minipiCapture = createMonitoringCapture(${isChild
      ? '{ detached: true, runId: input.childEventContext?.runId, index: input.childEventContext?.stepIndex ?? 0, label: input.childEventContext?.agent, task: input.prompt }'
      : '{ ownerSessionUuid: options.parentSessionId, runId: options.runId, index: options.index ?? 0, label: agent.name, task }'}, created);`);
    if (isChild) source = once(source, 'resolve(result);', 'minipiCapture?.finish(result.exitCode === 0 ? "complete" : "failed");\n                resolve(result);');
    else source = once(source, bundle ? 'resolve10(code);' : 'resolve(code);', `minipiCapture?.finish(code === 0 ? "complete" : "failed");\n        ${bundle ? 'resolve10' : 'resolve'}(code);`);
  }
  if (isLaunch) {
    source = `import { registerDetachedMonitoring } from ${JSON.stringify(importPath)};\n` + source;
    source = once(source, 'writePrivateAtomicJson(cfgPath, launchConfig);', 'launchConfig.minipiMonitoring = registerDetachedMonitoring(cfg, runnerProcessInstanceId);\n    writePrivateAtomicJson(cfgPath, launchConfig);');
    source = once(source, 'const runnerEnv = {', 'const runnerEnv = {');
    // Place after inherited env spread, so nested runners get their own exact grant.
    source = once(source, '...omitGitRoutingEnv(omitExtensionBindingsEnv(process.env)),', '...omitGitRoutingEnv(omitExtensionBindingsEnv(process.env)),\n      MINIPI_SUBAGENTS_MONITOR: launchConfig.minipiMonitoring ? JSON.stringify(launchConfig.minipiMonitoring) : undefined,');
  }
  if (path === 'src/runs/shared/child-session.js' || path === 'bundle/chunk-26C3WLYQ.js') {
    source = once(source, 'subscribe: (listener) => session.subscribe((event) => listener(event)),', `monitorCommit: (message) => {\n          const entry = session.sessionManager.getBranch().find(entry => entry.type === "message" && entry.message === message);\n          return entry ? { canonicalId: entry.id, committedThrough: session.sessionManager.getLeafId() } : undefined;\n        },\n        subscribe: (listener) => session.subscribe((event) => listener(event)),`);
  }
  if (path === 'src/runs/shared/async-status-projection.js' || path === 'bundle/chunk-NNLASTQE.js') {
    source = `import { linkInventoryNode, fitInventoryLinks } from ${JSON.stringify(importPath)};\n` + source;
    // The run's own single child and each materialized lane get an explicit
    // link from the actual job.asyncId + execution-assigned flat step index.
    const start = source.indexOf('function projectRun(job, ctx, depth, childrenByParent, liveRoots, omitSteps = false) {');
    const end = source.indexOf('function snapshotBytes(', start);
    if (start < 0 || end < 0) throw new Error('Missing full inventory projection boundary');
    let body = source.slice(start, end);
    body = once(body, 'return projectStep(step, index, childDepth, ctx);', 'return linkInventoryNode(projectStep(step, index, childDepth, ctx), job, index);');
    body = once(body, 'return node;', 'return job.mode === "single" || omitSteps ? linkInventoryNode(node, job, 0) : node;');
    source = source.slice(0, start) + body + source.slice(end);
    const projectionStart = source.indexOf('function projectAsyncStatusSnapshot(jobs, options = {}) {');
    const projectionBody = once(source.slice(projectionStart), 'if (full) {', 'if (full) {\n      fitInventoryLinks(snapshot, caps.maxSerializedBytes);');
    source = source.slice(0, projectionStart) + projectionBody;
  }
  if (path === 'src/runs/background/async-job-tracker.js' || path === 'bundle/chunk-V3BIUPLU.js') {
    source = `import { inventoryChanged, inventoryMonitoringError } from ${JSON.stringify(importPath)};\n` + source;
    // This callback runs after a native registered-path event has refreshed the
    // execution-owned job, including changes outside the bounded renderer key.
    const start = source.indexOf('const scheduleJobRefresh = '), end = source.indexOf('const watchJob = ', start);
    if (start < 0 || end < 0) throw new Error('Missing native inventory callback');
    let body = source.slice(start, end);
    body = once(body, 'if (job && refreshJob(job))', 'if (job && (refreshJob(job), inventoryChanged(state), true))');
    source = source.slice(0, start) + body + source.slice(end);
    source = once(source, 'const useNativeWatcher = () => shouldUseNativeFsWatch("async-job-tracker", options.platform);', 'const useNativeWatcher = () => true;');
    const watchStart = source.indexOf('const watchJob = '), watchEnd = source.indexOf('const watchAsyncRoot = ', watchStart);
    let watchBody = source.slice(watchStart, watchEnd);
    const failedWatch = /catch\s*\{\s*return false;\s*\}/g;
    if ([...watchBody.matchAll(failedWatch)].length !== 1) throw new Error('Missing native watch failure boundary');
    watchBody = watchBody.replace(failedWatch, 'catch { inventoryMonitoringError(state); return false; }');
    watchBody = once(watchBody, 'watcher.on("error", () => {', 'watcher.on("error", () => {\n        inventoryMonitoringError(state);');
    source = source.slice(0, watchStart) + watchBody + source.slice(watchEnd);
  }
  return source;
}

export function install(root, restore = false) {
  if (JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).version !== '0.81.0') throw new Error('Only pi-subagents 0.81.0 is supported');
  const manifest = JSON.parse(readFileSync(new URL('./pi-subagents-monitoring.patch.json', import.meta.url), 'utf8'));
  const backupRoot = join(root, '.minipi-monitoring-backup');
  const module = readFileSync(new URL('../crates/pi/assets/pi-subagents-monitoring.mjs', import.meta.url), 'utf8');
  const moduleTarget = join(root, 'src/minipi-monitoring.js');
  if (hash(module) !== manifest.moduleSha256) throw new Error('Repo monitoring module hash mismatch');
  if (existsSync(moduleTarget) && hash(readFileSync(moduleTarget)) !== manifest.moduleSha256) throw new Error('Unknown monitoring module hash');
  // Validate all targets and original backups before any mutation. The input is
  // exact 0.81.0 with the full-tree/history patch already applied.
  const changes = manifest.files.map(entry => {
    const target = join(root, entry.path), backup = join(backupRoot, entry.path);
    const current = readFileSync(target, 'utf8'), digest = hash(current);
    if (![entry.sha256, entry.patchedSha256].includes(digest)) throw new Error(`Unknown file hash (apply full-tree first): ${entry.path}`);
    if (digest === entry.patchedSha256 || existsSync(backup)) {
      if (!existsSync(backup) || hash(readFileSync(backup)) !== entry.sha256) throw new Error(`Missing or invalid monitoring backup: ${entry.path}`);
    }
    const original = digest === entry.sha256 ? current : readFileSync(backup, 'utf8');
    const content = restore ? original : patchContent(entry.path, original);
    if (hash(content) !== (restore ? entry.sha256 : entry.patchedSha256)) throw new Error(`Monitoring patched hash mismatch: ${entry.path}`);
    return { target, backup, original, content, changed: current !== content };
  });
  if (!restore && !existsSync(moduleTarget)) writeFileSync(moduleTarget, module, { flag: 'wx' });
  for (const change of changes) {
    if (!restore && !existsSync(change.backup)) { mkdirSync(dirname(change.backup), { recursive: true }); writeFileSync(change.backup, change.original, { flag: 'wx' }); }
    if (change.changed) writeFileSync(change.target, change.content);
  }
  if (restore && existsSync(moduleTarget)) unlinkSync(moduleTarget);
  return changes.filter(change => change.changed).length;
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const root = resolve(args.find(arg => !arg.startsWith('--')) ?? join(homedir(), '.pi/agent/npm/node_modules/pi-subagents'));
  console.log(`${install(root, args.includes('--restore'))} files changed; fresh Pi runtime required to adopt monitoring`);
}
