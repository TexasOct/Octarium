// Installed by the exact-version monitoring patch. No dependency on diagnostic logs.
import * as fs from 'node:fs';
import { dirname, join, isAbsolute, resolve, relative, sep } from 'node:path';
import { randomUUID, createHash } from 'node:crypto';

const hubs = new Map();
// Pi-subagents uses the parent file path as execution ownership in some modes;
// MiniPi targets use the UUID. Only the live SessionManager may establish this join.
const owners = new Map(), ownerContexts = new Set();
function registerOwner(ctx) {
  const owner = ctx?.sessionManager.getSessionId();
  if (!token(owner)) throw new Error('Monitoring session identity is unavailable');
  const file = ctx.sessionManager.getSessionFile?.();
  if (file && owners.has(file) && owners.get(file) !== owner) throw new Error('Monitoring owner path was rebound');
  owners.set(owner, owner);
  if (file) owners.set(file, owner);
  return owner;
}
const canonicalOwner = value => {
  if (owners.has(value)) return owners.get(value);
  // File-backed sessions can acquire their path after session_start, on their
  // first prompt. Refresh only from currently attached SessionManagers.
  if (isAbsolute(String(value ?? ''))) {
    for (const getContext of ownerContexts) { const ctx=getContext(); if(ctx)registerOwner(ctx); }
    if (owners.has(value)) return owners.get(value);
  }
  if (isAbsolute(String(value ?? ''))) throw new Error('Monitoring owner path is not registered');
  return value;
};
const MAX_RUNS = 50, MAX_CHILDREN = 128, MAX_MESSAGES = 32;
// Inventory remains small; only the exact selected child's detail gets this budget.
const MAX_CONTENT = 128 * 1024, MAX_DETAIL = 1000 * 1024, MAX_FILE = 2 * 1024 * 1024;
const text = (value, max = 1000) => {
  const bytes = Buffer.from(String(value ?? '').replace(/[\u2028\u2029]/g, '\n'));
  return bytes.subarray(0, max).toString('utf8').replace(/\ufffd$/u, '');
};
const token = value => typeof value === 'string' && value.length > 0 && value.length <= 256 && !/[\u0000-\u001f]/u.test(value);
const count = value => Number.isSafeInteger(value) && value >= 0;
const identityFields = ['ownerSessionUuid', 'epoch', 'runId', 'attempt', 'capability'];
const active = capture => capture.state === 'running';
const messageBytes = capture => Buffer.byteLength(JSON.stringify(capture.messages));
function retainBudget(captures, max) {
  let bytes = captures.reduce((sum, capture) => sum + (capture.bytes ??= messageBytes(capture)), 0);
  for (const capture of [...captures].sort((a, b) => a.updatedAt - b.updatedAt)) {
    while (bytes > max && capture.messages.length) {
      const before = capture.bytes;
      capture.messages.shift(); capture.omitted++;
      capture.bytes = messageBytes(capture); bytes -= before - capture.bytes;
    }
  }
}
const hubFor = owner => {
  owner = canonicalOwner(owner);
  if (!token(owner)) throw new Error('Monitoring requires an exact owner');
  let hub = hubs.get(owner);
  if (!hub) {
    // A host may switch sessions. Retain only bounded dormant observation state.
    if (hubs.size >= 8) {
      const key = [...hubs.keys()].find(key => !hubs.get(key).listeners.size);
      if (!key) throw new Error('Monitoring owner capacity reached');
      for (const run of hubs.get(key).runs.values()) run.close?.();
      hubs.delete(key);
      for (const [alias, owner] of owners) if (owner === key) owners.delete(alias);
    }
    hub = { owner, epoch: randomUUID(), revision: 0, runs: new Map(), listeners: new Set() };
    hubs.set(owner, hub);
  }
  return hub;
};
function changed(hub) {
  retainBudget([...hub.runs.values()].flatMap(run => [...run.captures.values()]), 8 * 1024 * 1024);
  hub.revision++;
  for (const listener of hub.listeners) listener({ version: 1, ownerSessionUuid: hub.owner, epoch: hub.epoch, sequence: hub.revision });
}
function addRun(hub, run) {
  const previous = hub.runs.get(run.runId);
  previous?.close?.();
  if (!previous && hub.runs.size >= MAX_RUNS) {
    const key = [...hub.runs.keys()].find(key => ![...hub.runs.get(key).captures.values()].some(active));
    if (key === undefined) { hub.error = 'Monitoring run capacity reached; explicit refresh cannot recover omitted streams'; changed(hub); return false; }
    hub.runs.get(key).close?.(); hub.runs.delete(key);
  }
  hub.runs.set(run.runId, run);
  changed(hub);
  return true;
}
const captureIdentity = (hub, run, capture) => ({ ownerSessionUuid: hub.owner, providerId: 'pi-subagents', runId: run.runId, nodeId: capture.nodeId });
// Called at projection sites with execution-owned run/step facts, never public
// labels or parsed widget IDs. The latest registered attempt owns the link.
export function linkInventoryNode(node, job, index = 0) {
  let owner;
  try { owner=canonicalOwner(job?.sessionId); } catch { return node; }
  const hub = hubs.get(owner), run = hub?.runs.get(job?.asyncId);
  const capture = run && [...run.captures.values()].reverse().find(capture => capture.index === index);
  if (capture) node.observationTarget = { ...captureIdentity(hub, run, capture), epoch: hub.epoch };
  return node;
}
export function inventoryChanged(state) {
  try { if (token(canonicalOwner(state?.currentSessionId))) changed(hubFor(state.currentSessionId)); }
  catch { /* Foreign/unregistered inventory never gains observation identity. */ }
}
export function withInventoryCompanion(snapshot, owner) {
  let hub;
  try { hub=hubFor(owner); } catch { return snapshot; }
  const limit = hub.inventory === 'native-tree' ? snapshot.caps?.maxSerializedBytes ?? 32 * 1024 : 4 * 1024 * 1024;
  const result = { ...snapshot, observationCompanion: { version: 1, ownerSessionUuid: hub.owner, epoch: hub.epoch } };
  fitInventoryLinks(result, limit);
  // Optional metadata must never crowd out inventory at the original byte cap.
  // The small observation feed also advertises inventoryMode for this edge case.
  return Buffer.byteLength(JSON.stringify(result)) <= limit ? result : snapshot;
}
export function fitInventoryLinks(snapshot, limit) {
  if (Buffer.byteLength(JSON.stringify(snapshot)) <= limit) return;
  const nodes = [...snapshot.runs];
  while (nodes.length) { const node = nodes.pop(); delete node.observationTarget; nodes.push(...node.children ?? []); }
}
export function inventoryMonitoringError(state) {
  let hub;
  try { if (!token(canonicalOwner(state?.currentSessionId))) return; hub=hubFor(state.currentSessionId); } catch { return; }
  const error = 'Native inventory monitoring unavailable; retained inventory needs manual Refresh';
  if (hub.inventoryError !== error) { hub.inventoryError = error; changed(hub); }
}
function inspectTarget(hub, target) {
  if (!target || target.ownerSessionUuid !== hub.owner || target.epoch !== hub.epoch || target.providerId !== 'pi-subagents') throw new Error('Foreign monitoring target');
  const run = hub.runs.get(target.runId);
  const capture = run && [...run.captures.values()].find(capture => capture.nodeId === target.nodeId);
  if (!capture) throw new Error('Monitoring attempt is no longer registered');
  return { run, capture };
}
function snapshot(hub) {
  const roots = [];
  let executions = 0;
  for (const run of hub.runs.values()) {
    for (const capture of run.captures.values()) {
      if (active(capture)) executions++;
      roots.push({ identity: captureIdentity(hub, run, capture), kind: 'agent', label: capture.label,
        state: capture.state, execution: run.detached ? 'async' : 'foreground', detached: !!run.detached,
        freshness: run.error || hub.error ? 'disconnected' : 'live', startedAt: capture.startedAt, updatedAt: capture.updatedAt,
        activity: { state: `monitor:${capture.sequence}`, ...(capture.currentTool ? { currentTool: capture.currentTool } : {}) }, children: [] });
    }
  }
  const omitted = Math.max(0, roots.length - 50);
  // Retain the most recently updated nodes in the bounded public projection.
  roots.sort((a, b) => b.updatedAt - a.updatedAt);
  const result = { version: 1, ownerSessionUuid: hub.owner, epoch: hub.epoch, revision: hub.revision, inventoryMode: hub.inventory === 'native-tree' ? 'native-tree-companion' : 'full-tree-companion',
    coverage: { complete: false, modes: ['foreground', 'async'], limitations: ['Only executions registered by this patched runtime; 50 roots, 50 runs, 128 children/run, 32 live message projections/child. Existing full-tree status remains a separate protocol.'] },
    roots: roots.slice(0, 50), activeExecutions: executions, omitted: { roots: omitted, nodes: omitted, history: 0 } };
  const errors = [hub.error, hub.inventoryError, ...[...hub.runs.values()].map(run => run.error)].filter(Boolean);
  if (errors.length) result.historyError = text(errors.join('; '), 1900);
  return result;
}

export function monitoringCapabilities(ctx, inventory = 'full-tree') {
  if (!ctx) return {};
  const owner = registerOwner(ctx);
  const hub = hubFor(owner);
  hub.inventory = inventory;
  return { runObservation: { version: 1 }, eventMonitoring: { version: 1, stream: 1, toolIdentity: 1, contentBytes: MAX_CONTENT, detailBytes: 1024 * 1024, inventory, transport: 'registered-atomic-snapshot', epoch: hub.epoch } };
}
export function attachMonitoring(options) {
  let attached, offTerminal, offJobs;
  const restorers = [];
  const notify = hint => options.events.emit('subagents:observer:v1:changed', hint);
  const attach = () => {
    const ctx = options.getContext();
    if (!ctx) return;
    const owner = registerOwner(ctx);
    ownerContexts.add(options.getContext);
    const hub = hubFor(owner);
    if (!restorers.length) for (const map of [options.state?.asyncJobs, options.state?.fleetJobs]) {
      if (!(map instanceof Map)) continue;
      for (const method of ['set', 'delete', 'clear']) {
        const original = map[method], own = Object.getOwnPropertyDescriptor(map, method);
        const wrapped = function(...args) {
          const before = this.size, previous = this.get(args[0]);
          const result = original.apply(this, args);
          if (before !== this.size || (method === 'set' && previous !== args[1])) inventoryChanged(options.state);
          return result;
        };
        map[method] = wrapped;
        restorers.push(() => { if (map[method] === wrapped) { if (own) Object.defineProperty(map, method, own); else delete map[method]; } });
      }
    }
    if (!offJobs) offJobs = options.events.on('subagent:jobs-changed', () => inventoryChanged(options.state));
    if (!offTerminal) offTerminal = options.events.on('subagent:process-terminal', proof => {
      const run = attached?.runs.get(proof?.runId);
      if (proof?.version === 1 && run?.descriptor?.attempt === proof.runnerProcessInstanceId && ['observed', 'unknown', 'not-started'].includes(proof.state)) run.terminal?.(proof);
    });
    if (attached !== hub) {
      attached?.listeners.delete(notify);
      if (attached && !attached.listeners.size) for (const run of attached.runs.values()) run.close?.();
      attached = hub; hub.listeners.add(notify);
    }
    for (const run of hub.runs.values()) if (run.rearm && !run.watcher && !run.transportClosed) run.rearm();
    return hub;
  };
  return { attach, dispose() {
    ownerContexts.delete(options.getContext);
    for (const restore of restorers.splice(0)) restore();
    offTerminal?.(); offTerminal = undefined;
    offJobs?.(); offJobs = undefined;
    attached?.listeners.delete(notify);
    if (attached && !attached.listeners.size) for (const run of attached.runs.values()) run.close?.();
    attached = undefined;
  } };
}
// On-demand compatibility bridge for existing executions. It publishes only an
// execution-owned exact path plus the header identity; Backend owns full replay.
export function readMonitoringHistoryReference(file, roots, trustedRoot, fresh = false) {
  let fd;
  try {
    if (!isAbsolute(file) || file.length > 16384) return undefined;
    const path = resolve(file), within = (root, path) => { const r = relative(root, path); return r === '' || (!isAbsolute(r) && r !== '..' && !r.startsWith(`..${sep}`)); };
    const allowed = [...roots, ...(trustedRoot ? [trustedRoot] : [])].filter(root => isAbsolute(root)).flatMap(root => { try { return [fs.realpathSync(root)]; } catch { return []; } });
    const canonical = fs.realpathSync(path);
    if (fs.lstatSync(path).isSymbolicLink() || !allowed.some(root => within(root, canonical))) return undefined;
    fd = fs.openSync(path, fs.constants.O_RDONLY | fs.constants.O_NOFOLLOW | fs.constants.O_NONBLOCK);
    const stat = fs.fstatSync(fd);
    if (!stat.isFile()) return undefined;
    const actual = fs.statSync(canonical);
    if (fs.realpathSync(path) !== canonical || actual.dev !== stat.dev || actual.ino !== stat.ino) return undefined;
    const bytes = Buffer.alloc(64 * 1024), length = fs.readSync(fd, bytes, 0, bytes.length, 0);
    const source = bytes.subarray(0,length).toString('utf8'), end = source.indexOf('\n');
    if (end < 0) return undefined;
    const header = JSON.parse(source.slice(0,end));
    if (header.type !== 'session' || !token(header.id) || header.version < 3 || typeof header.cwd !== 'string') return undefined;
    // The file may still be empty apart from its header. A delegated task is
    // attributed only in an explicitly fresh child, never inferred from a fork.
    let taskEntryId;
    if (fresh) for (const line of source.slice(end+1).split('\n').slice(0,-1)) {
      const entry = JSON.parse(line);
      if (entry.type === 'message' && entry.message?.role === 'user' && token(entry.id)) { taskEntryId=entry.id; break; }
    }
    return { version:1, sessionId:header.id, sessionFile:canonical, ...(taskEntryId ? {taskEntryId}:{}), entries:[],
      truncated:{earlier:true,oversizedRecords:0,malformedRecords:0,partialRecords:0} };
  } catch { return undefined; }
  finally { if(fd !== undefined)fs.closeSync(fd); }
}
export function monitoringQuery(request, options, readHistory) {
  const hub = hubFor(registerOwner(options.getContext()));
  if (request.method === 'observe') return snapshot(hub);
  const { run, capture } = inspectTarget(hub, request.params?.target);
  if (run.rearm && !run.watcher && !run.transportClosed) run.rearm();
  else run.refresh?.();
  const limit = request.params?.limit ?? 100;
  if (!Number.isInteger(limit) || limit < 1 || limit > 200) throw new Error('Invalid monitoring limit');
  // Only paths published by an actual child capture are registered. The file reader
  // performs its own no-follow/header validation; this hint confers no native lease.
  let history;
  if (capture.sessionFile) history = readHistory ? readHistory(capture.sessionFile, limit, [dirname(capture.sessionFile)], [capture.sessionFile]) : {
    version: 1, sessionId: capture.sessionId, sessionFile: capture.sessionFile, leafId: null,
    entries: [], truncated: { earlier: true, oversizedRecords: 0, malformedRecords: 0, partialRecords: 0 },
  };
  if (history && history.sessionId !== capture.sessionId) history = undefined;
  if (capture.sessionFile && capture.executionLeafId) {
    history ??= { version: 1, sessionId: capture.sessionId, sessionFile: capture.sessionFile,
      leafId: null, entries: [], truncated: { earlier: true, oversizedRecords: 0, malformedRecords: 0, partialRecords: 0 } };
    history.executionLeafId = capture.executionLeafId;
  }
  const messages = capture.messages.slice(-MAX_MESSAGES).map(({ key: _key, canonicalId: _canonicalId, blockOffset: _blockOffset, messageKey: _messageKey, ...message }) => message);
  const reply = { version: 1, requestId: request.requestId, target: request.params.target, revision: hub.revision,
    kind: 'agent', label: capture.label, status: capture.state, ...(history ? { history } : {}),
    ...(capture.executionError ? { executionError: capture.executionError } : {}),
    ...(capture.task ? { task: capture.task } : {}), messages,
    stream: { attempt: capture.attempt, sequence: capture.sequence, sessionId: capture.sessionId,
      ...(capture.committedThrough ? { committedThrough: capture.committedThrough } : {}),
      ...(capture.taskEntryId ? { taskEntryId: capture.taskEntryId } : {}),
      ...(capture.taskMessageKey ? { taskMessageKey: capture.taskMessageKey } : {}),
      ...(capture.metadata ? { metadata: capture.metadata } : {}),
      ...(capture.contentLoss ? { contentLoss: capture.contentLoss } : {}), messages: capture.messages.slice() },
    fields: { task: capture.task ? 'available' : 'absent', transcript: 'available', output: 'absent' },
    truncated: { task: false, messages: capture.omitted ?? 0, finalOutput: false, transcript: !!capture.omitted },
    ...(run.error || hub.error || (capture.contentTruncated && !capture.contentLoss) ? { fieldErrors: { transcript: text(run.error ?? hub.error ?? "Live content exceeded its 128-KiB projection bound; only bounded evidence is available until canonical history commits.", 1900) } } : {}) };
  const oversized = () => Buffer.byteLength(JSON.stringify(reply)) > MAX_DETAIL;
  // The compatibility list duplicates stream content. Drop it first, not the
  // current live message; canonical history still hydrates from its exact file.
  if (oversized()) reply.messages = [];
  while (oversized() && reply.history?.entries?.length) {
    reply.history.entries.shift(); reply.history.truncated.earlier = true;
  }
  while (oversized() && reply.stream.messages.length) {
    reply.stream.messages.shift(); reply.truncated.messages++; reply.truncated.transcript = true;
  }
  if (oversized()) throw new Error('Monitoring inspection exceeds the transport bound');
  return reply;
}

function validateRemote(value, descriptor, run) {
  if (!value || value.version !== 1 || !identityFields.every(key => value[key] === descriptor[key]) || !count(value.sequence)
      || !Array.isArray(value.captures) || value.captures.length > MAX_CHILDREN) throw new Error('Foreign or invalid monitoring snapshot');
  if (value.error) throw new Error(text(value.error, 1000));
  const captures = new Map();
  for (const capture of value.captures) {
    if (!token(capture.attempt) || capture.nodeId !== `${descriptor.attempt}:${capture.attempt}` || !token(capture.sessionId) || !count(capture.index ?? 0)
        || !count(capture.sequence) || !count(capture.omitted ?? 0) || !['running', 'complete', 'failed', 'stopped'].includes(capture.state)
        || !Number.isSafeInteger(capture.updatedAt) || !Number.isSafeInteger(capture.startedAt)
        || typeof capture.label !== 'string' || capture.label.length > 160 || (capture.task && Buffer.byteLength(capture.task) > 2000)
        || (capture.sessionFile && (!isAbsolute(capture.sessionFile) || capture.sessionFile.length > 4096))
        || !Array.isArray(capture.messages) || capture.messages.length > MAX_MESSAGES) throw new Error('Invalid monitoring capture');
    if (captures.has(capture.nodeId)) throw new Error('Duplicate monitoring capture');
    if (capture.committedThrough !== undefined && !token(capture.committedThrough)) throw new Error('Invalid commit watermark');
    if (capture.currentTool !== undefined && (typeof capture.currentTool !== 'string' || capture.currentTool.length > 96)) throw new Error('Invalid current tool');
    if (capture.contentTruncated !== undefined && typeof capture.contentTruncated !== 'boolean') throw new Error('Invalid content truncation');
    if (capture.executionLeafId !== undefined && !token(capture.executionLeafId)) throw new Error('Invalid execution history boundary');
    if (capture.executionError !== undefined && (typeof capture.executionError !== 'string' || Buffer.byteLength(capture.executionError) > 1900)) throw new Error('Invalid execution error');
    if (capture.contentLoss !== undefined && (!Array.isArray(capture.contentLoss.canonicalIds) || capture.contentLoss.canonicalIds.length > 200
        || capture.contentLoss.canonicalIds.some(id => !token(id)) || new Set(capture.contentLoss.canonicalIds).size !== capture.contentLoss.canonicalIds.length
        || typeof capture.contentLoss.unidentified !== 'boolean')) throw new Error('Invalid content loss evidence');
    if (capture.taskEntryId !== undefined && !token(capture.taskEntryId)) throw new Error('Invalid task entry identity');
    if (capture.taskMessageKey !== undefined && !token(capture.taskMessageKey)) throw new Error('Invalid task message identity');
    if (capture.metadata !== undefined) {
      if (!capture.metadata || typeof capture.metadata !== 'object' || Array.isArray(capture.metadata)
          || ['model','provider','thinking'].some(key => capture.metadata[key] !== undefined && !token(capture.metadata[key]))
          || ['contextTokens','contextWindow'].some(key => capture.metadata[key] !== undefined && !count(capture.metadata[key]))) throw new Error('Invalid child runtime metadata');
    }
    const keys = new Set(), slots = new Set();
    for (const message of capture.messages) {
      if (!token(message.key) || !['streaming', 'complete'].includes(message.phase) || !['text', 'toolCall', 'toolResult'].includes(message.kind)
          || typeof message.role !== 'string' || message.role.length > 32 || typeof message.text !== 'string' || Buffer.byteLength(message.text) > MAX_CONTENT
          || (message.name !== undefined && (typeof message.name !== 'string' || message.name.length > 96))
          || (message.isError !== undefined && typeof message.isError !== 'boolean')
          || (message.toolCallId !== undefined && !token(message.toolCallId))
          || (message.content !== undefined && (!Array.isArray(message.content) || Buffer.byteLength(JSON.stringify(message.content)) > MAX_CONTENT))
          || (message.rawMessage !== undefined && (!message.rawMessage || typeof message.rawMessage !== 'object' || Array.isArray(message.rawMessage) || Buffer.byteLength(JSON.stringify(message.rawMessage)) > MAX_CONTENT || message.rawMessage.role !== message.role || (message.role === 'toolResult' && message.rawMessage.toolCallId !== message.toolCallId)))
          || (message.rawMessage !== undefined && message.toolEvent !== undefined)
          || (message.toolEvent !== undefined && (!message.toolEvent || message.role !== 'toolResult' || message.kind !== 'toolResult' || !['tool_execution_update','tool_execution_end'].includes(message.toolEvent.type) || message.toolEvent.toolCallId !== message.toolCallId || message.phase !== (message.toolEvent.type === 'tool_execution_update' ? 'streaming' : 'complete') || Buffer.byteLength(JSON.stringify(message.toolEvent)) > MAX_CONTENT))
          || (message.messageKey !== undefined && (!token(message.messageKey) || !count(message.blockOffset)))
          || (message.blockOffset !== undefined && (!count(message.blockOffset) || message.blockOffset > 1_000_000))
          || (message.canonicalId !== undefined && (!token(message.canonicalId) || message.phase !== 'complete'))) throw new Error('Invalid monitoring message');
      const originalContent = message.rawMessage?.content ?? message.toolEvent?.partialResult?.content ?? message.toolEvent?.result?.content;
      const originalTool = message.toolEvent ?? (message.role === 'toolResult' ? message.rawMessage : undefined);
      const normalizedContent = typeof originalContent === 'string' ? [{ type: 'text', text: originalContent }] : originalContent;
      if ((normalizedContent !== undefined && message.content !== undefined && JSON.stringify(normalizedContent) !== JSON.stringify(message.content))
          || (originalTool?.isError !== undefined && message.isError !== undefined && originalTool.isError !== message.isError)
          || (originalTool?.toolName !== undefined && message.name !== undefined && originalTool.toolName !== message.name)) throw new Error('Contradictory monitoring evidence');
      const slot = message.messageKey === undefined ? undefined : JSON.stringify([message.messageKey, message.blockOffset]);
      if (keys.has(message.key) || (slot !== undefined && slots.has(slot))) throw new Error('Duplicate monitoring message identity');
      keys.add(message.key); if (slot !== undefined) slots.add(slot);
    }
    const prior = run.captures.get(capture.nodeId);
    if (prior && capture.sequence < prior.sequence) throw new Error('Monitoring capture sequence regressed');
    capture.omitted ??= 0;
    capture.bytes = messageBytes(capture);
    captures.set(capture.nodeId, capture);
  }
  return captures;
}
function readRegistered(run) {
  if (fs.realpathSync(dirname(run.descriptor.file)) !== dirname(run.descriptor.file)) throw new Error('Monitoring directory was replaced by a foreign route');
  const fd = fs.openSync(run.descriptor.file, fs.constants.O_RDONLY | fs.constants.O_NOFOLLOW);
  try {
    const stat = fs.fstatSync(fd);
    if (!stat.isFile() || stat.size > MAX_FILE) throw new Error('Monitoring file exceeds bounds or is not regular');
    const buffer = Buffer.alloc(MAX_FILE + 1);
    const length = fs.readSync(fd, buffer, 0, buffer.length, 0);
    if (length > MAX_FILE) throw new Error('Monitoring file raced its bound');
    const data = buffer.subarray(0, length).toString('utf8');
    return JSON.parse(data);
  } finally { fs.closeSync(fd); }
}
function registerDetachedMonitoringImpl(cfg, runnerAttempt) {
  if (!token(canonicalOwner(cfg.sessionId)) || !token(cfg.id) || !cfg.asyncDir || !isAbsolute(cfg.asyncDir)) return undefined;
  const hub = hubFor(cfg.sessionId), capability = randomUUID();
  const descriptor = { version: 1, ownerSessionUuid: hub.owner, epoch: hub.epoch, runId: cfg.id,
    attempt: runnerAttempt, capability, file: join(fs.realpathSync(cfg.asyncDir), `.minipi-monitor-${capability}.json`) };
  const run = { runId: cfg.id, descriptor, detached: true, captures: new Map(), sequence: -1 };
  let dirty = false, reading = false, closed = false;
  const updateError = () => {
    const error = [run.watchError, run.readError, run.lifecycleError].filter(Boolean).join('; ') || undefined;
    if (run.error !== error) { run.error = error; changed(hub); }
  };
  const fail = (error, watch = false) => {
    run[watch ? 'watchError' : 'readError'] = `Native subagent monitoring: ${text(error.message, 1000)}`;
    updateError();
  };
  const drain = () => {
    if (closed || !dirty || reading) return;
    dirty = false; reading = true;
    try {
      const value = readRegistered(run);
      const captures = validateRemote(value, descriptor, run);
      if (value.sequence < run.sequence) throw new Error('Monitoring file sequence regressed');
      const source = createHash('sha256').update(JSON.stringify(value)).digest('hex');
      if (value.sequence === run.sequence && run.source !== source) throw new Error('Monitoring sequence was reused with changed data');
      if (value.sequence !== run.sequence || run.readError) {
        run.captures = captures; run.sequence = value.sequence; run.source = source; run.readError = undefined; updateError(); changed(hub);
      }
    } catch (error) {
      if (!(error.code === 'ENOENT' && run.sequence === -1)) fail(error);
    } finally { reading = false; if (dirty) queueMicrotask(drain); }
  };
  const invalidate = () => { if (!closed) { dirty = true; queueMicrotask(drain); } };
  run.refresh = invalidate;
  run.terminal = proof => {
    if (closed) return;
    // The existing execution-owned receipt only triggers final reconciliation;
    // it never changes a capture's execution state or grants read paths.
    dirty = true; drain();
    if (proof.state === 'unknown' || !run.captures.size || [...run.captures.values()].some(active)) {
      run.lifecycleError = 'Runner monitoring disconnected without a complete final capture; retained execution state is unchanged';
      updateError();
    }
    if (proof.state !== 'unknown') { run.transportClosed = true; run.close(); }
  };
  run.close = () => { closed = true; dirty = false; run.watcher?.close(); run.watcher = undefined; };
  run.rearm = () => {
    run.close(); closed = false;
    try {
      // Register before the initial read; watch the directory to survive atomic replace.
      const directory = dirname(descriptor.file), stamp = fs.statSync(directory);
      run.watcher = fs.watch(dirname(descriptor.file), { persistent: false }, (_event, filename) => {
        try {
          const current = fs.statSync(directory);
          if (current.ino !== stamp.ino || current.dev !== stamp.dev || fs.realpathSync(directory) !== directory) throw new Error('Registered monitoring directory was replaced');
        } catch (error) { run.close(); fail(error, true); return; }
        if (filename == null || String(filename) === descriptor.file.slice(dirname(descriptor.file).length + 1)) invalidate();
      });
      run.watcher.on('error', error => { run.close(); fail(error, true); });
      run.watchError = undefined; updateError();
    } catch (error) { fail(error, true); }
    invalidate();
  };
  if (!addRun(hub, run)) return undefined;
  run.rearm();
  return descriptor;
}

let remote;
function remoteTransport() {
  if (remote) return remote;
  const raw = process.env.MINIPI_SUBAGENTS_MONITOR;
  if (!raw) return undefined;
  let descriptor;
  try { descriptor = JSON.parse(raw); }
  catch { throw new Error('Invalid monitoring launch grant JSON'); }
  if (descriptor.version !== 1 || !identityFields.every(key => token(descriptor[key])) || !isAbsolute(descriptor.file)) throw new Error('Invalid monitoring launch grant');
  const captures = new Map(); let timer, sequence = 0, failure, problem;
  const flush = () => {
    clearTimeout(timer); timer = undefined;
    const value = { ...descriptor, sequence: ++sequence, captures: [...captures.values()].map(capture => ({ ...capture, messages: capture.messages.slice() })), ...(problem ? { error: problem } : {}) };
    // Strict absolute snapshot bound. Trim oldest projected messages, never raw deltas.
    while (Buffer.byteLength(JSON.stringify(value)) > MAX_FILE) {
      const capture = value.captures.find(capture => capture.messages.length);
      if (!capture) { value.captures = []; value.error = 'Monitoring snapshot capacity exceeded'; break; }
      capture.messages.shift(); capture.omitted++;
    }
    const temporary = `${descriptor.file}.tmp`;
    try {
      const fd = fs.openSync(temporary, fs.constants.O_WRONLY | fs.constants.O_CREAT | fs.constants.O_TRUNC | fs.constants.O_NOFOLLOW, 0o600);
      try { fs.writeFileSync(fd, JSON.stringify(value)); } finally { fs.closeSync(fd); }
      fs.renameSync(temporary, descriptor.file); failure = undefined;
    } catch (error) {
      if (!failure) console.error(`MiniPi monitoring write failed: ${text(error.message, 1000)}`);
      failure = error;
    }
  };
  remote = { descriptor, captures, flush, changed(terminal = false) {
    if (terminal) flush();
    else if (!timer) { timer = setTimeout(flush, 40); timer.unref?.(); }
  }, fail(error) { problem = text(error.message, 1000); flush(); }, error: () => failure };
  return remote;
}

/** Capture the actual child subscription, including message_update and tool progress.
 *  Commit IDs are queried by object identity after Pi has persisted message_end. */
function createMonitoringCaptureImpl(meta, session) {
  let transport, hub, run;
  if (meta.detached) {
    transport = remoteTransport();
    if (!transport || transport.descriptor.runId !== meta.runId) return { event() {}, finish() {} };
    run = transport;
  } else {
    hub = hubFor(meta.ownerSessionUuid);
    run = hub.runs.get(meta.runId);
    if (!run || run.detached) {
      run = { runId: meta.runId, captures: new Map() };
      if (!addRun(hub, run)) return { event() {}, finish() {} };
    }
  }
  if (run.captures.size >= MAX_CHILDREN) {
    if (hub) { hub.error = 'Monitoring child capacity exceeded'; changed(hub); }
    else transport.fail(new Error('Monitoring child capacity exceeded'));
    return { event() {}, finish() {} };
  }
  const attempt = randomUUID(), startedAt = Date.now();
  const capture = { attempt, nodeId: `${transport?.descriptor.attempt ?? hub.epoch}:${attempt}`,
    index: meta.index ?? 0,
    sessionId: session.sessionId, ...(session.sessionFile ? { sessionFile: session.sessionFile } : {}),
    sequence: 0, label: text(meta.label, 160), task: text(meta.task, 2000), state: 'running', startedAt, updatedAt: startedAt, messages: [], omitted: 0,
    contentLoss: { canonicalIds: [], unidentified: false } };
  run.captures.set(capture.nodeId, capture);
  let nextKey = 0, ended = false, lastEnd, pendingFinal;
  const messageObjects = new WeakMap(), activeMessages = new Map();
  // A bounded loss ledger survives projection eviction. Only actual commit IDs
  // let the consumer retire losses against its adopted canonical ancestry.
  const losses = new Map(); let unknownLoss = false;
  const loss = (key, truncated, canonicalId) => {
    if (truncated) {
      if (losses.size < 200 || losses.has(key)) losses.set(key, canonicalId);
      else unknownLoss = true;
    } else losses.delete(key);
    capture.contentLoss = { canonicalIds: [...new Set([...losses.values()].filter(Boolean))],
      unidentified: unknownLoss || [...losses.values()].some(id => !id) };
  };
  const touch = (terminal, refreshMetadata = true) => {
    if (refreshMetadata && session.sessionFile) capture.sessionFile = session.sessionFile;
    const metadata = refreshMetadata ? session.monitorMetadata?.() : undefined;
    if (metadata) capture.metadata = {
      ...(token(metadata.model) ? { model: metadata.model } : {}),
      ...(token(metadata.provider) ? { provider: metadata.provider } : {}),
      ...(token(metadata.thinking) ? { thinking: metadata.thinking } : {}),
      ...(count(metadata.contextTokens) ? { contextTokens: metadata.contextTokens } : {}),
      ...(count(metadata.contextWindow) ? { contextWindow: metadata.contextWindow } : {}),
    };
    capture.sequence++; capture.updatedAt = Date.now(); capture.bytes = messageBytes(capture);
    retainBudget([capture], 768 * 1024);
    if (hub) changed(hub);
    else { retainBudget([...transport.captures.values()], MAX_FILE - 64 * 1024); transport.changed(terminal); }
  };
  const append = value => {
    capture.messages.push(value);
    while (capture.messages.length > MAX_MESSAGES) { capture.messages.shift(); capture.omitted++; }
    return value;
  };
  const project = (message, key, phase) => {
    const role = text(message.role ?? 'assistant', 32), parts = typeof message.content === 'string' ? [{ type: 'text', text: message.content }] : message.content ?? [];
    const envelope = (content, kind, index, toolCallId, name, value) => {
      const contentFits = Buffer.byteLength(JSON.stringify(content)) <= MAX_CONTENT;
      const textFits = Buffer.byteLength(String(value ?? '')) <= MAX_CONTENT;
      // Keep the actual envelope metadata, but only this block's content. The
      // UI rejoins blocks using the explicit messageKey/offset, not text.
      const raw = role === 'toolResult' || typeof message.content === 'string' ? message : { ...message, content };
      const rawFits = Buffer.byteLength(JSON.stringify(raw)) <= MAX_CONTENT;
      loss(`${key}:${index}`, !contentFits || !textFits || !rawFits);
      return { key: `${key}:${index}`, messageKey: key, blockOffset: index, role, kind, text: text(value, MAX_CONTENT),
        ...(rawFits ? { rawMessage: structuredClone(raw) } : {}),
        ...(token(toolCallId) ? { toolCallId } : {}), ...(contentFits ? { content } : {}),
        ...(name ? { name: text(name, 96) } : {}),
        ...(typeof message.isError === 'boolean' ? { isError: message.isError } : {}), phase };
    };
    // A toolResult is one message, regardless of its number or kinds of blocks.
    if (message.role === 'toolResult') return [envelope(parts, 'toolResult', 0, message.toolCallId, message.toolName,
      parts.map(part => part.type === 'text' ? part.text : JSON.stringify(part)).join('\n'))];
    return parts.map((part, index) => {
      let content = [part];
      if (part.type === 'toolCall' && typeof part.argument_buffer === 'string' && part.argument_buffer.length) {
        // The live buffer is execution input, not the last successfully parsed JSON.
        let args;
        try { args = JSON.parse(part.argument_buffer); } catch { args = part.argument_buffer; }
        content = [{ ...part, arguments: args }];
      }
      return envelope(content, part.type === 'toolCall' ? 'toolCall' : 'text', index,
        part.type === 'toolCall' ? part.id : undefined, part.name,
        part.type === 'toolCall' ? (part.argument_buffer || JSON.stringify(part.arguments ?? {}))
          : part.type === 'thinking' ? part.thinking : part.type === 'text' ? part.text : JSON.stringify(part));
    });
  };
  const commit = (message, projections, slot) => {
    const identity = session.monitorCommit?.(message);
    if (identity?.canonicalId && token(identity.canonicalId)) {
      for (const projection of projections) {
        projection.canonicalId = identity.canonicalId;
        if (losses.has(projection.key)) loss(projection.key, true, identity.canonicalId);
      }
      capture.committedThrough = identity.committedThrough;
      slot.canonicalId = identity.canonicalId;
      // Only the last observed message whose persistence was still pending at
      // finish can extend that boundary, using its own ID, not today's cursor.
      // A successor may already have advanced a shared SessionManager by now.
      if (ended && pendingFinal === slot) capture.executionLeafId = identity.canonicalId;
      if (message.role === 'user' && !capture.taskEntryId) capture.taskEntryId = identity.canonicalId;
      // A queued identity reconciliation after finish must flush synchronously:
      // the detached runner can exit before its unref'ed coalescing timer runs.
      touch(ended, !ended);
    }
  };
  touch();
  return { event(event) {
    if (ended) return;
    if (['message_start', 'message_update', 'message_end'].includes(event.type) && event.message) {
      const message = event.message;
      const toolLoss = message.role === 'toolResult' && message.toolCallId ? `tool-${message.toolCallId}` : undefined;
      if (toolLoss) capture.messages = capture.messages.filter(part => part.key !== toolLoss);
      // Pi may publish a new message snapshot on update. Object identity wins;
      // an active role slot bridges those snapshots without replacing an
      // interleaved assistant when a user steer or tool result starts/ends.
      const activeKey = JSON.stringify([message.role, message.role === 'toolResult' ? message.toolCallId : null]);
      let slot = messageObjects.get(message);
      if (slot?.ended) return;
      if (!slot && event.type !== 'message_start') slot = activeMessages.get(activeKey);
      if (!slot) slot = { key: `message-${++nextKey}`, projections: [] };
      // Preserve omitted original tool-event metadata until its real result
      // record is committed; a bounded preview alone is not recovery.
      if (toolLoss && losses.has(toolLoss)) {
        loss(`${slot.key}:0`, true, losses.get(toolLoss));
        loss(toolLoss, false);
        slot.toolLoss = true;
      }
      messageObjects.set(message, slot);
      if (message.role === 'user' && !capture.taskMessageKey) capture.taskMessageKey = slot.key;
      if (event.type !== 'message_end') activeMessages.set(activeKey, slot);
      const projections = project(message, slot.key, event.type === 'message_end' ? 'complete' : 'streaming');
      if (slot.toolLoss) loss(`${slot.key}:0`, true);
      const keys = new Set(slot.projections.map(part => part.key));
      const projectedKeys = new Set(projections.map(part => part.key));
      for (const key of keys) if (!projectedKeys.has(key)) loss(key, false);
      const position = capture.messages.findIndex(part => keys.has(part.key));
      capture.messages = capture.messages.filter(part => !keys.has(part.key));
      if (position < 0) for (const part of projections) append(part);
      else {
        capture.messages.splice(position, 0, ...projections);
        while (capture.messages.length > MAX_MESSAGES) { capture.messages.shift(); capture.omitted++; }
      }
      slot.projections = projections;
      if (event.type === 'message_end') {
        slot.ended = true;
        lastEnd = { slot, message };
        if (activeMessages.get(activeKey) === slot) activeMessages.delete(activeKey);
        queueMicrotask(() => {
          try { commit(message, projections, slot); }
          catch (error) { monitoringFailure(meta.ownerSessionUuid, error); }
          finally {
            // SessionManager retains completed message objects. WeakMap values
            // must not retain every evicted projection for that whole lifetime.
            slot.projections = [];
            if (lastEnd?.slot === slot) lastEnd = undefined;
          }
        });
      }
      touch();
    } else if (event.type.startsWith('tool_execution_') && token(event.toolCallId)) {
      const key = `tool-${event.toolCallId}`;
      let part = capture.messages.find(part => part.key === key);
      if (!part) part = append({ key, toolCallId: event.toolCallId, role: 'toolResult', kind: 'toolResult', text: '', name: text(event.toolName, 96), phase: 'streaming' });
      const result = event.result ?? event.partialResult;
      if (event.type !== 'tool_execution_start') {
        if (Buffer.byteLength(JSON.stringify(event)) <= MAX_CONTENT) part.toolEvent = structuredClone(event);
        else delete part.toolEvent;
      }
      if (result?.content) {
        part.text = text(result.content.filter(item => item.type === 'text').map(item => item.text).join('\n'), MAX_CONTENT);
        if (Buffer.byteLength(JSON.stringify(result.content)) <= MAX_CONTENT) part.content = structuredClone(result.content);
        else delete part.content;
      }
      if (event.type !== 'tool_execution_start') loss(key, !part.toolEvent || (!!result?.content && !part.content));
      part.phase = event.type === 'tool_execution_end' ? 'complete' : 'streaming';
      if (typeof event.isError === 'boolean') part.isError = event.isError;
      capture.currentTool = part.phase === 'complete' ? undefined : part.name;
      // Keep final tool output until its toolResult message_end replaces it.
      touch();
    }
  }, finish(state = 'complete', error) {
    if (ended) return;
    ended = true; capture.state = state;
    const leaf = session.monitorLeaf?.();
    if (token(leaf)) capture.executionLeafId = leaf;
    if (lastEnd && !lastEnd.slot.canonicalId && !token(session.monitorCommit?.(lastEnd.message)?.canonicalId)) {
      pendingFinal = lastEnd.slot;
    }
    if (state === 'failed' && error) capture.executionError = text(error, 1900);
    touch(true);
  } };
}

// Observation must never change execution settlement, even for malformed events
// or native filesystem failure. Keep the error observable through the same feed.
function monitoringFailure(owner, error) {
  try {
    if (token(owner)) {
      const hub = hubFor(owner), message = `Subagent monitoring failed: ${text(error.message, 1000)}`;
      if (hub.error !== message) { hub.error = message; changed(hub); }
    } else if (remote) remote.fail(error);
    else console.error(`MiniPi monitoring unavailable: ${text(error.message, 1000)}`);
  } catch { console.error('MiniPi monitoring could not retain its failure; a fresh runtime is required.'); }
}
export function registerDetachedMonitoring(cfg, runnerAttempt) {
  try { return registerDetachedMonitoringImpl(cfg, runnerAttempt); }
  catch (error) { monitoringFailure(cfg.sessionId, error); return undefined; }
}
export function createMonitoringCapture(meta, session) {
  let capture;
  try { capture = createMonitoringCaptureImpl(meta, session); }
  catch (error) { monitoringFailure(meta.ownerSessionUuid, error); }
  return {
    event(event) { try { capture?.event(event); } catch (error) { monitoringFailure(meta.ownerSessionUuid, error); } },
    finish(state, error) { try { capture?.finish(state, error); } catch (failure) { monitoringFailure(meta.ownerSessionUuid, failure); } },
  };
}
