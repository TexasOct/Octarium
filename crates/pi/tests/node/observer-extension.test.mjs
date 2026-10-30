import test from "node:test";
import assert from "node:assert/strict";
import * as fs from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { pathToFileURL } from "node:url";
import { createConnection } from "node:net";
import { EventEmitter, once } from "node:events";
import { latestWriter } from "../../assets/observer-child.mjs";
import parentObserver from "../../assets/observer-parent.mjs";
import bridge from "../../assets/subagents_bridge.mjs";
import registerChildren from "../../assets/subagents-registration.mjs";

const wait = async predicate => {
  const until = Date.now() + 3000;
  while (!predicate()) { assert.ok(Date.now() < until, "observer did not settle"); await new Promise(resolve => setTimeout(resolve, 5)); }
};
function api(sessionId, tools = []) {
  const handlers = new Map(), commands = new Map(), widgets = [], listeners = new Map();
  const pi = { on(name, handler) { const list = handlers.get(name) ?? []; list.push(handler); handlers.set(name, list); },
    registerCommand(name, command) { commands.set(name, command); }, getAllTools: () => tools,
    events: { on(name, handler) { const set = listeners.get(name) ?? new Set(); set.add(handler); listeners.set(name, set); return () => { set.delete(handler); if (!set.size) listeners.delete(name); }; },
      emit(name, value) { for (const handler of listeners.get(name) ?? []) handler(value); } } };
  let entries = [];
  const ctx = { mode: "rpc", sessionManager: { getSessionId: () => sessionId,
    getBranch: () => entries, getLeafId: () => entries.at(-1)?.id ?? null },
    ui: { setWidget: (key, lines) => widgets.push({ key, lines }), notify() {} } };
  return { pi, ctx, commands, widgets, listeners, setEntries(value) { entries = value; },
    async emit(name, event = {}) { for (const handler of handlers.get(name) ?? []) await handler(event, ctx); } };
}
function producer(temp) {
  const root = join(temp, "node_modules/pi-subagents"); fs.mkdirSync(root, { recursive: true });
  fs.writeFileSync(join(root, "package.json"), JSON.stringify({ name: "pi-subagents", type: "module", exports: { "./required-child-extensions": "./public.mjs" } }));
  fs.writeFileSync(join(root, "public.mjs"), `export function registerRequiredChildExtensions(input) {
    globalThis[Symbol.for("minipi.test.required")] = input;
    return { dispose() { delete globalThis[Symbol.for("minipi.test.required")]; } };
  }`);
  fs.writeFileSync(join(root, "extension.mjs"), "export default () => {};\n");
  return [{ name: "subagent", sourceInfo: { path: join(root, "extension.mjs") } }];
}

test("public registration loads independent child extension; exact public commit IDs and disconnect survive bridge", async () => {
  const temp = fs.mkdtempSync(join(tmpdir(), "minipi-observer-test-"));
  const parent = api("owner", producer(temp)), observer = parentObserver(parent.pi, registerChildren);
  bridge(parent.pi, observer);
  const required = Symbol.for("minipi.test.required");
  const pending = parent.pi.events.on("subagents:rpc:v1:request", request => {
    parent.pi.events.emit(`subagents:rpc:v1:reply:${request.requestId}`, { version: 1, requestId: request.requestId, method: request.method,
      success: true, data: request.method === "ping" ? { capabilities: {} } : {} });
  });
  const child = api("child");
  try {
    await parent.emit("session_start");
    const registration = globalThis[required];
    assert.equal(registration.sessionId, "owner");
    assert.equal(registration.requireForAllRunners, undefined, "monitoring never rejects external runners");
    const path = registration.extensions[0].path;
    assert.ok(!path.startsWith(temp), "required module survives parent lease cleanup");
    (await import(pathToFileURL(path).href)).default(child.pi);
    await child.emit("session_start"); await child.emit("agent_start");
    const message = { role: "assistant", content: [{ type: "text", text: "same content" }] };
    await child.emit("message_start", { message });
    await child.emit("message_update", { message });
    await wait(() => observer.snapshot().roots.length === 1);
    const node = observer.snapshot().roots[0];
    assert.equal(node.identity.providerId, "pi-session-observer");
    assert.equal(node.identity.runId, "child");
    assert.equal(node.execution, undefined, "do not guess foreground vs detached");
    const target = { ...node.identity, epoch: observer.snapshot().epoch };
    assert.equal(observer.inspect({ requestId: "one", target }).stream.messages[0].canonicalId, undefined);
    child.setEntries([{ type: "message", id: "actual-entry", parentId: null, message }]);
    await child.emit("turn_end", { message, messageEntryId: "actual-entry", toolResults: [], toolResultEntryIds: [] });
    await child.emit("agent_settled");
    await wait(() => observer.inspect({ requestId: "one", target }).stream.messages[0]?.canonicalId === "actual-entry");
    const detail = observer.inspect({ requestId: "one", target });
    assert.equal(detail.history.leafId, "actual-entry");
    assert.equal(detail.history.sessionFile, undefined, "socket evidence grants no filesystem read authority");
    assert.equal(detail.history.executionLeafId, undefined, "settled is not a plugin attempt boundary");
    assert.equal(detail.status, "paused", "settled is not successful execution completion");
    // The SDK can compact missing tool-result receipts; never associate by position.
    const first = { role: "toolResult", toolCallId: "first", toolName: "read", content: [] };
    const second = { role: "toolResult", toolCallId: "second", toolName: "read", content: [] };
    child.setEntries([{ type: "message", id: "second-id", parentId: null, message: second }]);
    await child.emit("turn_end", { message, toolResults: [first, second], toolResultEntryIds: ["second-id"] });
    await child.emit("agent_settled");
    await wait(() => observer.inspect({ requestId: "one", target }).stream.messages.some(m => m.canonicalId === "second-id"));
    assert.equal(observer.inspect({ requestId: "one", target }).stream.messages.find(m => m.canonicalId === "second-id").toolCallId, "second");
    await child.emit("tool_execution_update", { type: "tool_execution_update", toolCallId: "second", toolName: "read", partialResult: { content: [] } });
    await child.emit("agent_settled");
    assert.equal(observer.inspect({ requestId: "one", target }).stream.messages.find(m => m.toolCallId === "second").canonicalId, "second-id", "late progress cannot replace a canonical result");
    await child.emit("message_update", { message: { ...message, content: "x".repeat(140 * 1024) } });
    await child.emit("agent_settled");
    await wait(() => observer.inspect({ requestId: "one", target }).stream.contentLoss?.unidentified);
    await child.emit("message_update", { message }); await child.emit("agent_settled");
    await wait(() => !observer.inspect({ requestId: "one", target }).stream.contentLoss);
    // Small entries still obey the protocol's count cap. Live assistant updates
    // retain recency even after a large number of tool slots appeared.
    child.setEntries(Array.from({ length: 240 }, (_, index) => ({ type: "message", id: `entry-${index}`,
      parentId: index ? `entry-${index - 1}` : null, message })));
    for (let index = 0; index < 40; index++) await child.emit("tool_execution_update", {
      type: "tool_execution_update", toolCallId: `tool-${index}`, toolName: "read", partialResult: { content: [] },
    });
    const latest = { ...message, content: [{ type: "text", text: "latest assistant".repeat(6000) }] };
    await child.emit("message_update", { message: latest }); await child.emit("agent_settled");
    await wait(() => observer.inspect({ requestId: "one", target }).history.entries.length === 200);
    const bounded = observer.inspect({ requestId: "one", target });
    assert.equal(bounded.history.truncated.earlier, true);
    assert.ok(bounded.stream.messages.some(m => m.text === latest.content[0].text));
    assert.throws(() => observer.inspect({ requestId: "foreign", target: { ...target, epoch: "old" } }));
    await wait(() => parent.widgets.some(w => w.key === "minipi-subagents" && w.lines?.[0].includes("pi-session-observer")));
    const encoded = Buffer.from(JSON.stringify({ requestId: "inspect", target })).toString("base64url");
    await parent.commands.get("minipi-subagents-inspect").handler(encoded, parent.ctx);
    assert.ok(parent.widgets.some(w => w.key === "minipi-subagents-inspect" && w.lines?.[0].includes("latest assistant")));
    await child.emit("session_shutdown");
    await wait(() => observer.snapshot().roots[0].freshness === "disconnected");
    assert.equal(observer.snapshot().roots[0].state, "paused");
    await assert.rejects(parent.commands.get("minipi-subagents-steer").handler("", parent.ctx));
  } finally {
    await child.emit("session_shutdown"); await parent.emit("session_shutdown"); pending();
    fs.rmSync(temp, { recursive: true, force: true });
  }
  assert.equal(globalThis[required], undefined); assert.equal(parent.listeners.size, 0);
});

test("missing plugin integration remains partial and does not veto execution or claim complete coverage", async () => {
  const parent = api("owner"), observer = parentObserver(parent.pi);
  try {
    await parent.emit("session_start");
    const snapshot = observer.snapshot();
    assert.equal(snapshot.coverage.complete, false);
    assert.ok(snapshot.coverage.limitations.some(value => value.includes("unavailable")));
    assert.deepEqual(snapshot.roots, []);
  } finally { await parent.emit("session_shutdown"); }
});

test("native public notifications refresh bounded stock status without source patches or idle polling", async () => {
  const parent = api("owner"); bridge(parent.pi);
  let statuses = 0;
  const off = parent.pi.events.on("subagents:rpc:v1:request", request => {
    if (request.method === "status") { statuses++; assert.equal(request.params, undefined); }
    parent.pi.events.emit(`subagents:rpc:v1:reply:${request.requestId}`, { version: 1, requestId: request.requestId, method: request.method, success: true,
      data: request.method === "ping" ? { capabilities: { asyncStatusSnapshot: { version: 1 } }, events: { jobsChanged: "public:changed" } }
        : { asyncSnapshot: { kind: "pi-subagents.async-status-snapshot", version: 1, runs: [], omitted: { runs: 4, children: 0, byteLimitExceeded: false } } } });
  });
  try {
    await parent.emit("session_start"); await wait(() => statuses === 1);
    parent.pi.events.emit("public:changed", { version: 1 }); await wait(() => statuses === 2);
    await new Promise(resolve => setTimeout(resolve, 180)); assert.equal(statuses, 2);
  } finally { await parent.emit("session_shutdown"); off(); }
  assert.equal(parent.listeners.size, 0);
});

// Exercise the same bounded writer used by each real child connection.
test("latest writer preserves the final snapshot through backpressure and graceful close", async () => {
  const connection = new EventEmitter();
  const writes = [];
  Object.assign(connection, { writable: true, destroyed: false,
    write(source) { writes.push(source); return false; },
    end() { this.ended = true; this.emit("close"); },
    destroy() { this.destroyed = true; this.emit("close"); },
  });
  const writer = latestWriter(connection);
  writer.push("first"); writer.push("superseded"); writer.push("final"); const closing = writer.close();
  assert.equal(writer.close(), closing, "shutdown is idempotent");
  assert.deepEqual(writes, ["first"]);
  assert.equal(connection.ended, undefined);
  connection.emit("drain");
  assert.deepEqual(writes, ["first", "final"]);
  assert.equal(connection.ended, true);
  await closing;
});

test("socket frames are bounded individually, authenticated and tied to one capture connection", async () => {
  const temp = fs.mkdtempSync(join(tmpdir(), "minipi-observer-frames-"));
  const parent = api("owner", producer(temp)), observer = parentObserver(parent.pi, registerChildren);
  let socket;
  try {
    await parent.emit("session_start");
    const source = fs.readFileSync(globalThis[Symbol.for("minipi.test.required")].extensions[0].path, "utf8");
    const grant = JSON.parse(source.match(/observe\(pi, (.+)\);/)[1]);
    socket = createConnection(grant.endpoint); socket.on("error", () => {}); await once(socket, "connect");
    const frame = { version: 1, token: grant.token, owner: grant.owner, capture: "capture", sessionId: "child",
      sequence: 1, state: "running", messages: [], history: { version: 1, sessionId: "child", entries: [], leafId: null,
        truncated: { earlier: false, oversizedRecords: 0, malformedRecords: 0, partialRecords: 0 } },
      padding: "x".repeat(300 * 1024) };
    socket.write(JSON.stringify(frame) + "\n" + JSON.stringify({ ...frame, sequence: 2 }) + "\n");
    await wait(() => observer.snapshot().roots.length === 1);
    const node = observer.snapshot().roots[0], target = { ...node.identity, epoch: observer.snapshot().epoch };
    await wait(() => observer.inspect({ requestId: "frame", target }).stream.sequence === 2);
    assert.equal(observer.snapshot().roots[0].freshness, "live");
    socket.write(JSON.stringify({ ...frame, sequence: 3, token: "foreign" }) + "\n");
    await wait(() => observer.snapshot().roots[0].freshness === "disconnected");
    assert.equal(observer.inspect({ requestId: "frame", target }).stream.sequence, 2);
    assert.equal(observer.snapshot().roots[0].state, "running", "disconnect is not execution completion");
  } finally { socket?.destroy(); await parent.emit("session_shutdown"); fs.rmSync(temp, { recursive: true, force: true }); }
});
