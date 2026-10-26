// Installed by the exact-version monitoring patch. No dependency on diagnostic logs.
import * as fs from 'node:fs';
import { dirname, join, isAbsolute } from 'node:path';
import { randomUUID } from 'node:crypto';

const hubs = new Map();
const MAX_RUNS = 50, MAX_CHILDREN = 128, MAX_MESSAGES = 32, MAX_FILE = 48 * 1024;
const text = (value, max = 1000) => {
  const bytes = Buffer.from(String(value ?? '').replace(/[\u2028\u2029]/g, '\n'));
  return bytes.subarray(0, max).toString('utf8').replace(/\ufffd$/u, '');
};
const token = value => typeof value === 'string' && value.length > 0 && value.length <= 256 && !/[\u0000-\u001f]/u.test(value);
const count = value => Number.isSafeInteger(value) && value >= 0;
const identityFields = ['ownerSessionUuid', 'epoch', 'runId', 'attempt', 'capability'];
const active = capture => capture.state === 'running';
const hubFor = owner => {
  if (!token(owner)) throw new Error('Monitoring requires an exact owner');
  let hub = hubs.get(owner);
  if (!hub) {
    // A host may switch sessions. Retain only bounded dormant observation state.
    if (hubs.size >= 8) {
      const key = [...hubs.keys()].find(key => !hubs.get(key).listeners.size);
      if (!key) throw new Error('Monitoring owner capacity reached');
      for (const run of hubs.get(key).runs.values()) run.close?.();
      hubs.delete(key);
    }
    hub = { owner, epoch: randomUUID(), revision: 0, runs: new Map(), listeners: new Set() };
    hubs.set(owner, hub);
  }
  return hub;
};
function changed(hub) {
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
  const hub = hubs.get(job?.sessionId), run = hub?.runs.get(job?.asyncId);
  const capture = run && [...run.captures.values()].reverse().find(capture => capture.index === index);
  if (capture) node.observationTarget = { ...captureIdentity(hub, run, capture), epoch: hub.epoch };
  return node;
}
export function inventoryChanged(state) {
  if (token(state?.currentSessionId)) changed(hubFor(state.currentSessionId));
}
export function withInventoryCompanion(snapshot, owner) {
  const hub = hubFor(owner);
  const result = { ...snapshot, observationCompanion: { version: 1, ownerSessionUuid: owner, epoch: hub.epoch } };
  fitInventoryLinks(result, 4 * 1024 * 1024);
  // Optional metadata must never crowd out inventory at the original byte cap.
  // The small observation feed also advertises inventoryMode for this edge case.
  return Buffer.byteLength(JSON.stringify(result)) <= 4 * 1024 * 1024 ? result : snapshot;
}
export function fitInventoryLinks(snapshot, limit) {
  if (Buffer.byteLength(JSON.stringify(snapshot)) <= limit) return;
  const nodes = [...snapshot.runs];
  while (nodes.length) { const node = nodes.pop(); delete node.observationTarget; nodes.push(...node.children ?? []); }
}
export function inventoryMonitoringError(state) {
  if (!token(state?.currentSessionId)) return;
  const hub = hubFor(state.currentSessionId), error = 'Native inventory monitoring unavailable; retained inventory needs manual Refresh';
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
  const result = { version: 1, ownerSessionUuid: hub.owner, epoch: hub.epoch, revision: hub.revision, inventoryMode: 'full-tree-companion',
    coverage: { complete: false, modes: ['foreground', 'async'], limitations: ['Only executions registered by this patched runtime; 50 roots, 50 runs, 128 children/run, 32 live message projections/child. Existing full-tree status remains a separate protocol.'] },
    roots: roots.slice(0, 50), activeExecutions: executions, omitted: { roots: omitted, nodes: omitted, history: 0 } };
  const errors = [hub.error, hub.inventoryError, ...[...hub.runs.values()].map(run => run.error)].filter(Boolean);
  if (errors.length) result.historyError = text(errors.join('; '), 1900);
  return result;
}

export function monitoringCapabilities(ctx) {
  const owner = ctx?.sessionManager.getSessionId();
  if (!token(owner)) return {};
  const hub = hubFor(owner);
  return { runObservation: { version: 1 }, eventMonitoring: { version: 1, stream: 1, toolIdentity: 1, inventory: 'full-tree', transport: 'registered-atomic-snapshot', epoch: hub.epoch } };
}
export function attachMonitoring(options) {
  let attached, offTerminal;
  const restorers = [];
  const notify = hint => options.events.emit('subagents:observer:v1:changed', hint);
  const attach = () => {
    const owner = options.getContext()?.sessionManager.getSessionId();
    if (!token(owner)) return;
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
    for (const restore of restorers.splice(0)) restore();
    offTerminal?.(); offTerminal = undefined;
    attached?.listeners.delete(notify);
    if (attached && !attached.listeners.size) for (const run of attached.runs.values()) run.close?.();
    attached = undefined;
  } };
}
export function monitoringQuery(request, options, readHistory) {
  const hub = hubFor(options.getContext()?.sessionManager.getSessionId());
  if (request.method === 'observe') return snapshot(hub);
  const { run, capture } = inspectTarget(hub, request.params?.target);
  if (run.rearm && !run.watcher && !run.transportClosed) run.rearm();
  else run.refresh?.();
  const limit = request.params?.limit ?? 100;
  if (!Number.isInteger(limit) || limit < 1 || limit > 200) throw new Error('Invalid monitoring limit');
  // Only paths published by an actual child capture are registered. The file reader
  // performs its own no-follow/header validation; this hint confers no native lease.
  let history;
  if (capture.sessionFile) history = readHistory(capture.sessionFile, limit, [dirname(capture.sessionFile)], [capture.sessionFile]);
  if (history && history.sessionId !== capture.sessionId) history = undefined;
  const messages = capture.messages.slice(-MAX_MESSAGES).map(({ key, canonicalId, ...message }) => message);
  const reply = { version: 1, requestId: request.requestId, target: request.params.target, revision: hub.revision,
    kind: 'agent', label: capture.label, status: capture.state, ...(history ? { history } : {}),
    ...(capture.task ? { task: capture.task } : {}), messages,
    stream: { attempt: capture.attempt, sequence: capture.sequence, sessionId: capture.sessionId,
      ...(capture.committedThrough ? { committedThrough: capture.committedThrough } : {}), messages: capture.messages },
    fields: { task: capture.task ? 'available' : 'absent', transcript: 'available', output: 'absent' },
    truncated: { task: false, messages: capture.omitted ?? 0, finalOutput: false, transcript: !!capture.omitted },
    ...(run.error || hub.error || capture.contentTruncated ? { fieldErrors: { transcript: text(run.error ?? hub.error ?? "Structured live content exceeded its 1,000-byte bound; only bounded evidence is available until canonical history commits.", 1900) } } : {}) };
  while (Buffer.byteLength(JSON.stringify(reply)) > 60 * 1024 && reply.messages.length) {
    reply.messages.shift(); reply.truncated.messages++;
  }
  while (Buffer.byteLength(JSON.stringify(reply)) > 60 * 1024 && reply.history?.entries?.length) {
    reply.history.entries.shift(); reply.history.truncated.earlier = true;
  }
  if (Buffer.byteLength(JSON.stringify(reply)) > 60 * 1024) throw new Error('Monitoring inspection exceeds the transport bound');
  return reply;
}

function validateRemote(value, descriptor, run) {
  if (!value || value.version !== 1 || !identityFields.every(key => value[key] === descriptor[key]) || !count(value.sequence)
      || !Array.isArray(value.captures) || value.captures.length > MAX_CHILDREN) throw new Error('Foreign or invalid monitoring snapshot');
  if (value.error) throw new Error(text(value.error, 1000));
  const captures = new Map();
  for (const capture of value.captures) {
    if (!token(capture.attempt) || capture.nodeId !== `${descriptor.attempt}:${capture.attempt}` || !token(capture.sessionId) || !count(capture.index ?? 0)
        || !count(capture.sequence) || !['running', 'complete', 'failed', 'stopped'].includes(capture.state)
        || !Number.isSafeInteger(capture.updatedAt) || !Number.isSafeInteger(capture.startedAt)
        || typeof capture.label !== 'string' || capture.label.length > 160 || (capture.task && Buffer.byteLength(capture.task) > 2000)
        || (capture.sessionFile && (!isAbsolute(capture.sessionFile) || capture.sessionFile.length > 4096))
        || !Array.isArray(capture.messages) || capture.messages.length > MAX_MESSAGES) throw new Error('Invalid monitoring capture');
    if (captures.has(capture.nodeId)) throw new Error('Duplicate monitoring capture');
    for (const message of capture.messages) {
      if (!token(message.key) || !['streaming', 'complete'].includes(message.phase) || !['text', 'toolCall', 'toolResult'].includes(message.kind)
          || typeof message.role !== 'string' || message.role.length > 32 || typeof message.text !== 'string' || Buffer.byteLength(message.text) > 1000
          || (message.name !== undefined && (typeof message.name !== 'string' || message.name.length > 96))
          || (message.toolCallId !== undefined && !token(message.toolCallId))
          || (message.content !== undefined && (!Array.isArray(message.content) || Buffer.byteLength(JSON.stringify(message.content)) > 1000))
          || (message.canonicalId !== undefined && !token(message.canonicalId))) throw new Error('Invalid monitoring message');
    }
    const prior = run.captures.get(capture.nodeId);
    if (prior && capture.sequence < prior.sequence) throw new Error('Monitoring capture sequence regressed');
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
  if (!token(cfg.sessionId) || !token(cfg.id) || !cfg.asyncDir || !isAbsolute(cfg.asyncDir)) return undefined;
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
      const source = JSON.stringify(value);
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
  const descriptor = JSON.parse(raw);
  if (descriptor.version !== 1 || !identityFields.every(key => token(descriptor[key])) || !isAbsolute(descriptor.file)) throw new Error('Invalid monitoring launch grant');
  const captures = new Map(); let timer, sequence = 0, failure, problem;
  const flush = () => {
    clearTimeout(timer); timer = undefined;
    const value = { ...descriptor, sequence: ++sequence, captures: [...captures.values()], ...(problem ? { error: problem } : {}) };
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
    sequence: 0, label: text(meta.label, 160), task: text(meta.task, 2000), state: 'running', startedAt, updatedAt: startedAt, messages: [], omitted: 0 };
  run.captures.set(capture.nodeId, capture);
  let nextKey = 0, current, ended = false;
  const messageObjects = new WeakMap();
  const touch = terminal => { capture.sequence++; capture.updatedAt = Date.now(); if (hub) changed(hub); else transport.changed(terminal); };
  const append = value => {
    capture.messages.push(value);
    while (capture.messages.length > MAX_MESSAGES) { capture.messages.shift(); capture.omitted++; }
    return value;
  };
  const project = (message, key, phase) => {
    const role = text(message.role ?? 'assistant', 32), parts = typeof message.content === 'string' ? [{ type: 'text', text: message.content }] : message.content ?? [];
    const envelope = (content, kind, index, toolCallId, name, value) => {
      const contentFits = Buffer.byteLength(JSON.stringify(content)) <= 1000;
      if (!contentFits || Buffer.byteLength(String(value ?? '')) > 1000) capture.contentTruncated = true;
      return { key: `${key}:${index}`, role, kind, text: text(value),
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
  const commit = (message, projections) => {
    const identity = session.monitorCommit?.(message);
    if (identity?.canonicalId && token(identity.canonicalId)) {
      for (const projection of projections) projection.canonicalId = identity.canonicalId;
      capture.committedThrough = identity.committedThrough;
      touch();
    }
  };
  touch();
  return { event(event) {
    if (ended) return;
    if (['message_start', 'message_update', 'message_end'].includes(event.type) && event.message) {
      const message = event.message;
      if (message.role === 'toolResult' && message.toolCallId) capture.messages = capture.messages.filter(part => part.key !== `tool-${message.toolCallId}`);
      if (event.type === 'message_end' && messageObjects.has(message)) return;
      if (event.type === 'message_start' || !current) current = { key: `message-${++nextKey}`, role: message.role, projections: [] };
      // A consumed user steer/tool result may finish while the assistant streams.
      const slot = current.role === message.role ? current : { key: `message-${++nextKey}`, projections: [] };
      const projections = project(message, slot.key, event.type === 'message_end' ? 'complete' : 'streaming');
      const keys = new Set(slot.projections.map(part => part.key));
      const position = capture.messages.findIndex(part => keys.has(part.key));
      capture.messages = capture.messages.filter(part => !keys.has(part.key));
      if (position < 0) for (const part of projections) append(part);
      else {
        capture.messages.splice(position, 0, ...projections);
        while (capture.messages.length > MAX_MESSAGES) { capture.messages.shift(); capture.omitted++; }
      }
      slot.projections = projections;
      if (event.type === 'message_end') { messageObjects.set(message, projections); if (slot === current) current = undefined; queueMicrotask(() => commit(message, projections)); }
      touch();
    } else if (event.type.startsWith('tool_execution_') && token(event.toolCallId)) {
      const key = `tool-${event.toolCallId}`;
      let part = capture.messages.find(part => part.key === key);
      if (!part) part = append({ key, toolCallId: event.toolCallId, role: 'toolResult', kind: 'toolResult', text: '', name: text(event.toolName, 96), phase: 'streaming' });
      const result = event.result ?? event.partialResult;
      if (result?.content) {
        part.text = text(result.content.filter(item => item.type === 'text').map(item => item.text).join('\n'));
        if (Buffer.byteLength(JSON.stringify(result.content)) <= 1000) part.content = result.content;
        else { delete part.content; capture.contentTruncated = true; }
      }
      part.phase = event.type === 'tool_execution_end' ? 'complete' : 'streaming';
      if (event.isError) part.isError = true;
      capture.currentTool = part.phase === 'complete' ? undefined : part.name;
      // Keep final tool output until its toolResult message_end replaces it.
      touch();
    }
  }, finish(state = 'complete') { if (ended) return; ended = true; capture.state = state; touch(true); } };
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
    finish(state) { try { capture?.finish(state); } catch (error) { monitoringFailure(meta.ownerSessionUuid, error); } },
  };
}
