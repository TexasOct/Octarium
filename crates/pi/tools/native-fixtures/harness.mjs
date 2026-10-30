// AUTHORING CANDIDATE: no capture execution until fresh parent review.
// Uses the real RPC host and recovered producer's default SDK child factory.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readFileSync, writeFileSync, appendFileSync, mkdirSync, cpSync, symlinkSync, realpathSync } from "node:fs";
import { join, dirname, resolve, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { hash } from "./closure.mjs";
import { cleanup } from "./ownership.mjs";

const [output, tracePath, scenario, approval, pinsPath] = process.argv.slice(2);
let monitoredSources=[],primary;
try {
assert.equal(approval, "--execute-reviewed", "authoring only; obtain fresh parent review first");
assert.ok(["wire", "control", "outlive"].includes(scenario));
const pins = JSON.parse(readFileSync(pinsPath));
assert.equal(pins.packages.find(p=>p.root===pins.sdkRoot)?.version, "1.3.0");
assert.equal(pins.packages.find(p=>p.root===pins.producerRoot)?.version, "0.77.0-minipi-observer.5");
assert.equal(pins.missing.filter(item=>!item.optional).length, 0, "incomplete required dependency closure");
monitoredSources=[...pins.packages.flatMap(pkg=>pkg.sources),...pins.harnessSources,...pins.appSources];
for (const source of monitoredSources) {
  assert.equal(hash(readFileSync(source.path)), source.sha256, `changed source ${source.path}`);
}
const here = dirname(fileURLToPath(import.meta.url));
const root = realpathSync(process.cwd());
const project = join(root, "project"), agent = join(root, "agent"), runtimeProducer = join(root, "producer");
for (const path of [project, agent, join(root, "tmp"), join(root, "sessions")]) mkdirSync(path, { recursive: true });
// Fresh copy and explicit dependency links; never mutate the recovered F-v1 tree.
cpSync(pins.producerRoot, runtimeProducer, { recursive: true, filter: path=>!path.split("/").includes("node_modules") });
const runtimeSources = pins.packages.find(pkg=>pkg.root===pins.producerRoot).sources.map(source=>({
  ...source, path:join(runtimeProducer,relative(pins.producerRoot,source.path)),
}));
monitoredSources.push(...runtimeSources);
const verifyRuntimeSources = ()=>{
  for (const source of runtimeSources) assert.equal(hash(readFileSync(source.path)),source.sha256,`changed executed source ${source.path}`);
};
verifyRuntimeSources();
for (const [name, path] of Object.entries(pins.direct)) {
  const target = join(runtimeProducer, "node_modules", name); mkdirSync(dirname(target), { recursive: true }); symlinkSync(path, target);
}
const provider = join(here, "scripted-provider.mjs"), entry = join(runtimeProducer, "index.js");
mkdirSync(join(agent, "agents"), { recursive: true });
writeFileSync(join(agent, "agents", "fixture.md"), `---\nname: fixture\ndescription: deterministic offline SDK fixture\nmodel: minipi-offline-fixture/scripted\ntools: subagent\nskills: false\ninheritSkills: false\ninheritProjectContext: false\nallowNestedSubagents: true\nmaxSubagentDepth: 3\nextensions: ${provider},${entry}\n---\nOffline fixture.\n`);
writeFileSync(join(agent, "settings.json"), JSON.stringify({ packages: [], extensions: [provider, entry],
  defaultProvider: "minipi-offline-fixture", defaultModel: "scripted", compaction: { enabled: false },
  retry: { enabled: false } }));
const bridge = resolve(here, "../../assets/subagents_bridge.mjs"), liveness = resolve(here, "../../assets/liveness.mjs");
const args = [join(pins.sdkRoot, "dist/cli.js"), "--mode", "rpc", "--offline", "--no-approve", "--no-extensions",
  "--no-skills", "--no-prompt-templates", "--no-themes", "--no-context-files", "--no-mcp", "--tools", "subagent",
  "--session-dir", join(root, "sessions"), "--model", "minipi-offline-fixture/scripted",
  "--extension", liveness, "--extension", provider, "--extension", entry, "--extension", bridge,
  "--extension", join(here, "commands.mjs")];
const env = { PATH: process.env.PATH, HOME: root, PI_CODING_AGENT_DIR: agent, PI_OFFLINE: "1",
  PI_SUBAGENTS_PI_CODING_AGENT_PACKAGE_ROOT: pins.sdkRoot,
  TMPDIR: join(root, "tmp"), TMP: join(root, "tmp"), TEMP: join(root, "tmp"),
  MINIPI_FIXTURE_ROOT: root, MINIPI_FIXTURE_PINS: resolve(pinsPath), MINIPI_FIXTURE_TRACE: resolve(tracePath),
  NODE_OPTIONS: `--import=${join(here, "network-guard.mjs")}` };
for(const key of ["MINIPI_OWNERSHIP_DIR","MINIPI_OWNERSHIP_SECRET","MINIPI_CAPTURE_DEADLINE","MINIPI_SCENARIO_DEADLINE"]) env[key]=process.env[key];
const trace = event => appendFileSync(tracePath, `${JSON.stringify({ at: Date.now(), ...event })}\n`);
trace({ event: "host-launch", sdkRoot: pins.sdkRoot, args, root, environmentKeys: Object.keys(env) });
trace({ event: "runtime-source-closure", sources:runtimeSources, directDependencies:pins.direct });
const child = spawn(process.execPath, args, { cwd: project, env, stdio: ["pipe", "pipe", "pipe"] });
const records = [], pending = new Map(); let buffer = "", sequence = 0, fatal, finishing = false;
const deadline = Number(process.env.MINIPI_SCENARIO_DEADLINE);
child.on("error", error=>{ fatal = error; });
child.on("exit", (code, signal)=>{ trace({ event: "host-exit", code, signal }); if (code || !finishing) fatal = new Error(`RPC host exit ${code} ${signal}`); });
child.stdin.on("error", error=>{ fatal=error; });
child.stderr.on("data", bytes=>trace({ event: "host-stderr", text: bytes.toString() }));
child.stdout.setEncoding("utf8");
child.stdout.on("data", text=>{
  buffer += text;
  while (buffer.includes("\n")) {
    const end = buffer.indexOf("\n"), line = buffer.slice(0,end).replace(/\r$/, ""); buffer = buffer.slice(end+1);
    try {
      const record = JSON.parse(line); records.push(record); trace({ event: "rpc-record", record });
      if(record.type==="message_end" && record.message?.role==="assistant" && ["error","aborted"].includes(record.message.stopReason)) fatal=new Error(`actual host model failure: ${record.message.errorMessage??record.message.stopReason}`);
      if (record.type === "response" && pending.has(record.id)) { pending.get(record.id)(record); pending.delete(record.id); }
      if (record.type === "extension_ui_request" && ["confirm", "select", "input", "editor"].includes(record.method)) fatal = new Error("unexpected dialog; refuse implicit approval");
    } catch (error) { fatal = error; }
  }
});
const wait = async predicate=>{
  for (;;) { if (fatal) throw fatal; const value = predicate(); if (value) return value;
    assert.ok(Date.now()<deadline, "scenario deadline"); await new Promise(r=>setTimeout(r,25)); }
};
const command = async (type, data={})=>{
  const id = `native-command-${++sequence}`;
  let response; pending.set(id, value=>{ response=value; });
  trace({ event:"rpc-command", command:{id,type,...data} }); child.stdin.write(`${JSON.stringify({id,type,...data})}\n`);
  await wait(()=>response); assert.equal(response.success,true, response.error); return response.data;
};
const prompt = message=>command("prompt",{message});
const snapshot = ()=>{
  const raw = records.findLast(r=>r.widgetKey==="minipi-subagents" && r.widgetLines)?.widgetLines?.[0];
  return raw && JSON.parse(raw.slice("MINIPI_SUBAGENTS_JSON:".length));
};
const flatten = nodes=>nodes.flatMap(node=>[node,...flatten(node.children??[])]);
const agents = ()=>flatten(snapshot()?.roots??[]).filter(node=>node.kind==="agent");
const target = node=>({ ...node.identity, epoch:snapshot().epoch });
const encoded = value=>Buffer.from(JSON.stringify(value)).toString("base64url");
const detail = async (node, requestId)=>{
  const input = {requestId,target:target(node),limit:100};
  await prompt(`/minipi-subagents-inspect ${encoded(input)}`);
  return { requestId, target:input.target };
};
let scenarioFailure; const teardownErrors=[];
try {
  await command("get_state"); await wait(()=>snapshot());
  if (scenario==="control") {
    await prompt("FIXTURE_TASK:controller"); await wait(()=>agents().length===1 && snapshot().activeExecutions>0);
    const exact = target(agents()[0]), message = " exact native steering 😀\n";
    const input = {requestId:"native-explicit-steer",target:exact,message,receiptOnly:false};
    await prompt(`/minipi-subagents-steer ${encoded(input)}`);
    writeFileSync(join(root,"release-control"), "release");
    await wait(()=>snapshot().activeExecutions===0);
    await prompt(`/minipi-subagents-steer ${encoded(input)}`);
    const consumed = readFileSync(tracePath,"utf8").trim().split("\n").map(line=>JSON.parse(line))
      .filter(event=>event.event==="sdk-message-end" && event.message?.role==="user")
      .flatMap(event=>typeof event.message.content==="string" ? [event.message.content] : event.message.content.filter(c=>c.type==="text").map(c=>c.text))
      .filter(text=>text===message).map(text=>({text}));
    assert.equal(consumed.length,1,"exact native SDK message consumption");
    writeFileSync(output,JSON.stringify({frames:records.filter(r=>r.widgetKey?.startsWith("minipi-subagents")),target:exact,message,consumed}));
  } else {
    if (scenario==="wire") for (let n=0;n<6;n++) await prompt(`/fixture-spawn wire-${n}`);
    else await prompt("/fixture-spawn direct");
    let parentState, livenessSample;
    if (scenario==="outlive") {
      await wait(()=>snapshot().activeExecutions>0);
      const start = records.length; await prompt("FIXTURE_TASK:parent");
      await wait(()=>records.slice(start).some(r=>r.type==="agent_settled"));
      parentState=await command("get_state"); assert.equal(parentState.isStreaming,false);
      const offset=records.length; await prompt("/fixture-liveness");
      const notification=await wait(()=>records.slice(offset).find(r=>r.method==="notify" && r.message?.includes('"fixture":"liveness"')));
      livenessSample=JSON.parse(notification.message).sample;
      assert.equal(livenessSample.sessionId,parentState.sessionId);
      assert.equal(livenessSample.active,true); assert.equal(livenessSample.subagentsRegistered,true);
      writeFileSync(join(root,"release-direct"),"release");
      await wait(()=>agents().length===2 && snapshot().activeExecutions>0);
      writeFileSync(join(root,"release-nested"),"release");
    }
    await wait(()=>snapshot().activeExecutions===0 && agents().length===(scenario==="wire"?6:2));
    const details=[]; for (const [n,node] of agents().entries()) details.push(await detail(node,`native-inspect-${n}`));
    const frames=records.filter(r=>r.widgetKey?.startsWith("minipi-subagents"));
    if (scenario==="wire") writeFileSync(output,JSON.stringify({frames,ownerSessionUuid:snapshot().ownerSessionUuid,expectedExecutions:6,expectedOutputs:Array.from({length:6},(_,n)=>`NATIVE_wire-${n}_OUTPUT`)}));
    else {
      const reply = expected=>{
        const frame=frames.find(r=>r.widgetKey==="minipi-subagents-inspect" && r.widgetLines?.[0]
          && JSON.parse(r.widgetLines[0].slice("MINIPI_SUBAGENTS_INSPECT_JSON:".length)).finalOutput===expected);
        assert.ok(frame,`missing ${expected}`); const value=JSON.parse(frame.widgetLines[0].slice("MINIPI_SUBAGENTS_INSPECT_JSON:".length));
        return details.find(d=>d.requestId===value.requestId);
      };
      const directDetail=reply("OUTLIVING_NATIVE_DESCENDANT_OUTPUT"),nestedDetail=reply("EXACT_NATIVE_GRANDCHILD_OUTPUT");
      let livenessFinal;
      do {
        const offset=records.length; await prompt("/fixture-liveness");
        const notification=await wait(()=>records.slice(offset).find(r=>r.method==="notify" && r.message?.includes('"fixture":"liveness"')));
        livenessFinal=JSON.parse(notification.message).sample;
        assert.equal(livenessFinal.sessionId,parentState.sessionId);
        assert.equal(livenessFinal.subagentsRegistered,true);
        if(livenessFinal.active) await new Promise(resolve=>setTimeout(resolve,25));
      } while(livenessFinal.active && Date.now()<deadline);
      assert.equal(livenessFinal.active,false,"registered host liveness must settle independently");
      writeFileSync(output,JSON.stringify({frames,parentState,liveness:livenessSample,livenessFinal,detail:directDetail,nestedDetail}));
    }
  }
} catch(error) { scenarioFailure=error; }
finally {
  finishing = true;
  for (const marker of ["control","direct","nested"]) try {writeFileSync(join(root,`release-${marker}`),"cleanup-release");}catch(error){teardownErrors.push(error);}
  try { child.stdin.end(); } catch(error) {teardownErrors.push(error);}
  try { const result=await cleanup({directory:process.env.MINIPI_OWNERSHIP_DIR,secret:process.env.MINIPI_OWNERSHIP_SECRET,
    rootPid:child.pid,deadline:Number(process.env.MINIPI_CAPTURE_DEADLINE),receipt:join(root,"harness-cleanup.json")});
  assert.deepEqual(result.errors,[],"harness cleanup failed");
  assert.deepEqual(result.live,[],"owned descendants remain");
  assert.deepEqual(result.unknown??[],[],"unresolved descendant identity");
  } catch(error){teardownErrors.push(error);}
}
if(scenarioFailure || fatal || teardownErrors.length) throw new AggregateError([...(scenarioFailure?[scenarioFailure]:[]),...(fatal?[fatal]:[]),...teardownErrors],"scenario/cleanup failure");
verifyRuntimeSources();
} catch(error) { primary=error; }
finally {
  const sourceErrors=[];
  for(const source of monitoredSources) try { assert.equal(hash(readFileSync(source.path)),source.sha256,`changed source ${source.path}`); }
  catch(error) { sourceErrors.push(error.message); }
  const describe=error=>error instanceof AggregateError ? [error.message,...error.errors.flatMap(describe)] : error.message;
  writeFileSync(join(process.cwd(),"harness-source-checks.json"),JSON.stringify({primary:primary && describe(primary),sourceErrors},null,2),{flag:"wx"});
  if(primary || sourceErrors.length) throw new AggregateError([...(primary?[primary]:[]),...sourceErrors.map(message=>new Error(message))],"harness failure; preserve source-check receipt");
}
