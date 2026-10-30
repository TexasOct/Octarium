import test from 'node:test';
import assert from 'node:assert/strict';
import { randomUUID, createHash } from 'node:crypto';
import * as fs from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { spawn } from 'node:child_process';
import * as api from '../../assets/pi-subagents-monitoring.mjs';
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

test('finished attempts pin their own leaf when a resumed child reuses the session', async () => {
  const f = fixture(), child = session();
  child.sessionFile = '/tmp/exact-shared-session.jsonl';
  let leaf = 'original-final';
  child.monitorLeaf = () => leaf;
  const first = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'original', label: 'same' }, child);
  first.finish('failed', 'Subagent timed out after 1800000ms.');
  await delay(0);
  const firstTarget = f.target(f.observe().roots[0]);
  const resumed = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'resumed', label: 'same' }, child);
  leaf = 'resumed-final';
  resumed.finish('complete');
  await delay(0);
  const original = f.inspect(firstTarget);
  assert.equal(original.history.executionLeafId, 'original-final');
  assert.equal(original.executionError, 'Subagent timed out after 1800000ms.');
  assert.equal(original.status, 'failed');
  const next = f.inspect(f.target(f.observe().roots.find(n => n.identity.runId === 'resumed')));
  assert.equal(next.history.executionLeafId, 'resumed-final');
  assert.equal(next.status, 'complete');
  assert.equal(next.executionError, undefined);
  f.monitor.dispose();
});

test('late identity callback cannot repin a finished attempt to a resumed session cursor', async () => {
  const f=fixture(),child=session();
  child.sessionFile='/tmp/shared-race-session.jsonl';
  let leaf='before',identity,context=100;
  child.monitorLeaf=()=>leaf;
  child.monitorCommit=()=>identity;
  child.monitorMetadata=()=>({contextTokens:context});
  const capture=api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'race-A',label:'same'},child);
  const message={role:'assistant',content:[{type:'text',text:'final A'}]};
  capture.event({type:'message_end',message});
  leaf='final-A';identity={canonicalId:'final-A',committedThrough:leaf};
  capture.finish('failed','timeout');
  // Resume before the queued object-identity reconciliation runs.
  leaf='resume-B';context=200;
  identity={canonicalId:'final-A',committedThrough:leaf};
  await delay(0);
  const detail=f.inspect(f.target(f.observe().roots[0]));
  assert.equal(detail.history.executionLeafId,'final-A');
  assert.equal(detail.stream.messages[0].canonicalId,'final-A');
  assert.equal(detail.stream.metadata.contextTokens,100);
  f.monitor.dispose();
});

test('late persistence of the last actual message extends only to that record, not a later cursor', async () => {
  const f=fixture(),child=session();
  child.sessionFile='/tmp/shared-late-commit-session.jsonl';
  let identity;
  child.monitorLeaf=()=> 'before';
  child.monitorCommit=()=>identity;
  const capture=api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'late-A',label:'same'},child);
  capture.event({type:'message_end',message:{role:'assistant',content:'A'}});
  capture.finish();
  identity={canonicalId:'final-A',committedThrough:'later-B'};
  await delay(0);
  assert.equal(f.inspect(f.target(f.observe().roots[0])).history.executionLeafId,'final-A');
  f.monitor.dispose();
});

test('projection loss carries actual commit identity and repairs do not leave a sticky error', async () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'loss', label: 'same' }, child);
  child.subscribe(event => capture.event(event));
  const read = () => f.inspect(f.target(f.observe().roots[0]));
  const message = { role: 'assistant', content: [{ type: 'text', text: 'x'.repeat(128 * 1024 + 1) }] };
  child.emit('message_update', message);
  assert.equal(read().stream.contentLoss.unidentified, true);
  child.emit('message_end', message);
  await delay(0);
  assert.deepEqual(read().stream.contentLoss, { canonicalIds: ['record-0'], unidentified: false });
  assert.equal(read().fieldErrors, undefined, 'recoverable loss is not a permanent transcript error');
  const repaired = { role: 'assistant', content: [{ type: 'text', text: 'x'.repeat(128 * 1024 + 1) }] };
  child.emit('message_update', repaired);
  repaired.content[0].text = 'bounded final';
  child.emit('message_end', repaired);
  await delay(0);
  assert.deepEqual(read().stream.contentLoss, { canonicalIds: ['record-0'], unidentified: false });
  // Retention must not erase an unresolved oversized message's identity.
  for (let i = 0; i < 40; i++) child.emit('message_end', { role: 'user', content: `later ${i}` });
  await delay(0);
  assert.deepEqual(read().stream.contentLoss, { canonicalIds: ['record-0'], unidentified: false });
  f.monitor.dispose();
});

test('tool envelope loss survives bounded result preview until actual result commitment', async () => {
  const f=fixture(),child=session();
  const capture=api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'tool-loss',label:'same'},child);
  child.subscribe(event=>capture.event(event));
  const read=()=>f.inspect(f.target(f.observe().roots[0])).stream.contentLoss;
  capture.event({type:'tool_execution_end',toolCallId:'actual',toolName:'read',result:{content:[{type:'text',text:'small'}],details:{large:'x'.repeat(128*1024)}},isError:false});
  assert.equal(read().unidentified,true);
  const message={role:'toolResult',toolCallId:'actual',toolName:'read',content:[{type:'text',text:'small'}]};
  child.emit('message_start',message);
  assert.equal(read().unidentified,true,'preview does not recover original omitted details');
  child.emit('message_end',message);
  capture.finish();
  await delay(0);
  assert.deepEqual(read(),{canonicalIds:['record-0'],unidentified:false});
  f.monitor.dispose();
});

test('content loss ledger stays bounded and overflow remains explicitly unknown', async () => {
  const f=fixture(),child=session();
  const capture=api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'loss-capacity',label:'same'},child);
  child.subscribe(event=>capture.event(event));
  for(let i=0;i<205;i++) {
    child.emit('message_end',{role:'assistant',content:[{type:'text',text:'x'.repeat(128*1024+1)}]});
    await delay(0);
  }
  const loss=f.inspect(f.target(f.observe().roots[0])).stream.contentLoss;
  assert.equal(loss.canonicalIds.length,200);
  assert.equal(loss.unidentified,true);
  f.monitor.dispose();
});

test('bounded structured content reports loss and legacy never invents identity', () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'bounded', label: 'same', task: 'task' }, child);
  capture.event({ type: 'message_update', message: { role: 'assistant', content: [{ type: 'toolCall', name: 'bash', arguments: { command: 'x'.repeat(128 * 1024 + 1) } }] } });
  const reply = f.inspect(f.target(f.observe().roots[0]));
  assert.equal(reply.stream.messages[0].toolCallId, undefined);
  assert.equal(reply.stream.messages[0].content, undefined);
  assert.equal(reply.stream.contentLoss.unidentified, true);
  assert.ok(Buffer.byteLength(reply.stream.messages[0].text) <= 128 * 1024);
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
  capture.event({ type: 'message_end', message: { role: 'toolResult', content: [{ type: 'text', text: '文'.repeat(50_000) }, { type: 'future', payload: 8 }] } });
  const reply = read(), result = reply.stream.messages.at(-1);
  assert.equal(result.toolCallId, undefined);
  assert.equal(result.content, undefined);
  assert.ok(Buffer.byteLength(result.text) <= 128 * 1024);
  assert.equal(reply.stream.contentLoss.unidentified, true);
  f.monitor.dispose();
});


test('long text thinking arguments and tool output keep updating before commit', async () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'long', label: 'same' }, child);
  child.subscribe(event => capture.event(event));
  const inspect = () => f.inspect(f.target(f.observe().roots[0]));
  for (const suffix of ['first', 'latest']) {
    const value = '文'.repeat(5000) + suffix;
    child.emit('message_update', { role: 'assistant', content: [
      { type: 'thinking', thinking: value }, { type: 'text', text: value },
      { type: 'toolCall', id: 'long-call', name: 'read', arguments: { path: value } }
    ] });
    child.emit('tool_execution_update', undefined, { toolCallId: 'long-call', toolName: 'read', partialResult: { content: [{ type: 'text', text: value }] } });
    const reply = inspect();
    assert.equal(reply.stream.messages[0].content[0].thinking, value);
    assert.equal(reply.stream.messages[1].content[0].text, value);
    assert.equal(reply.stream.messages[2].content[0].arguments.path, value);
    assert.equal(reply.stream.messages[3].content[0].text, value);
    assert.equal(reply.stream.messages[1].blockOffset, 1);
    assert.equal(reply.fieldErrors, undefined);
    assert.ok(reply.stream.messages.every(message => !message.canonicalId), 'visible before persistence');
    assert.ok(Buffer.byteLength(JSON.stringify(reply)) > 64 * 1024);
  }
  f.monitor.dispose();
});

test('large exact detail drops duplicate compatibility content then bounds live history without mutating capture', () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ ownerSessionUuid: f.owner, runId: 'budget', label: 'same' }, child);
  const message = { role: 'assistant', content: Array.from({ length: 5 }, (_, index) => ({ type: 'text', text: `${index}:` + '"'.repeat(120 * 1024) })) };
  capture.event({ type: 'message_update', message });
  const target = f.target(f.observe().roots[0]);
  const first = f.inspect(target), second = f.inspect(target);
  assert.ok(Buffer.byteLength(JSON.stringify(first)) <= 1000 * 1024);
  assert.equal(first.messages.length, 0, 'compatibility duplicate yields to live evidence');
  assert.equal(first.truncated.transcript, true);
  assert.ok(first.truncated.messages > 0);
  assert.equal(first.stream.messages.at(-1).text, message.content.at(-1).text, 'latest content survives');
  assert.deepEqual(second, first, 'read-time budgeting must not mutate capture or accumulate omissions');
  f.monitor.dispose();
});


test('detached observer publishes long structured content and final commit through registered native watch', async () => {
  const f = fixture(), directory = fs.mkdtempSync(join(tmpdir(), 'minipi-live-content-'));
  const descriptor = api.registerDetachedMonitoring({ sessionId: f.owner, id: 'detached-content', asyncDir: directory }, randomUUID());
  const url = new URL('../../assets/pi-subagents-monitoring.mjs', import.meta.url).href;
  const script = `
    const api = await import(${JSON.stringify(url)});
    let commit;
    const session = { sessionId:'exact-child', monitorCommit:()=>commit };
    const capture = api.createMonitoringCapture({detached:true,runId:'detached-content',label:'same'}, session);
    const message = {role:'assistant',content:[{type:'thinking',thinking:'long reason '.repeat(2000)},{type:'text',text:'long text '.repeat(2000)+'first'}]};
    capture.event({type:'message_update',message});
    process.send('stream');
    process.on('message', () => {
      message.content[1].text='long text '.repeat(2000)+'latest';
      capture.event({type:'message_end',message});
      commit={canonicalId:'real-record',committedThrough:'real-record'};
      // Finish before commit's microtask: the final canonical IDs must still
      // reach disk even when the process has no referenced handles afterward.
      capture.finish();process.disconnect();
    });`;
  const proc = spawn(process.execPath, ['--input-type=module', '-e', script], {
    env: { ...process.env, MINIPI_SUBAGENTS_MONITOR: JSON.stringify(descriptor) }, stdio:['ignore','pipe','pipe','ipc'],
  });
  let stderr='', phase, processError;
  proc.on('error', error => { processError = error; });
  proc.stderr.on('data', bytes => { stderr += bytes; });
  proc.on('message', value => { phase = value; });
  const wait = async predicate => {
    const deadline = Date.now()+5000;
    while (!predicate()) {
      if (processError) throw processError;
      assert.ok(Date.now()<deadline, stderr || 'detached observer timed out'); await delay(5);
    }
  };
  try {
    await wait(()=>phase === 'stream');
    await wait(()=>f.observe().roots.length > 0);
    const target = f.target(f.observe().roots[0]);
    const first = f.inspect(target);
    assert.ok(first.stream.messages[1].text.endsWith('first'));
    assert.ok(first.stream.messages[0].content[0].thinking.length > 1000);
    await new Promise((resolve, reject) => proc.send('finish', error => error ? reject(error) : resolve()));
    await wait(()=>f.observe().roots[0].state === 'complete');
    const last = f.inspect(target);
    assert.ok(last.stream.messages[1].text.endsWith('latest'));
    assert.equal(last.stream.messages[1].canonicalId, 'real-record');
    assert.equal(last.stream.messages[1].blockOffset, 1);
    const sequence = last.stream.sequence;
    const foreign = JSON.parse(fs.readFileSync(descriptor.file));
    foreign.capability = 'foreign'; foreign.sequence++;
    fs.writeFileSync(descriptor.file, JSON.stringify(foreign));
    await wait(()=>f.observe().historyError);
    assert.equal(f.inspect(target).stream.sequence, sequence, 'foreign grant must not replace good evidence');
    assert.equal(f.observe().roots[0].state, 'complete');
  } finally {
    if (proc.exitCode === null) proc.kill();
    f.monitor.dispose(); fs.rmSync(directory,{recursive:true,force:true});
  }
});


test('interleaved started user and tool messages never replace an active assistant slot', async () => {
  const f = fixture(), child = session();
  const capture = api.createMonitoringCapture({ownerSessionUuid:f.owner, runId:'interleaved', label:'same'},child);
  child.subscribe(event=>capture.event(event));
  const assistant = {role:'assistant',content:[{type:'text',text:'first'}]};
  child.emit('message_start',assistant);
  const target=f.target(f.observe().roots[0]);
  const key=f.inspect(target).stream.messages[0].key;
  for (const message of [{role:'user',content:'steer'}, {role:'toolResult',toolCallId:'real',toolName:'read',content:[{type:'text',text:'result'}]}]) {
    child.emit('message_start',message); child.emit('message_end',message);
  }
  const final={role:'assistant',content:[{type:'text',text:'latest'}]};
  child.emit('message_update',final); child.emit('message_end',final);
  await delay(0);
  const messages=f.inspect(target).stream.messages.filter(message=>message.role==='assistant');
  assert.equal(messages.length,1);
  assert.equal(messages[0].key,key);
  assert.equal(messages[0].text,'latest');
  assert.equal(messages[0].canonicalId,'record-2');
  f.monitor.dispose();
});


test('guarded patch manifest pins the exact observer module bytes', () => {
  const module = fs.readFileSync(new URL('../../assets/pi-subagents-monitoring.mjs', import.meta.url));
  const manifest = JSON.parse(fs.readFileSync(new URL('../../../../scripts/pi-subagents-monitoring.patch.json', import.meta.url)));
  assert.equal(createHash('sha256').update(module).digest('hex'), manifest.moduleSha256);
});


test('parallel tool result snapshots keep their execution-owned slots', async () => {
  const f=fixture(),child=session();
  const capture=api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'parallel-results',label:'same'},child);
  child.subscribe(event=>capture.event(event));
  for (const id of ['first','second']) child.emit('message_start',{role:'toolResult',toolCallId:id,toolName:'read',content:[{type:'text',text:id+' partial'}]});
  for (const id of ['first','second']) child.emit('message_end',{role:'toolResult',toolCallId:id,toolName:'read',content:[{type:'text',text:id+' final'}]});
  await delay(0);
  const messages=f.inspect(f.target(f.observe().roots[0])).stream.messages;
  assert.equal(messages.length,2);
  assert.deepEqual(messages.map(message=>[message.toolCallId,message.text,message.canonicalId]),[
    ['first','first final','record-0'],['second','second final','record-1']
  ]);
  assert.notEqual(messages[0].messageKey,messages[1].messageKey);
  f.monitor.dispose();
});


test('original tool envelopes and execution metadata survive observation without synthesis', async () => {
  const f=fixture(),child=session();
  const capture=api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'original-envelopes',label:'same'},child);
  child.subscribe(event=>capture.event(event));
  const call={role:'assistant',model:'child-model',provider:'child-provider',content:[{type:'thinking',thinking:'reason'},{type:'toolCall',id:'actual',name:'read',arguments:{path:'src/file.rs'}}],future:{preserve:true}};
  child.emit('message_update',call);
  const target=f.target(f.observe().roots[0]);
  const parts=f.inspect(target).stream.messages;
  assert.equal(parts[0].rawMessage.model,'child-model');
  assert.deepEqual(parts[1].rawMessage.content,[call.content[1]]);
  assert.equal('toolCallId' in parts[1].rawMessage,false,'do not manufacture message-level routing fields on assistant');
  const partial={content:[{type:'text',text:'partial'}],details:{lines:3},futureMeta:{exact:true}};
  child.emit('tool_execution_update',undefined,{toolCallId:'actual',toolName:'read',partialResult:partial});
  let tool=f.inspect(target).stream.messages.at(-1);
  assert.deepEqual(tool.toolEvent.partialResult,partial);
  assert.equal(tool.toolEvent.type,'tool_execution_update');
  const result={...partial,content:[{type:'text',text:'final'}],details:{lines:7}};
  child.emit('tool_execution_end',undefined,{toolCallId:'actual',toolName:'read',result,isError:false,durationMs:1240});
  tool=f.inspect(target).stream.messages.at(-1);
  assert.deepEqual(tool.toolEvent.result,result);assert.equal(tool.toolEvent.durationMs,1240);
  const message={role:'toolResult',toolCallId:'actual',toolName:'read',...result,isError:false,durationMs:1240,other:{keep:'original'}};
  child.emit('message_end',message);await delay(0);
  tool=f.inspect(target).stream.messages.at(-1);
  assert.deepEqual(tool.rawMessage,message);
  assert.equal(tool.toolEvent,undefined,'committed message replaces temporary tool event evidence');
  assert.equal(tool.canonicalId,'record-0');
  assert.equal(f.inspect(target).messages.at(-1).rawMessage.details.lines,7,'bounded compatibility path retains original too');
  f.monitor.dispose();
});


test('file-backed producer ownership maps exactly to the parent UUID for background capture and inventory links', () => {
  const owner=randomUUID(),file='/parent/session-directory/'+ 'long-directory/'.repeat(30)+'parent.jsonl';
  const f=fixture(owner);
  const ctx={sessionManager:{getSessionId:()=>owner,getSessionFile:()=>file}};
  f.options.getContext=()=>ctx;
  api.monitoringCapabilities(ctx,'native-tree');
  const directory=fs.mkdtempSync(join(tmpdir(),'minipi-owner-path-'));
  try {
    const descriptor=api.registerDetachedMonitoring({sessionId:file,id:'detached-path',asyncDir:directory},'runner-attempt');
    assert.equal(descriptor.ownerSessionUuid,owner,'execution path is not a separate owner UUID');
    const child=session();child.monitorMetadata=()=>({model:'child-model',provider:'child-provider',thinking:'xhigh',contextTokens:1234,contextWindow:100000});
    const capture=api.createMonitoringCapture({ownerSessionUuid:owner,runId:'foreground-path',label:'same'},child);
    const node=api.linkInventoryNode({id:'display-only'},{sessionId:file,asyncId:'foreground-path'},0);
    assert.equal(node.observationTarget.ownerSessionUuid,owner);
    assert.equal(api.withInventoryCompanion({runs:[],caps:{maxSerializedBytes:32768}},file).observationCompanion.ownerSessionUuid,owner);
    const detail=f.inspect(f.target(f.observe().roots[0]));assert.deepEqual(detail.stream.metadata,{model:'child-model',provider:'child-provider',thinking:'xhigh',contextTokens:1234,contextWindow:100000});
    capture.finish();
  } finally {f.monitor.dispose();fs.rmSync(directory,{recursive:true,force:true});}
});

test('delegated task identity is captured from the first new user event, never inherited history', async () => {
  const f=fixture(),child=session();
  child.messages.push({role:'user',content:'inherited parent turn'});
  const capture=api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'task-entry',label:'same'},child);
  child.subscribe(event=>capture.event(event));
  child.emit('message_end',{role:'user',content:'Task: exact new delegated task'});
  await delay(0);
  const target=f.target(f.observe().roots[0]),first=f.inspect(target);
  assert.equal(first.stream.taskEntryId,'record-0');
  assert.equal(first.stream.taskMessageKey,first.stream.messages[0].messageKey);
  child.emit('message_end',{role:'user',content:'later steering stays visible'});await delay(0);
  assert.equal(f.inspect(target).stream.taskEntryId,'record-0');
  f.monitor.dispose();
});

test('legacy history reference requires exact contained file and actual header identity', () => {
  const directory=fs.mkdtempSync(join(tmpdir(),'minipi-history-reference-')),file=join(directory,'actual.jsonl');
  const content=[{type:'session',version:3,id:'real-child',cwd:directory},{type:'message',id:'task',parentId:null,message:{role:'user',content:'actual delegated task'}}].map(value=>JSON.stringify(value)).join('\n')+'\n';
  fs.writeFileSync(file,content);
  try {
    const history=api.readMonitoringHistoryReference(file,[directory],undefined,true);
    assert.equal(history.sessionId,'real-child');assert.equal(history.sessionFile,fs.realpathSync(file));assert.equal(history.taskEntryId,'task');
    assert.equal(api.readMonitoringHistoryReference(file,[join(directory,'elsewhere')]),undefined);
    assert.equal(api.readMonitoringHistoryReference(file,[directory],undefined,false).taskEntryId,undefined,'fork history is never guessed as delegated task');
    const link=join(directory,'link.jsonl');fs.symlinkSync(file,link);
    assert.equal(api.readMonitoringHistoryReference(link,[directory]),undefined);
  }finally{fs.rmSync(directory,{recursive:true,force:true});}
});
