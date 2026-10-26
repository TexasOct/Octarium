import test from 'node:test';
import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import * as api from './pi-subagents-monitoring.mjs';
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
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

test('automatic CHANGED observations preserve real tool IDs, thinking and commit handoff', async () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'structured', label: 'same', task: 'task' }, child);
  child.subscribe(event => capture.event(event));
  let latest, notifications = 0;
  const off = f.options.events.on('subagents:observer:v1:changed', () => {
    const node = f.observe().roots[0];
    if (node) { latest = f.inspect(f.target(node)); notifications++; }
  });
  const message = { role: 'assistant', content: [{ type: 'thinking', thinking: 'reason' }, { type: 'toolCall', id: 'real-call', name: 'bash', arguments: { command: 'printf ok' } }] };
  child.emit('message_update', message);
  assert.equal(latest.stream.messages[0].content[0].type, 'thinking');
  assert.equal(latest.stream.messages[1].toolCallId, 'real-call');
  message.content[1].arguments.command = 'printf changed'; child.emit('message_update', message);
  assert.equal(latest.stream.messages[1].content[0].arguments.command, 'printf changed');
  child.emit('tool_execution_update', undefined, { toolCallId: 'real-call', toolName: 'bash', partialResult: { content: [{ type: 'text', text: 'partial' }] } });
  assert.equal(latest.stream.messages.at(-1).phase, 'streaming');
  assert.equal(latest.stream.messages.at(-1).toolCallId, 'real-call');
  child.emit('message_end', message);
  child.emit('message_end', { role: 'toolResult', toolCallId: 'real-call', toolName: 'bash', isError: true, content: [{ type: 'text', text: 'failed' }] });
  await delay(0);
  assert.equal(latest.stream.messages.at(-1).isError, true);
  assert.equal(latest.stream.messages.at(-1).canonicalId, 'record-1');
  assert.equal(latest.stream.messages.filter(part => part.kind === 'toolResult').length, 1);
  assert.ok(notifications >= 4, 'updates arrive via subscribed invalidation without manual refresh');
  off(); f.monitor.dispose();
});

test('bounded structured content reports loss and legacy never invents identity', () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'bounded', label: 'same', task: 'task' }, child);
  capture.event({ type: 'message_update', message: { role: 'assistant', content: [{ type: 'toolCall', name: 'bash', arguments: { command: 'x'.repeat(1100) } }] } });
  const reply = f.inspect(f.target(f.observe().roots[0]));
  assert.equal(reply.stream.messages[0].toolCallId, undefined);
  assert.equal(reply.stream.messages[0].content, undefined);
  assert.match(reply.fieldErrors.transcript, /bound/);
  assert.ok(Buffer.byteLength(reply.stream.messages[0].text) <= 1000);
  f.monitor.dispose();
});

test('multi-block tool result is one complete envelope through progress final and commit', async () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'multi', label: 'same' }, child);
  child.subscribe(event => capture.event(event));
  const content = [{ type: 'text', text: 'first' }, { type: 'image', mimeType: 'image/png', data: 'AAAA' }, { type: 'text', text: 'second' }, { type: 'future', metadata: { exact: true } }];
  const read = () => f.inspect(f.target(f.observe().roots[0])).stream.messages;
  child.emit('tool_execution_update', undefined, { toolCallId: 'multi-real', toolName: 'read', partialResult: { content } });
  assert.equal(read()[0].phase, 'streaming');
  child.emit('tool_execution_end', undefined, { toolCallId: 'multi-real', toolName: 'read', result: { content }, isError: true });
  child.emit('message_end', { role: 'toolResult', toolCallId: 'multi-real', toolName: 'read', isError: true, content });
  await delay(0);
  const results = read().filter(part => part.kind === 'toolResult');
  assert.equal(results.length, 1);
  assert.deepEqual(results[0].content, content);
  assert.equal(results[0].toolCallId, 'multi-real');
  assert.equal(results[0].name, 'read');
  assert.equal(results[0].isError, true);
  assert.equal(results[0].phase, 'complete');
  assert.equal(results[0].canonicalId, 'record-0');
  f.monitor.dispose();
});

test('mixed blocks and real argument buffer survive, oversized result is explicitly bounded', () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'buffer', label: 'same' }, child);
  const read = () => f.inspect(f.target(f.observe().roots[0]));
  capture.event({ type: 'message_update', message: { role: 'assistant', content: [
    { type: 'thinking', thinking: 'reason' }, { type: 'text', text: 'mixed' }, { type: 'future', payload: 7 },
    { type: 'toolCall', id: 'buffer-real', name: 'read', arguments: {}, argument_buffer: '{"path":"actual' }
  ] } });
  const parts = read().stream.messages;
  assert.deepEqual(parts[2].content, [{ type: 'future', payload: 7 }]);
  assert.equal(parts[3].text, '{"path":"actual');
  assert.equal(parts[3].content[0].arguments, '{"path":"actual');
  capture.event({ type: 'message_end', message: { role: 'toolResult', content: [{ type: 'text', text: '文'.repeat(600) }, { type: 'future', payload: 8 }] } });
  const reply = read(), result = reply.stream.messages.at(-1);
  assert.equal(result.toolCallId, undefined);
  assert.equal(result.content, undefined);
  assert.ok(Buffer.byteLength(result.text) <= 1000);
  assert.match(reply.fieldErrors.transcript, /bound/);
  f.monitor.dispose();
});
