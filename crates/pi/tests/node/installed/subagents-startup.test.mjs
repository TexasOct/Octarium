// Actual SDK + stock producer. No source transformer or private producer import.
import test from "node:test";
import assert from "node:assert/strict";
import * as fs from "node:fs";
import { join, dirname } from "node:path";
import { tmpdir, homedir } from "node:os";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import { createHash } from "node:crypto";

const installed = process.env.PI_SUBAGENTS_CURRENT_ROOT ?? join(homedir(), ".pi/agent/npm/node_modules/pi-subagents");
const sdk = process.env.MINIPI_PI_SDK_PATH ?? join(homedir(), ".pi/agent/install/releases/1.4.0/node_modules/@earendil-works/pi-coding-agent");
const supported = fs.existsSync(join(installed, "package.json")) && fs.existsSync(join(sdk, "dist/index.js"));
const digest = path => createHash("sha256").update(fs.readFileSync(path)).digest("hex");
function inventory(directory) {
  return fs.readdirSync(directory, { withFileTypes: true }).flatMap(entry => {
    if (entry.name === "node_modules" || entry.name.startsWith(".minipi-")) return [];
    const path = join(directory, entry.name);
    return entry.isDirectory() ? inventory(path) : entry.isFile() ? [[path, digest(path)]] : [];
  });
}
function assets(directory) {
  for (const name of ["app-bridge.mjs", "liveness.mjs", "subagents_bridge.mjs", "subagents-registration.mjs", "observer-parent.mjs", "observer-child.mjs"])
    fs.copyFileSync(new URL(`../../../assets/${name}`, import.meta.url), join(directory, name));
}

for (const asynchronous of [false, true]) test(`stock ${asynchronous ? "detached" : "foreground"} child loads independent observer through public SDK interfaces`, { skip: !supported }, () => {
  const temp = fs.mkdtempSync(join(tmpdir(), "minipi-sdk-observer-")), privateDir = join(temp, "private assets");
  fs.mkdirSync(privateDir); assets(privateDir);
  const before = inventory(installed);
  const ai = pathToFileURL(join(dirname(sdk), "pi-ai/dist/index.js")).href;
  const provider = join(temp, "provider.mjs");
  fs.writeFileSync(provider, `import { createAssistantMessageEventStream } from ${JSON.stringify(ai)};
    export default pi => pi.registerProvider("observer-fixture", {
      api: "observer-fixture", baseUrl: "http://unused.invalid", apiKey: "fixture-only",
      models: ["parent", "child"].map(id => ({ id, name:id, reasoning:false, input:["text"],
        cost:{input:0,output:0,cacheRead:0,cacheWrite:0},contextWindow:32000,maxTokens:4096 })),
      streamSimple(model, context) {
        const stream = createAssistantMessageEventStream();
        const message = { role:"assistant",api:model.api,provider:model.provider,model:model.id,timestamp:Date.now(),
          content:[],stopReason:"pending",usage:{input:0,output:0,cacheRead:0,cacheWrite:0,totalTokens:0,
            cost:{input:0,output:0,cacheRead:0,cacheWrite:0,total:0}} };
        queueMicrotask(() => {
          stream.push({type:"start",partial:message});
          if (model.id === "parent" && !context.messages.some(m => m.role === "toolResult" && m.toolCallId === "delegate")) {
            const toolCall = {type:"toolCall",id:"delegate",name:"subagent",arguments:{agent:"observer-fixture",task:"Child observation fixture",async:${asynchronous}}};
            message.content.push(toolCall); stream.push({type:"toolcall_start",contentIndex:0,partial:message});
            stream.push({type:"toolcall_delta",contentIndex:0,delta:JSON.stringify(toolCall.arguments),partial:message});
            stream.push({type:"toolcall_end",contentIndex:0,toolCall,partial:message});message.stopReason="toolUse";
          } else {
            message.content.push({type:"text",text:""});stream.push({type:"text_start",contentIndex:0,partial:message});
            message.content[0].text = model.id === "child" ? "Observed child fixture response" : "Parent fixture done";
            stream.push({type:"text_delta",contentIndex:0,delta:message.content[0].text,partial:message});
            stream.push({type:"text_end",contentIndex:0,content:message.content[0].text,partial:message});message.stopReason="stop";
          }
          stream.push({type:"done",reason:message.stopReason,message});stream.end();
        });
        return stream;
      }
    });`);
  const agentDir = join(temp, "agents"); fs.mkdirSync(agentDir, { recursive: true });
  fs.writeFileSync(join(agentDir, "observer-fixture.md"), `---\nname: observer-fixture\ndescription: Offline observer test\nmodel: observer-fixture/child\ntools:\nextensions:\n  - ${JSON.stringify(provider)}\nacceptance: { level: none, reason: offline observer fixture }\n---\nReply once.\n`);
  const script = `
    import assert from "node:assert/strict";
    import {createEventBus,createAgentSession,DefaultResourceLoader,SettingsManager,SessionManager,ModelRuntime} from ${JSON.stringify(pathToFileURL(join(sdk, "dist/index.js")).href)};
    import {AuthStorage} from ${JSON.stringify(pathToFileURL(join(sdk, "dist/core/auth-storage.js")).href)};
    import {createRequire} from "node:module";import {pathToFileURL} from "node:url";
    const settingsManager=SettingsManager.inMemory(),eventBus=createEventBus(),widgets=[],terminals=[];
    eventBus.on("subagent:process-terminal",proof=>terminals.push(proof));
    const runtime=await ModelRuntime.create({credentials:AuthStorage.inMemory(),modelsPath:null,refreshOnCreate:false,allowModelNetwork:false});
    const resourceLoader=new DefaultResourceLoader({cwd:${JSON.stringify(temp)},agentDir:${JSON.stringify(temp)},settingsManager,eventBus,noExtensions:true,noSkills:true,noPromptTemplates:true,noThemes:true,
      additionalExtensionPaths:[${JSON.stringify(join(installed, "bundle/index.js"))},${JSON.stringify(join(privateDir, "app-bridge.mjs"))},${JSON.stringify(provider)}]});
    await resourceLoader.reload();
    const {session,extensionsResult}=await createAgentSession({cwd:${JSON.stringify(temp)},agentDir:${JSON.stringify(temp)},settingsManager,modelRuntime:runtime,resourceLoader,sessionManager:SessionManager.inMemory(${JSON.stringify(temp)})});
    assert.deepEqual(extensionsResult.errors,[]);
    const uiContext = {setWidget:(key,lines)=>widgets.push({key,lines}),notify:()=>{},setStatus:()=>{},
      setToolsExpanded:()=>{},getToolsExpanded:()=>false,setWorkingMessage:()=>{},setWorkingVisible:()=>{},setWorkingIndicator:()=>{},
      setHiddenThinkingLabel:()=>{},setFooter:()=>{},setHeader:()=>{},setTitle:()=>{},getEditorText:()=>""};
    const errors=[];
    try {
      await session.bindExtensions({mode:"rpc",uiContext,onError:error=>errors.push(error)});
      const require=createRequire(${JSON.stringify(join(installed, "bundle/index.js"))});
      const {registerRequiredChildExtensions}=await import(pathToFileURL(require.resolve("pi-subagents/required-child-extensions")).href);
      assert.throws(()=>registerRequiredChildExtensions({sessionId:session.sessionManager.getSessionId(),extensions:[{id:"duplicate",path:${JSON.stringify(provider)}}]}),/already|registered|one /i,"MiniPi uses the real public registry");
      assert.equal(globalThis[Symbol.for("minipi.subagents.preload.v1")],undefined);
      const model=runtime.getModel("observer-fixture","parent");assert.ok(model);await session.setModel(model,{persist:false});
      await session.prompt("Delegate once",{expandPromptTemplates:false});
      const until=Date.now()+5000;let snapshot;
      while(Date.now()<until){
        snapshot=widgets.filter(w=>w.key==="minipi-subagents"&&w.lines).map(w=>JSON.parse(w.lines[0].slice("MINIPI_SUBAGENTS_JSON:".length))).at(-1);
        if(snapshot?.roots?.length)break;
        await new Promise(resolve=>setTimeout(resolve,20));
      }
      assert.ok(snapshot?.roots?.length,"child observer captured through stock required extension API: "+JSON.stringify({errors,results:session.messages.filter(m=>m.role==="toolResult")}));
      const target={...snapshot.roots[0].identity,epoch:snapshot.epoch};
      const command=session.extensionRunner.getCommand("minipi-subagents-inspect");assert.ok(command);
      await session.prompt("/minipi-subagents-inspect "+Buffer.from(JSON.stringify({requestId:"actual-sdk",target})).toString("base64url"));
      let detail=widgets.filter(w=>w.key==="minipi-subagents-inspect"&&w.lines).map(w=>JSON.parse(w.lines[0].slice("MINIPI_SUBAGENTS_INSPECT_JSON:".length))).at(-1);
      const detailUntil=Date.now()+3000;
      while(!detail?.history.entries.some(e=>JSON.stringify(e).includes("Observed child fixture response"))&&Date.now()<detailUntil){
        await new Promise(resolve=>setTimeout(resolve,20));
        await session.prompt("/minipi-subagents-inspect "+Buffer.from(JSON.stringify({requestId:"actual-sdk",target})).toString("base64url"));
        detail=widgets.filter(w=>w.key==="minipi-subagents-inspect"&&w.lines).map(w=>JSON.parse(w.lines[0].slice("MINIPI_SUBAGENTS_INSPECT_JSON:".length))).at(-1);
      }
      assert.ok(detail.history.entries.some(e=>JSON.stringify(e).includes("Observed child fixture response")),JSON.stringify(detail));
      assert.equal(detail.target.providerId,"pi-session-observer");assert.equal(detail.history.executionLeafId,undefined);
      if (${asynchronous}) {
        const result=session.messages.find(m=>m.role==="toolResult"&&m.toolCallId==="delegate");
        const runId=result?.details?.runId;assert.ok(runId,"async result supplies public run identity");
        const until=Date.now()+10000;
        const terminal=()=>terminals.find(proof=>proof.version===1&&proof.runId===runId&&proof.state==="observed"&&Number.isFinite(proof.observedAt)&&
          proof.instances?.some(instance=>instance.kind==="runner"&&instance.processInstanceId===proof.runnerProcessInstanceId&&Number.isFinite(instance.closeObservedAt)&&instance.exitCode===0&&instance.signal===null));
        while(!terminal()&&Date.now()<until)await new Promise(resolve=>setTimeout(resolve,20));
        assert.ok(terminal(),"exact fixture runner must be observed closed before teardown: "+JSON.stringify(terminals));
      }
      assert.deepEqual(errors,[]);
      console.log("MINIPI_PUBLIC_OBSERVER:ok");
    } finally {await session.extensionRunner.emit({type:"session_shutdown",reason:"quit"});session.dispose();}
  `;
  try {
    const result = spawnSync(process.execPath, ["--input-type=module", "-e", script], {
      cwd: temp, env: { ...process.env, HOME: temp, PI_CODING_AGENT_DIR: temp, MINIPI_PI_SDK_PATH: sdk,
        PI_SUBAGENTS_PI_CODING_AGENT_PACKAGE_ROOT: sdk }, encoding: "utf8", timeout: 30000, maxBuffer: 2 * 1024 * 1024,
    });
    assert.equal(result.status, 0, result.stderr + result.stdout);
    assert.match(result.stdout, /MINIPI_PUBLIC_OBSERVER:ok/);
    assert.deepEqual(inventory(installed), before, "global package bytes unchanged");
  } finally { fs.rmSync(temp, { recursive: true, force: true }); }
});
