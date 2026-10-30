import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs';
import { join, dirname } from 'node:path';
import { tmpdir, homedir } from 'node:os';
import { pathToFileURL } from 'node:url';
import { spawn, spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { install, hash } from '../../../../../scripts/patch-pi-subagents-monitoring.mjs';
import { registerHostSdk } from '../../support/host-pi-sdk.mjs';

const installed = process.env.PI_SUBAGENTS_ROOT ?? join(homedir(), '.pi/agent/npm/node_modules/pi-subagents');
const temp = fs.mkdtempSync(join(tmpdir(), 'minipi-monitoring-test-'));
const root = join(temp, 'package');
fs.cpSync(installed, root, { recursive: true, filter: path => !path.slice(installed.length).startsWith('/node_modules') && !path.slice(installed.length).includes('/.minipi-') });
// Read-only resolution of the installed package's hoisted peers in this copy.
fs.symlinkSync(dirname(installed), join(root, 'node_modules'), 'dir');
const manifest = JSON.parse(fs.readFileSync(new URL('../../../../../scripts/pi-subagents-monitoring.patch.json', import.meta.url)));
const installedBefore = manifest.files.map(entry => hash(fs.readFileSync(join(installed, entry.path))));
assert.equal(install(root), manifest.files.length);
const sdk = registerHostSdk();
after(() => {
  sdk.deregister();
  assert.deepEqual(manifest.files.map(entry => hash(fs.readFileSync(join(installed, entry.path)))), installedBefore, 'installed runtime untouched');
  fs.rmSync(temp, { recursive: true, force: true });
});
const load = path => import(pathToFileURL(join(root, path)));
const api = await load('src/minipi-monitoring.js');
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
async function wait(predicate) {
  const deadline = Date.now() + 5000;
  while (!predicate()) { assert.ok(Date.now() < deadline, 'monitor fixture did not settle'); await delay(5); }
}
function fixture(owner = randomUUID()) {
  const listeners = new Map(), hints = [];
  const ctx = { sessionManager: { getSessionId: () => owner, getSessionFile: () => null } };
  const options = { getContext: () => ctx, events: {
    on(name, fn) { const set = listeners.get(name) ?? new Set(); set.add(fn); listeners.set(name, set); return () => { set.delete(fn); if (!set.size) listeners.delete(name); }; },
    emit(name, value) { if (name === 'subagents:observer:v1:changed') hints.push(value); for (const fn of [...listeners.get(name) ?? []]) fn(value); },
  } };
  const monitor = api.attachMonitoring(options); monitor.attach();
  const observe = () => api.monitoringQuery({ method: 'observe' }, options);
  const inspect = target => api.monitoringQuery({ method: 'inspect', requestId: 'exact', params: { target, limit: 100 } }, options, () => undefined);
  const target = node => ({ ...node.identity, epoch: observe().epoch });
  return { owner, options, observe, inspect, target, hints, monitor, listeners };
}
function session(id = randomUUID()) {
  const commits = new Map();
  return { sessionId: id, messages: [], subscribe(fn) { this.listener = fn; return () => { this.listener = undefined; }; },
    steer: async () => {}, followUp: async () => {}, dispose: async () => {}, abort: async () => {},
    monitorCommit: message => commits.get(message),
    emit(type, message, extra = {}) {
      this.listener?.({ type, ...(message ? { message } : {}), ...extra });
      if (type === 'message_end') { this.messages.push(message); commits.set(message, { canonicalId: `record-${commits.size}`, committedThrough: `record-${commits.size}` }); }
    } };
}

test('guarded adoption: repeat, complete backups, source/bundle syntax, wrong version/hash, reverse restore', () => {
  assert.equal(install(root), 0);
  for (const entry of manifest.files) {
    const result = spawnSync(process.execPath, ['--check', join(root, entry.path)], { timeout: 10000, encoding: 'utf8' });
    assert.equal(result.status, 0, `${entry.path}: ${result.stderr}`);
  }
  const entry = manifest.files[0], backup = join(root, '.minipi-monitoring-backup', entry.path), bytes = fs.readFileSync(backup);
  fs.unlinkSync(backup); assert.throws(() => install(root), /backup/); fs.writeFileSync(backup, bytes);
  const packageFile = join(root, 'package.json'), packageText = fs.readFileSync(packageFile, 'utf8');
  fs.writeFileSync(packageFile, '{"version":"0.82.0"}'); assert.throws(() => install(root), /0.81.0/); fs.writeFileSync(packageFile, packageText);
  const file = join(root, entry.path), patched = fs.readFileSync(file); fs.appendFileSync(file, '// unknown'); assert.throws(() => install(root), /Unknown file hash/); fs.writeFileSync(file, patched);
  assert.equal(install(root, true), manifest.files.length);
  for (const entry of manifest.files) assert.equal(hash(fs.readFileSync(join(root, entry.path))), entry.sha256);
  assert.equal(fs.existsSync(join(root, 'src/minipi-monitoring.js')), false);
  assert.equal(install(root), manifest.files.length);
  const treeManifest = JSON.parse(fs.readFileSync(new URL('../../../../../scripts/pi-subagents-full-tree.patch.json', import.meta.url)));
  for (const entry of treeManifest) {
    const backup = join(root, '.minipi-full-tree-backup', entry.path);
    fs.mkdirSync(dirname(backup), { recursive: true });
    fs.copyFileSync(join(installed, '.minipi-full-tree-backup', entry.path), backup);
  }
  const treeScript = new URL('../../../../../scripts/patch-pi-subagents-full-tree.mjs', import.meta.url);
  const tree = () => spawnSync(process.execPath, [treeScript.pathname, root], { encoding: 'utf8', timeout: 10000 });
  assert.notEqual(tree().status, 0, 'full-tree cannot overwrite the monitoring layer');
  assert.equal(install(root, true), manifest.files.length); assert.equal(tree().status, 0, 'restore monitoring first'); assert.equal(install(root), manifest.files.length);
});

test('absolute text/tool capture, event-before-commit ordering and exact canonical identity without text matching', async () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'run', label: 'same', task: 'task' }, child);
  child.subscribe(event => capture.event(event));
  const message = { role: 'assistant', content: [{ type: 'text', text: 'hel' }] };
  child.emit('message_start', message);
  message.content[0].text = 'hello'; child.emit('message_update', message);
  const target = f.target(f.observe().roots[0]);
  assert.equal(f.inspect(target).stream.messages[0].text, 'hello');
  child.emit('message_end', { role: 'user', content: 'steer during assistant' });
  assert.equal(f.inspect(target).stream.messages[0].text, 'hello', 'interleaved steer does not replace active assistant');
  child.emit('message_end', message);
  assert.equal(f.inspect(target).stream.messages.find(part => part.text === 'hello').canonicalId, undefined, 'event precedes persistence');
  await delay(0);
  assert.equal(f.inspect(target).stream.messages.find(part => part.text === 'hello').canonicalId, 'record-1');
  const committed = new Set(['record-0', 'record-1']);
  assert.equal(f.inspect(target).stream.messages.filter(message => !committed.has(message.canonicalId)).length, 0, 'canonical handoff has no duplicate');
  child.emit('tool_execution_start', undefined, { toolCallId: 'call', toolName: 'read' });
  child.emit('tool_execution_update', undefined, { toolCallId: 'call', toolName: 'read', partialResult: { content: [{ type: 'text', text: 'working' }] } });
  assert.equal(f.inspect(target).stream.messages.at(-1).text, 'working');
  child.emit('tool_execution_end', undefined, { toolCallId: 'call', toolName: 'read', result: { content: [{ type: 'text', text: 'done' }] } });
  assert.equal(f.inspect(target).stream.messages.at(-1).text, 'done', 'final tool output survives until canonical message');
  child.emit('message_end', { role: 'toolResult', toolCallId: 'call', toolName: 'read', content: [{ type: 'text', text: 'done' }] });
  await delay(0);
  assert.equal(f.inspect(target).stream.messages.filter(message => message.text === 'done').length, 1);
  capture.finish(); assert.equal(f.observe().roots[0].state, 'complete');
  const revision = f.observe().revision, count = f.hints.length;
  f.inspect(target); f.observe(); await delay(150);
  assert.equal(f.observe().revision, revision); assert.equal(f.hints.length, count, 'no read feedback or idle events');
  for (const patch of [{ epoch: 'old' }, { ownerSessionUuid: 'foreign' }, { nodeId: 'same-name' }, { providerId: 'other' }]) assert.throws(() => f.inspect({ ...target, ...patch }), /Foreign|registered/);
  f.monitor.dispose(); assert.equal(f.listeners.size, 0);
});

test('patched source and shipped SDK adapter derive commit IDs from actual SessionManager entry identity', async () => {
  const { SessionManager } = await import('@earendil-works/pi-coding-agent');
  for (const path of ['src/runs/shared/child-session.js', 'bundle/chunk-26C3WLYQ.js']) {
    const source = fs.readFileSync(join(root, path), 'utf8');
    const start = source.indexOf('monitorCommit: (message) => {'), end = source.indexOf('subscribe: (listener)', start);
    const method = new Function('session', `return ({${source.slice(start, end)}}).monitorCommit`);
    const manager = SessionManager.inMemory();
    const message = { role: 'user', content: 'identical text' }, foreign = { ...message };
    const monitorCommit = method({ sessionManager: manager });
    assert.equal(monitorCommit(message), undefined, 'event before commit');
    const id = manager.appendMessage(message);
    assert.deepEqual(monitorCommit(message), { canonicalId: id, committedThrough: id });
    assert.equal(monitorCommit(foreign), undefined, 'same text is not identity');
  }
});

for (const rpcPath of ['src/extension/rpc.js', 'bundle/chunk-V3BIUPLU.js']) {
  test(`actual patched RPC exports streaming capability and read-only query: ${rpcPath}`, async () => {
    // The shipped chunk keeps this function private. Export only that symbol in
    // the controlled copy; execute its unchanged production body and imports.
    if (rpcPath.startsWith('bundle/')) fs.appendFileSync(join(root, rpcPath), '\nexport { registerSubagentRpcBridge };\n');
    const { registerSubagentRpcBridge } = await load(rpcPath);
    const f = fixture();
    const registration = registerSubagentRpcBridge({ ...f.options, execute: () => { throw new Error('must not execute'); } });
    registration.emitReady();
    const query = (method, params) => new Promise(resolve => {
      const requestId = randomUUID(); const off = f.options.events.on(`subagents:rpc:v1:reply:${requestId}`, value => { off(); resolve(value); });
      f.options.events.emit('subagents:rpc:v1:request', { version: 1, requestId, method, params });
    });
    const ping = await query('ping'); assert.equal(ping.data.capabilities.eventMonitoring.stream, 1);
    const child = session(); const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'new', label: 'same', task: 'task' }, child);
    capture.event({ type: 'message_update', message: { role: 'assistant', content: [{ type: 'text', text: 'increment' }] } });
    const snapshot = await query('observe'); assert.equal(snapshot.success, true);
    const target = { ...snapshot.data.roots[0].identity, epoch: snapshot.data.epoch };
    assert.equal((await query('inspect', { target })).data.stream.messages[0].text, 'increment');
    assert.equal((await query('inspect', { target: { ...target, epoch: 'foreign' } })).success, false);
    capture.finish(); registration.dispose(); f.monitor.dispose(); assert.equal(f.listeners.size, 0);
  });
}

for (const path of ['src/runs/foreground/execution.js', 'bundle/chunk-XMFLCKMQ.js']) {
  test(`actual foreground lifecycle captures subscription streaming with scripted factory: ${path}`, async () => {
    if (path.startsWith('bundle/')) fs.appendFileSync(join(root, path), '\nexport { runSync };\n');
    const { runSync } = await load(path), f = fixture(), child = session();
    let release;
    child.prompt = async () => {
      const message = { role: 'assistant', content: [{ type: 'text', text: 'live foreground' }], stopReason: 'stop' };
      child.emit('message_start', message); child.emit('message_update', message);
      await new Promise(resolve => { release = resolve; });
      child.emit('message_end', message);
    };
    let early;
    const result = runSync(temp, [{ name: 'same', description: '', systemPrompt: '', tools: [] }], 'same', 'task', {
      runId: randomUUID(), parentSessionId: f.owner, cwd: temp, context: 'fresh', artifactConfig: { enabled: false }, acceptance: { level: 'none', reason: 'scripted monitoring fixture' },
      childSessionFactory: { create: async () => child },
    });
    void result.then(value => { early = value; });
    await wait(() => release || early);
    assert.ok(release, JSON.stringify(early));
    assert.equal(f.inspect(f.target(f.observe().roots[0])).stream.messages[0].text, 'live foreground');
    release(); const completed = await result;
    assert.equal(completed.exitCode, 0, JSON.stringify(completed));
    assert.equal(f.observe().roots[0].state, 'complete'); assert.equal(child.listener, undefined);
    f.monitor.dispose();
  });
}

test('detached actual runChildSession transports text/tool increments, final flush and closes watchers', async () => {
  const f = fixture(), asyncDir = join(temp, randomUUID()); fs.mkdirSync(asyncDir);
  const descriptor = api.registerDetachedMonitoring({ sessionId: f.owner, id: 'detached', asyncDir }, randomUUID());
  const supportUrl = new URL('../../support/host-pi-sdk.mjs', import.meta.url).href;
  const script = `
    const {registerHostSdk}=await import(${JSON.stringify(supportUrl)});const sdk=registerHostSdk();
    const {runChildSession}=await import(${JSON.stringify(pathToFileURL(join(root, 'src/runs/background/run-child-session.js')).href)});
    const child=(${session.toString()})();
    child.prompt=async()=>{const message={role:'assistant',content:[{type:'text',text:'detached live'}],stopReason:'stop'};
      child.emit('message_start',message);child.emit('message_update',message);
      child.emit('tool_execution_start',undefined,{toolCallId:'call',toolName:'read'});
      child.emit('tool_execution_update',undefined,{toolCallId:'call',toolName:'read',partialResult:{content:[{type:'text',text:'tool live'}]}});
      process.send({phase:'stream'});await new Promise(resolve=>process.once('message',resolve));
      child.emit('tool_execution_end',undefined,{toolCallId:'call',toolName:'read'});child.emit('message_end',message);};
    const result=await runChildSession({factory:{create:async()=>child},launch:{session:{runtime:{},hooks:[]},capture:{toolDiagnostic:()=>undefined}},prompt:'task',childEventContext:{runId:'detached',stepIndex:0,agent:'same'},writeOutputLine:()=>{},appendChildEvent:()=>{}});
    process.send({phase:'done',code:result.exitCode,error:result.error});sdk.deregister();process.disconnect();`;
  // session() uses randomUUID in this isolated child too.
  const proc = spawn(process.execPath, ['--input-type=module', '-e', `import {randomUUID} from 'node:crypto';${script}`], {
    env: { ...process.env, MINIPI_SUBAGENTS_MONITOR: JSON.stringify(descriptor) }, stdio: ['ignore', 'pipe', 'pipe', 'ipc'],
  });
  let stderr = '', phase; proc.stderr.on('data', bytes => { stderr += bytes; }); proc.on('message', value => { phase = value; });
  try {
    await wait(() => phase?.phase === 'stream' || proc.exitCode !== null);
    assert.equal(phase?.phase, 'stream', stderr + JSON.stringify(phase));
    await wait(() => f.observe().roots.length > 0);
    const target = f.target(f.observe().roots[0]);
    assert.equal(f.inspect(target).stream.messages[0].text, 'detached live');
    assert.equal(f.inspect(target).stream.messages[1].text, 'tool live');
    proc.send('finish'); await wait(() => phase?.phase === 'done'); assert.equal(phase.code, 0, stderr);
    await wait(() => f.observe().roots[0].state === 'complete');
    assert.equal(f.inspect(target).stream.messages[0].canonicalId, 'record-0');
    const revision = f.observe().revision; f.monitor.dispose();
    const old = JSON.parse(fs.readFileSync(descriptor.file)); old.sequence++; fs.writeFileSync(descriptor.file, JSON.stringify(old));
    await delay(100); assert.equal(f.observe().revision, revision, 'unsubscribe withdraws native watcher');
  } finally { if (proc.exitCode === null) proc.kill(); f.monitor.dispose(); }
});

test('registered native watcher rejects foreign identity/truncation/symlink and reconciles atomic replacement/gaps/reconnect', async () => {
  const f = fixture(), dir = join(temp, randomUUID()); fs.mkdirSync(dir);
  const descriptor = api.registerDetachedMonitoring({ sessionId: f.owner, id: 'watched', asyncDir: dir }, randomUUID());
  const capture = { attempt: 'child-attempt', nodeId: `${descriptor.attempt}:child-attempt`, sessionId: 'child', sequence: 1,
    label: 'same', task: 'task', state: 'running', startedAt: 1, updatedAt: 1, messages: [] };
  const value = { ...descriptor, sequence: 1, captures: [capture] };
  const write = value => { const file = `${descriptor.file}.replacement`; fs.writeFileSync(file, JSON.stringify(value)); fs.renameSync(file, descriptor.file); };
  write(value); await wait(() => f.observe().roots.length === 1);
  const target = f.target(f.observe().roots[0]);
  write({ ...value, sequence: 20, captures: [{ ...capture, sequence: 20, messages: [{ key: 'm:0', role: 'assistant', kind: 'text', text: 'after gap', phase: 'streaming' }] }] });
  await wait(() => f.inspect(target).stream.sequence === 20); assert.equal(f.inspect(target).stream.messages[0].text, 'after gap');
  write({ ...value, ownerSessionUuid: 'foreign', sequence: 21 }); await wait(() => f.observe().historyError);
  assert.equal(f.observe().roots[0].freshness, 'disconnected'); assert.equal(f.inspect(target).stream.sequence, 20);
  fs.writeFileSync(descriptor.file, '{partial'); await delay(50); assert.ok(f.observe().historyError);
  fs.writeFileSync(descriptor.file, 'x'.repeat(2 * 1024 * 1024 + 1)); await delay(50); assert.ok(f.observe().historyError);
  fs.unlinkSync(descriptor.file); fs.symlinkSync(join(dir, 'not-authorized'), descriptor.file); await delay(50); assert.ok(f.observe().historyError);
  fs.unlinkSync(descriptor.file);
  write({ ...value, sequence: 22, captures: [{ ...capture, sequence: 22, state: 'complete' }] }); await wait(() => !f.observe().historyError);
  assert.equal(f.observe().roots[0].state, 'complete');
  f.monitor.dispose();
  write({ ...value, sequence: 23, captures: [{ ...capture, sequence: 23, state: 'complete' }] });
  const previous = f.observe().revision; f.monitor.attach(); await wait(() => f.observe().revision > previous);
  f.monitor.dispose();
});

test('native directory loss is observable, retains last good capture, and explicit reattach recovers', async () => {
  const f = fixture(), dir = join(temp, randomUUID()); fs.mkdirSync(dir);
  const descriptor = api.registerDetachedMonitoring({ sessionId: f.owner, id: 'directory-loss', asyncDir: dir }, randomUUID());
  const value = { ...descriptor, sequence: 1, captures: [{ attempt: 'child', nodeId: `${descriptor.attempt}:child`, sessionId: 'session', sequence: 1,
    label: 'same', state: 'running', startedAt: 1, updatedAt: 1, messages: [] }] };
  fs.writeFileSync(descriptor.file, JSON.stringify(value)); await wait(() => f.observe().roots.length);
  fs.renameSync(dir, `${dir}.moved`);
  await wait(() => f.observe().historyError);
  assert.equal(f.observe().roots[0].freshness, 'disconnected'); assert.equal(f.observe().roots[0].state, 'running');
  fs.renameSync(`${dir}.moved`, dir); f.monitor.attach(); await wait(() => !f.observe().historyError);
  f.monitor.dispose();
});

test('monitor failures remain observation errors without changing execution or entering retry loops', () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'error', label: 'same', task: 'task' }, child);
  assert.doesNotThrow(() => capture.event({ type: 'message_update', message: { role: 'assistant', content: {} } }));
  assert.match(f.observe().historyError, /monitoring failed/);
  capture.finish(); assert.equal(f.observe().roots[0].state, 'complete');
  f.monitor.dispose();
});

test('exact runner disconnect reconciles last snapshot; foreign attempt cannot disconnect same-name run', async () => {
  const f = fixture(), dir = join(temp, randomUUID()); fs.mkdirSync(dir);
  const descriptor = api.registerDetachedMonitoring({ sessionId: f.owner, id: 'disconnect', asyncDir: dir }, randomUUID());
  fs.writeFileSync(descriptor.file, JSON.stringify({ ...descriptor, sequence: 1, captures: [{ attempt: 'child', nodeId: `${descriptor.attempt}:child`, sessionId: 'session', sequence: 1,
    label: 'same', state: 'running', startedAt: 1, updatedAt: 1, messages: [{ key: 'm', role: 'assistant', kind: 'text', text: 'last live output', phase: 'streaming' }] }] }));
  await wait(() => f.observe().roots.length);
  f.options.events.emit('subagent:process-terminal', { version: 1, runId: 'disconnect', runnerProcessInstanceId: 'foreign', state: 'observed' });
  assert.equal(f.observe().historyError, undefined);
  f.options.events.emit('subagent:process-terminal', { version: 1, runId: 'disconnect', runnerProcessInstanceId: descriptor.attempt, state: 'observed' });
  assert.match(f.observe().historyError, /disconnected/); assert.equal(f.observe().roots[0].state, 'running');
  assert.equal(f.inspect(f.target(f.observe().roots[0])).stream.messages[0].text, 'last live output');
  f.monitor.dispose(); assert.equal(f.listeners.size, 0);
});

test('stream projection backpressure remains bounded; distinct same-name attempts never join', async () => {
  const f = fixture();
  const first = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'a', label: 'same', task: 'task' }, session());
  for (let index = 0; index < 100; index++) first.event({ type: 'message_end', message: { role: 'assistant', content: [{ type: 'text', text: '😀'.repeat(1000) }] } });
  const second = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'b', label: 'same', task: 'task' }, session());
  const roots = f.observe().roots; assert.equal(roots.length, 2); assert.notDeepEqual(roots[0].identity, roots[1].identity);
  for (const root of roots) { const detail = f.inspect(f.target(root)); assert.ok(detail.stream.messages.length <= 32); assert.ok(detail.stream.messages.every(message => Buffer.byteLength(message.text) <= 128 * 1024)); assert.ok(Buffer.byteLength(JSON.stringify(detail)) <= 1000 * 1024); }
  first.finish(); second.finish(); f.monitor.dispose();
});

for (const modulePath of ['src/runs/shared/async-status-projection.js', 'bundle/chunk-NNLASTQE.js']) {
  test(`complete uncaptured/workflow/host/deep inventory survives exact capture overlay: ${modulePath}`, async () => {
    const f = fixture(), child = session();
    const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'captured-run', index: 0, label: 'same' }, child);
    const jobs = Array.from({ length: 60 }, (_, index) => ({ asyncId: `uncaptured-${index}`, sessionId: f.owner, status: 'complete', mode: 'single', agents: ['same'], steps: [{ index: 0, agent: 'same', status: 'complete' }] }));
    let nested = { id: 'deep-12', state: 'running' };
    for (let depth = 11; depth >= 0; depth--) nested = { id: `deep-${depth}`, state: 'running', children: [nested] };
    jobs.push({ asyncId: 'workflow', sessionId: f.owner, status: 'running', mode: 'workflow', agents: ['same'],
      steps: Array.from({ length: 1200 }, (_, index) => ({ workflowKey: `lane-${index}`, index, agent: 'same', status: 'running' })),
      nestedChildren: [nested], hostSteps: [{ version: 1, kind: 'host-step', id: 'host', label: 'host', monitorKind: 'ci', state: 'running', updatedAt: 1 }] });
    jobs.push({ asyncId: 'captured-run', sessionId: f.owner, status: 'running', mode: 'single', agents: ['same'], steps: [{ index: 0, agent: 'same', status: 'running' }, { index: 1, agent: 'same', status: 'complete' }] });
    const { projectAsyncStatusSnapshot: project } = await load(modulePath);
    const { projectAsyncStatusSnapshot: original } = await import(pathToFileURL(join(installed, modulePath)));
    const options = { projection: 'full', generatedAt: 1 }, projected = project(jobs, options), baseline = original(jobs, options);
    const strip = node => { delete node.observationTarget; for (const child of node.children ?? []) strip(child); };
    const stripped = structuredClone(projected); stripped.runs.forEach(strip);
    assert.deepEqual(stripped, baseline, 'overlay must preserve every original inventory fact and identity');
    assert.equal(projected.runs.length, 62); assert.ok(Buffer.byteLength(JSON.stringify(projected)) > 64 * 1024);
    const target = projected.runs.find(node => node.id === 'captured-run').children[0].observationTarget;
    assert.deepEqual(target, f.target(f.observe().roots[0]));
    assert.equal(projected.runs.find(node => node.id === 'captured-run').children[1].observationTarget, undefined, 'same agent is not a target');
    assert.equal(projected.runs.find(node => node.id === 'uncaptured-0').observationTarget, undefined);
    const foreignJobs = jobs.map(job => ({ ...job, sessionId: 'foreign' }));
    assert.equal(project(foreignJobs, options).runs.find(node => node.id === 'captured-run').observationTarget, undefined);
    capture.finish(); f.monitor.dispose();
  });
}

test('optional target metadata yields byte budget to complete inventory without deleting inventory facts', () => {
  const inventory = { runs: [{ id: 'run', label: 'same', observationTarget: { ...targetForTest() }, children: [{ id: 'host', kind: 'host-step', label: 'host' }] }] };
  const baseline = structuredClone(inventory); delete baseline.runs[0].observationTarget;
  api.fitInventoryLinks(inventory, Buffer.byteLength(JSON.stringify(baseline)));
  assert.deepEqual(inventory, baseline);
  function targetForTest() { return { ownerSessionUuid: 'owner', providerId: 'pi-subagents', runId: 'run', nodeId: 'capture', epoch: 'epoch' }; }
});

for (const rpcPath of ['src/extension/rpc.js', 'bundle/chunk-V3BIUPLU.js']) {
  test(`actual status RPC companion preserves uncaptured inventory and structural invalidation without idle queries: ${rpcPath}`, async () => {
    const f = fixture();
    f.options.state = { currentSessionId: f.owner, statusProjectionSessionId: f.owner, foregroundControls: new Map(), asyncJobs: new Map(), fleetJobs: new Map() };
    const { registerSubagentRpcBridge } = await load(rpcPath);
    const registration = registerSubagentRpcBridge({ ...f.options, execute: () => { throw new Error('must use read-only full inventory'); } }); registration.emitReady();
    let queries = 0;
    const query = () => new Promise(resolve => { queries++; const requestId = randomUUID(); const off = f.options.events.on(`subagents:rpc:v1:reply:${requestId}`, value => { off(); resolve(value); }); f.options.events.emit('subagents:rpc:v1:request', { version: 1, requestId, method: 'status', params: { projection: 'full' } }); });
    const before = f.hints.length;
    f.options.state.asyncJobs.set('uncaptured', { asyncId: 'uncaptured', sessionId: f.owner, mode: 'workflow', status: 'running', steps: [{ workflowKey: 'exact-lane', agent: 'same', status: 'running' }] });
    assert.ok(f.hints.length > before);
    const reply = await query(); assert.equal(reply.success, true);
    assert.equal(reply.data.asyncSnapshot.runs[0].id, 'uncaptured');
    assert.equal(reply.data.asyncSnapshot.observationCompanion.ownerSessionUuid, f.owner);
    const hints = f.hints.length;
    await delay(150); assert.equal(f.hints.length, hints); assert.equal(queries, 1);
    registration.dispose(); f.monitor.dispose(); assert.equal(f.listeners.size, 0);
    assert.equal(Object.hasOwn(f.options.state.asyncJobs, 'set'), false);
  });
}

for (const path of ['src/runs/background/async-job-tracker.js', 'bundle/chunk-V3BIUPLU.js']) {
  test(`native registered status update invalidates uncaptured inventory after adoption: ${path}`, async () => {
    if (path.startsWith('bundle/')) fs.appendFileSync(join(root, path), '\nexport { createAsyncJobTracker };\n');
    // A separate URL is needed after test-only export instrumentation of a cached chunk.
    const { createAsyncJobTracker } = await import(`${pathToFileURL(join(root, path))}${path.startsWith('bundle/') ? '?native-inventory' : ''}`);
    const f = fixture(), directory = join(temp, randomUUID()); fs.mkdirSync(directory);
    const runDir = join(directory, 'uncaptured'); fs.mkdirSync(runDir);
    fs.writeFileSync(join(runDir, 'events.jsonl'), '');
    const status = { runId: 'uncaptured', sessionId: f.owner, mode: 'single', state: 'complete', startedAt: 1, lastUpdate: 1, steps: [{ agent: 'first', status: 'complete' }] };
    fs.writeFileSync(join(runDir, 'status.json'), JSON.stringify(status));
    const state = { currentSessionId: f.owner, asyncJobs: new Map(), fleetJobs: new Map(), cleanupTimers: new Map(), foregroundControls: new Map(), liveAsyncSessionRoots: new Map(), widgetsSuspended: true };
    const tracker = createAsyncJobTracker({ events: f.options.events }, state, directory, { pollIntervalMs: 60000, completionRetentionMs: 60000, resultsDir: join(directory, 'results'), kill: () => true });
    try {
      tracker.handleStarted({ id: 'uncaptured', sessionId: f.owner, asyncDir: runDir, mode: 'single', agents: ['first'] });
      await wait(() => state.asyncJobs.get('uncaptured')?.steps?.[0]?.agent === 'first');
      const before = f.hints.length;
      const replacement = join(runDir, 'replacement'); fs.writeFileSync(replacement, JSON.stringify({ ...status, lastUpdate: 2, steps: [{ agent: 'second', status: 'complete' }] })); fs.renameSync(replacement, join(runDir, 'status.json'));
      await wait(() => state.asyncJobs.get('uncaptured')?.steps?.[0]?.agent === 'second');
      assert.ok(f.hints.length > before, 'native callback must publish after adopting uncaptured status');
      await delay(120); // Native atomic replace may produce a second bounded callback batch.
      const settled = f.hints.length; await delay(150); assert.equal(f.hints.length, settled);
    } finally { tracker.dispose(); for (const timer of state.cleanupTimers.values()) clearTimeout(timer); f.monitor.dispose(); }
  });
}
