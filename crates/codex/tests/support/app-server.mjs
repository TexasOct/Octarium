// Deterministic subprocess peer for the public App Server transport tests.
import { createInterface } from "node:readline";
import assert from "node:assert/strict";
import * as fs from "node:fs";
const mode = process.argv[2] ?? "normal";
const send = value => process.stdout.write(JSON.stringify(value) + "\n");
const reply = (request, result) => send({ id: request.id, result });
let initialized = false, thread = false, turn, turnCount = 0, selectedModel="fixture-model",effort="medium",name=null;
let history = [], stateFile;
const remember = (turnId, item) => { history.push({ turnId, item }); fs.writeFileSync(stateFile, JSON.stringify({history,turnCount})); };
const read = createInterface({ input: process.stdin });
for await (const line of read) {
  const request = JSON.parse(line);
  assert.equal(request.jsonrpc, undefined);
  if (request.method === "initialize") {
    if (mode === "silent") continue;
    reply(request, { userAgent: "fixture/0.165.0", codexHome: process.cwd(), platformFamily: "unix", platformOs: "fixture" });
  } else if (request.method === "initialized") {
    initialized = true;
  } else if (["thread/start", "thread/resume"].includes(request.method)) {
    assert.ok(initialized); assert.equal(request.params.sandbox, "read-only");
    assert.equal(request.params.approvalPolicy, "never");
    stateFile = request.params.cwd + "/native-fixture-history.json";
    if (request.method === "thread/start") { assert.equal(request.params.ephemeral, false); history = []; turnCount = 0; }
    else { assert.equal(request.params.threadId, "native-thread"); const saved = JSON.parse(fs.readFileSync(stateFile,"utf8")); history=saved.history; turnCount=saved.turnCount; }
    fs.writeFileSync(stateFile, JSON.stringify({history,turnCount}));
    thread = true;
    reply(request, { thread: { id: "native-thread", cwd: request.params.cwd, ephemeral: false, name }, cwd: request.params.cwd,
      model: selectedModel=request.params.model??selectedModel, reasoningEffort:effort=request.params.config?.model_reasoning_effort??effort, modelProvider: "fixture", approvalPolicy: "never",
      sandbox: { type: mode === "unsafe" ? "dangerFullAccess" : "readOnly" } });
    if (mode === "ignore-eof") { process.stdin.unref(); read.close(); setInterval(() => {}, 1000); break; }
  } else if(request.method === "thread/name/set") {name=request.params.name;reply(request,{});
  } else if (request.method === "thread/items/list") {
    reply(request, { data: history, nextCursor: null });
  } else if (request.method === "model/list") {
    reply(request, { data: ["fixture-model","fixture-other"].map(model=>({ id:model,model, displayName:model, isDefault:model==="fixture-model", defaultReasoningEffort:"medium",supportedReasoningEfforts:[{reasoningEffort:"medium",description:"Medium"},{reasoningEffort:"high",description:"High"}] })), nextCursor: null });
  } else if (request.method === "turn/start") {
    assert.ok(thread); assert.equal(request.params.threadId, "native-thread");
    if (mode === "malformed") { process.stdout.write("not-json\n"); continue; }
    if (mode === "pending") continue;
    turn = `turn-${++turnCount}`;
    const notify = (method, params) => send({ method, params: { threadId: "native-thread", ...params } });
    notify("turn/started", { turn: { id: turn, status: "inProgress", items: [] } });
    reply(request, { turn: { id: turn, status: "inProgress", items: [] } });
    const user = { id: "user", type: "userMessage", content: request.params.input };
    remember(turn,user); notify("item/completed", { turnId: turn, item: user, completedAtMs: 1 });
    notify("item/started", { turnId: turn, item: { id: "answer", type: "agentMessage", text: "" }, startedAtMs: 2 });
    notify("item/agentMessage/delta", { turnId: turn, itemId: "answer", delta: "Codex fixture reply" });
    if (mode === "approval") {
      send({ id: 99, method: "item/commandExecution/requestApproval", params: { threadId: "native-thread", turnId: turn, itemId: "command", startedAtMs: 1 } });
      continue;
    }
    if (mode === "active") continue;
    const answer={ id: "answer", type: "agentMessage", text: "Codex fixture reply" };
    remember(turn,answer); notify("item/completed", { turnId: turn, item: answer, completedAtMs: 3 });
    notify("turn/completed", { turn: { id: turn, status: "completed", items: [] } });
    if (mode === "exit") { process.stdout.write("", () => process.exit(0)); break; }
  } else if (request.method === "turn/interrupt") {
    assert.equal(request.params.turnId, turn); reply(request, {});
    send({ method: "turn/completed", params: { threadId: "native-thread", turn: { id: turn, status: "interrupted", items: [] } } });
  } else if (request.id === 99) {
    assert.deepEqual(request.result, { decision: "cancel" });
    fs.writeFileSync("approval-cancelled", "yes");
    send({ method: "turn/completed", params: { threadId: "native-thread", turn: { id: turn, status: "interrupted", items: [] } } });
  } else throw new Error("Unexpected fixture request");
}
