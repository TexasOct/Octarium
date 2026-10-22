import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const source = readFileSync(new URL("./subagents_bridge.ts", import.meta.url));
const { default: extension } = await import(`data:text/javascript;base64,${source.toString("base64")}`);
const requestEvent = "subagents:rpc:v1:request";
const readyEvent = "subagents:rpc:v1:ready";
const changedEvent = "subagents:observer:v1:changed";
const target = { ownerSessionUuid: "owner", providerId: "pi-subagents", epoch: "epoch-a", runId: "one", nodeId: "child:0" };
const snapshot = { version: 1, ownerSessionUuid: "owner", epoch: "epoch-a", revision: 1,
  coverage: { complete: false, modes: ["single"], limitations: [] }, roots: [], activeExecutions: 0, omitted: { roots: 0, nodes: 0, history: 0 } };
const wait = async predicate => {
  const deadline = Date.now() + 2500;
  while (!predicate()) { assert.ok(Date.now() < deadline, "Bridge did not settle"); await new Promise(resolve => setTimeout(resolve, 5)); }
};
function fixture() {
  const listeners = new Map(), handlers = new Map(), commands = new Map(), widgets = [], calls = [];
  const events = {
    on(name, handler) { const set = listeners.get(name) ?? new Set(); set.add(handler); listeners.set(name, set); return () => { set.delete(handler); if (!set.size) listeners.delete(name); }; },
    emit(name, data) { for (const handler of [...listeners.get(name) ?? []]) handler(data); },
  };
  const ctx = { mode: "rpc", sessionManager: { getSessionId: () => "owner" },
    ui: { setWidget: (key, lines) => widgets.push({ key, lines }) } };
  extension({ events, on(name, handler) { handlers.set(name, handler); }, registerCommand(name, command) { commands.set(name, command); } });
  const reply = (request, data) => events.emit(`subagents:rpc:v1:reply:${request.requestId}`, {
    version: 1, requestId: request.requestId, method: request.method, success: true, data,
  });
  const off = events.on(requestEvent, request => calls.push(request));
  const stop = () => { handlers.get("session_shutdown")({}, ctx); off(); };
  return { listeners, handlers, commands, widgets, events, ctx, calls, reply, stop };
}

test("discovers either producer load order and coalesces unchanged observations without starting execution", async () => {
  for (const readyFirst of [false, true]) {
    const f = fixture();
    const producer = f.events.on(requestEvent, request => {
      assert.ok(["ping", "observe", "inspect"].includes(request.method));
      f.reply(request, request.method === "ping" ? { capabilities: { runObservation: { version: 1 } } } : snapshot);
    });
    try {
      if (readyFirst) f.events.emit(readyEvent, { capabilities: { runObservation: { version: 1 } } });
      f.handlers.get("session_start")({}, f.ctx);
      await wait(() => f.widgets.some(widget => widget.key === "minipi-subagents"));
      const before = f.widgets.length;
      for (let n = 0; n < 8; n++) f.events.emit(changedEvent, { version: 1, ...snapshot });
      await new Promise(resolve => setTimeout(resolve, 140));
      assert.equal(f.widgets.length, before);
      assert.equal(f.calls.filter(call => call.method === "observe").length, 2);
      assert.equal(JSON.parse(f.widgets[0].lines[0].slice("MINIPI_SUBAGENTS_JSON:".length)).kind, "minipi.subagents.snapshot");
    } finally { producer(); f.stop(); }
    assert.equal(f.listeners.size, 0);
  }
});

test("selected inspection is exact, bounded and emit/retract correlated; foreign targets never reach the producer", async () => {
  const f = fixture();
  const producer = f.events.on(requestEvent, request => {
    if (request.method === "ping") f.reply(request, { capabilities: { runObservation: { version: 1 } } });
    if (request.method === "observe") f.reply(request, snapshot);
    if (request.method === "inspect") f.reply(request, { version: 1, requestId: request.requestId, target, revision: 1, task: "Exact\n任务", messages: [],
      fields: { task: "available", transcript: "absent", output: "absent" }, truncated: { task: false, messages: 0, finalOutput: false, transcript: false } });
  });
  try {
    f.handlers.get("session_start")({}, f.ctx);
    await wait(() => f.widgets.length > 0);
    const encode = value => Buffer.from(JSON.stringify(value)).toString("base64url");
    await f.commands.get("minipi-subagents-inspect").handler(encode({ requestId: "native-42", target, limit: 100 }), f.ctx);
    const details = f.widgets.filter(widget => widget.key === "minipi-subagents-inspect");
    assert.equal(details.length, 2);
    const reply = JSON.parse(details[0].lines[0].slice("MINIPI_SUBAGENTS_INSPECT_JSON:".length));
    assert.deepEqual(reply.target, target); assert.equal(reply.requestId, "native-42"); assert.equal(reply.task, "Exact\n任务");
    assert.equal(details[1].lines, undefined);
    const before = f.calls.length;
    await assert.rejects(f.commands.get("minipi-subagents-inspect").handler(encode({ requestId: "foreign", target: { ...target, ownerSessionUuid: "other" } }), f.ctx));
    assert.equal(f.calls.length, before);
    await assert.rejects(f.commands.get("minipi-subagents-inspect").handler(encode({ requestId: "huge", target, limit: 201 }), f.ctx));
  } finally { producer(); f.stop(); }
  assert.equal(f.listeners.size, 0);
});

test("replacement cancels in-flight subscriptions and ignores an old owner reply", async () => {
  const f = fixture();
  const producer = f.events.on(requestEvent, request => { if (request.method === "ping") f.reply(request, { capabilities: { runObservation: { version: 1 } } }); });
  try {
    f.handlers.get("session_start")({}, f.ctx);
    await wait(() => f.calls.some(call => call.method === "observe"));
    const pending = f.calls.find(call => call.method === "observe");
    f.handlers.get("session_start")({}, { ...f.ctx, sessionManager: { getSessionId: () => "replacement" } });
    f.reply(pending, snapshot);
    await new Promise(resolve => setTimeout(resolve, 10));
    assert.equal(f.widgets.length, 0);
    assert.equal(f.listeners.has(`subagents:rpc:v1:reply:${pending.requestId}`), false);
  } finally { producer(); f.stop(); }
  assert.equal(f.listeners.size, 0);
});

test("legacy producer leaves async widgets intact and refuses all-run detail queries", async () => {
  const f = fixture();
  const producer = f.events.on(requestEvent, request => f.reply(request, { capabilities: {} }));
  try {
    f.handlers.get("session_start")({}, f.ctx);
    await wait(() => f.calls.length > 0);
    await new Promise(resolve => setTimeout(resolve, 10));
    assert.equal(f.calls.some(call => call.method === "observe"), false);
    assert.equal(f.widgets.length, 0);
    await assert.rejects(f.commands.get("minipi-subagents-inspect").handler(Buffer.from(JSON.stringify({ requestId: "old", target })).toString("base64url"), f.ctx));
  } finally { producer(); f.stop(); }
});

test("observation failure retracts live freshness and recovery republishes an unchanged revision", async () => {
  const f = fixture(); let fail = false;
  const producer = f.events.on(requestEvent, request => {
    if (request.method === "ping") f.reply(request, { capabilities: { runObservation: { version: 1 } } });
    if (request.method === "observe") {
      if (fail) f.events.emit(`subagents:rpc:v1:reply:${request.requestId}`, { version:1, requestId:request.requestId, method:"observe", success:false });
      else f.reply(request, snapshot);
    }
  });
  try {
    f.handlers.get("session_start")({}, f.ctx); await wait(() => f.widgets.length > 0);
    fail = true;
    await assert.rejects(f.commands.get("minipi-subagents-observe").handler("", f.ctx));
    assert.equal(f.widgets.at(-1).key, "minipi-subagents");
    assert.equal(f.widgets.at(-1).lines, undefined);
    fail = false; f.events.emit(readyEvent, { capabilities: { runObservation: { version: 1 } } });
    await wait(() => f.widgets.at(-1).lines !== undefined);
    assert.equal(JSON.parse(f.widgets.at(-1).lines[0].slice("MINIPI_SUBAGENTS_JSON:".length)).revision, 1);
    f.events.emit(readyEvent, { capabilities: {} });
    assert.equal(f.widgets.at(-1).lines, undefined);
    assert.ok(f.calls.every(call => ["ping", "observe"].includes(call.method)));
  } finally { producer(); f.stop(); }
  assert.equal(f.listeners.size, 0);
});

test("explicit child control uses the exact method and stable request ID; receipt reads do not steer", async () => {
  const f = fixture();
  const controlCalls = [];
  const producer = f.events.on(requestEvent, request => {
    if (request.method === "ping") f.reply(request, { capabilities: { runObservation: { version: 1 }, observedAgentControl: { version: 1 } } });
    if (request.method === "observe") f.reply(request, snapshot);
    if (["steerObserved", "controlReceipt"].includes(request.method)) {
      controlCalls.push(request);
      f.reply(request, { version: 1, requestId: request.requestId, target: request.params.target, state: "queued" });
    }
  });
  const encode = input => Buffer.from(JSON.stringify(input)).toString("base64url");
  try {
    f.handlers.get("session_start")({}, f.ctx);
    await wait(() => f.widgets.some(widget => widget.key === "minipi-subagents"));
    const input = { requestId: "child-exact-42", target, message: " exact 😀\n", receiptOnly: false };
    await f.commands.get("minipi-subagents-steer").handler(encode(input), f.ctx);
    await f.commands.get("minipi-subagents-steer").handler(encode({ ...input, receiptOnly: true }), f.ctx);
    assert.deepEqual(controlCalls.map(call => call.method), ["steerObserved", "controlReceipt"]);
    assert.ok(controlCalls.every(call => call.requestId === input.requestId));
    assert.deepEqual(controlCalls[0].params, { target, message: input.message });
    assert.deepEqual(controlCalls[1].params, { target });
    const receipt = JSON.parse(f.widgets.find(widget => widget.key === "minipi-subagents-control" && widget.lines).lines[0].slice("MINIPI_SUBAGENTS_CONTROL_JSON:".length));
    assert.deepEqual(receipt.target, target);
    assert.equal(receipt.state, "queued");
    for (const bad of [{ ...input, target: { ...target, ownerSessionUuid: "foreign" } }, { ...input, message: " " }, { ...input, message: "😀".repeat(2049) }]) {
      await assert.rejects(f.commands.get("minipi-subagents-steer").handler(encode(bad), f.ctx));
    }
    assert.equal(controlCalls.length, 2);
  } finally { producer(); f.stop(); }
  assert.equal(f.listeners.size, 0);
});

test("control capability is separate and a mismatched control reply remains unknown", async () => {
  const f = fixture();
  let controls = false, writes = 0;
  const producer = f.events.on(requestEvent, request => {
    if (request.method === "ping") f.reply(request, { capabilities: { runObservation: { version: 1 } } });
    if (request.method === "observe") f.reply(request, snapshot);
    if (request.method === "steerObserved") { writes++; f.reply(request, { version: 1, requestId: request.requestId, target: { ...target, nodeId: "wrong" }, state: "delivered" }); }
  });
  try {
    f.handlers.get("session_start")({}, f.ctx);
    await wait(() => f.widgets.length > 0);
    const input = { requestId: "uncertain-42", target, message: "draft", receiptOnly: false };
    const encoded = Buffer.from(JSON.stringify(input)).toString("base64url");
    await assert.rejects(f.commands.get("minipi-subagents-steer").handler(encoded, f.ctx));
    assert.equal(writes, 0);
    f.events.emit(readyEvent, { capabilities: { runObservation: { version: 1 }, observedAgentControl: { version: 1 } } });
    await f.commands.get("minipi-subagents-steer").handler(encoded, f.ctx);
    const receipt = JSON.parse(f.widgets.find(widget => widget.key === "minipi-subagents-control" && widget.lines).lines[0].slice("MINIPI_SUBAGENTS_CONTROL_JSON:".length));
    assert.equal(receipt.state, "unknown");
    assert.deepEqual(receipt.target, target);
    assert.equal(writes, 1);
  } finally { producer(); f.stop(); }
});
