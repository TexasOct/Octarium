// Capture plumbing only. Hash binding does not certify that a fixture performed
// native execution: the fixture and its execution trace still require review.
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync, realpathSync, mkdtempSync, existsSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { cleanup, probe, recordProcess, holdChild } from "./native-fixtures/ownership.mjs";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const scenarios = new Set(["wire", "control", "outlive"]);
const bridgePath = fileURLToPath(new URL("./subagents_bridge.ts", import.meta.url));
export function binding(path) {
  const canonical = realpathSync(path);
  const bytes = readFileSync(canonical);
  return { path: canonical, bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") };
}
function verifyBinding(record) {
  assert.equal(typeof record?.path, "string", "missing source/capture path");
  assert.deepEqual(binding(record.path), record, `changed bytes: ${record.path}`);
}
function verifyInventory(record) {
  verifyBinding(record);
  const inventory=JSON.parse(readFileSync(record.path));
  for(const source of [...inventory.packages.flatMap(pkg=>pkg.sources),...inventory.harnessSources,...inventory.appSources]) verifyBinding(source);
}
export function verifyEvidence(path, scenario) {
  assert.ok(scenarios.has(scenario), "unknown scenario");
  const manifest = JSON.parse(readFileSync(`${path}.provenance.json`, "utf8"));
  assert.equal(manifest.version, 1);
  assert.equal(manifest.scenario, scenario);
  assert.equal(manifest.execution.exitCode, 0);
  assert.equal(manifest.execution.signal, null);
  assert.equal(manifest.execution.runtime, process.version, "use the capture Node runtime");
  assert.equal(manifest.capture.path, realpathSync(path));
  verifyBinding(manifest.capture);
  for (const role of ["producer", "sdk", "bridge", "fixture"]) {
    assert.ok(manifest.sources[role]?.length > 0, `missing ${role} source binding`);
  }
  for(const records of Object.values(manifest.sources)) for(const record of records) verifyBinding(record);
  assert.deepEqual(manifest.sources.bridge, [binding(bridgePath)], "wrong app bridge source");
  if(manifest.inventory) verifyInventory(manifest.inventory);
  assert.deepEqual(manifest.cleanup?.errors ?? [], [], "cleanup errors");
  assert.deepEqual(manifest.cleanup?.live ?? [], [], "unknown/live owned processes");
  assert.deepEqual(manifest.cleanup?.unknown ?? [], [], "unresolved cleanup identity");
  verifyBinding(manifest.trace);
  assert.ok(manifest.trace.bytes > 0, "empty execution trace");
  return manifest;
}

// Input config lists exact audited producer/SDK source files, a scripted fixture,
// and arguments. The fixture writes the original evidence JSON to argv[2] and a
// trace to argv[3]. It must use isolated stores and no provider/network calls.
// The runner never invents frames, consumed messages, or liveness observations.
export async function capture(config, output, scenario) {
  assert.ok(scenarios.has(scenario), "unknown scenario");
  output = resolve(output);
  for (const suffix of ["", ".trace.jsonl", ".execution.json", ".provenance.json"]) {
    assert.equal(existsSync(`${output}${suffix}`), false, "use a fresh capture path; preserve previous receipts");
  }
  const deadline=Date.now()+30000;
  const cwd = realpathSync(mkdtempSync(join(tmpdir(), "minipi-native-capture-")));
  const directory=join(cwd,"processes"); mkdirSync(directory,{mode:0o700});
  const secret=randomBytes(32).toString("hex"), trace=`${output}.trace.jsonl`;
  let sources={},inventory,primary,result={},rootPid,cleanupResult,captureBinding,traceBinding;
  const sourceErrors=[];
  try {
    // Bind incrementally so even a failed initial source check is preserved.
    for(const [role,paths] of Object.entries({producer:config.producer,sdk:config.sdk,bridge:[bridgePath],fixture:[config.fixture,...(config.helpers??[])],app:config.app??[],runner:[fileURLToPath(import.meta.url),fileURLToPath(new URL("./native-fixtures/ownership.mjs",import.meta.url))]})) {
      sources[role]=[]; for(const path of paths) sources[role].push(binding(path));
    }
    assert.ok(sources.producer.length && sources.sdk.length,"source pins required");
    if(config.inventory) { inventory=binding(config.inventory); verifyInventory(inventory); }
    const transfer=join(cwd,"source-bindings.json");
    writeFileSync(transfer,JSON.stringify(sources),{flag:"wx",mode:0o600});
    const scenarioDeadline=Math.min(deadline-6000,Date.now()+20000);
    assert.ok(Date.now()<scenarioDeadline,"capture setup deadline");
    result=await new Promise(resolveResult=>{
      let stdout="",stderr="",timer,finished=false;
      const finish=value=>{ if(finished)return; finished=true;clearTimeout(timer);resolveResult({...value,stdout,stderr}); };
      const abort=()=>finish({error:"capture interrupted"});
      process.once("SIGTERM",abort); process.once("SIGINT",abort);
      const child=spawn(process.execPath,[sources.fixture[0].path,output,trace,...(config.args??[])],{
        cwd,env:{PATH:process.env.PATH,HOME:cwd,TMPDIR:cwd,TMP:cwd,TEMP:cwd,
          MINIPI_NATIVE_CAPTURE_CONFIG_PATH:transfer,MINIPI_OWNERSHIP_DIR:directory,MINIPI_OWNERSHIP_SECRET:secret,
          MINIPI_FIXTURE_ROOT:cwd,MINIPI_CAPTURE_DEADLINE:String(deadline),MINIPI_SCENARIO_DEADLINE:String(scenarioDeadline),
          NODE_OPTIONS:`--import=${fileURLToPath(new URL("./native-fixtures/lifecycle.mjs",import.meta.url))}`}});
      child.once("spawn",()=>{ rootPid=child.pid;try{const identity=probe(child.pid,deadline);if(identity){recordProcess(directory,secret,identity,{parentPid:process.pid,kind:"outer-launch"});holdChild(child,identity);}}catch(error){finish({error:error.message});} });
      child.on("error",error=>finish({error:error.message}));
      child.on("exit",(status,signal)=>finish({status,signal}));
      for(const [stream,key] of [[child.stdout,"stdout"],[child.stderr,"stderr"]]) stream.on("data",bytes=>{
        if(key==="stdout") stdout+=bytes;else stderr+=bytes;
        if(Buffer.byteLength(stdout)+Buffer.byteLength(stderr)>1024*1024)finish({error:"fixture output bound"});
      });
      timer=setTimeout(()=>finish({error:"fixture scenario deadline"}),Math.max(1,scenarioDeadline-Date.now()));
      child.once("close",()=>{process.removeListener("SIGTERM",abort);process.removeListener("SIGINT",abort);});
    });
    assert.ok(!result.error,result.error);
    assert.equal(result.status,0,"native fixture failed; see execution receipt");
    assert.equal(result.signal,null);
    captureBinding=binding(output);traceBinding=binding(trace);
    assert.ok(traceBinding.bytes>0,"empty execution trace");
  } catch(error) { primary=error.message; }
  finally {
    try {cleanupResult=await cleanup({directory,secret,rootPid,deadline,receipt:join(cwd,"cleanup.json")});}
    catch(error){cleanupResult={errors:[error.message],live:["unknown"],actions:[]};}
    for(const records of Object.values(sources)) for(const record of records) try{verifyBinding(record);}catch(error){sourceErrors.push(error.message);}
    if(inventory)try{verifyInventory(inventory);}catch(error){sourceErrors.push(error.message);}
    writeFileSync(`${output}.execution.json`,JSON.stringify({...result,primary,sourceErrors,cleanup:cleanupResult,runtimeRoot:cwd},null,2),{flag:"wx"});
  }
  assert.ok(!primary,primary);
  assert.deepEqual(cleanupResult.errors,[],"cleanup failed; see execution receipt");
  assert.deepEqual(cleanupResult.live,[],"owned SUT processes remain");
  assert.deepEqual(cleanupResult.unknown??[],[],"unresolved cleanup identity");
  assert.deepEqual(sourceErrors,[],`source checks failed: ${sourceErrors.join("; ")}`);
  assert.ok(Date.now()<=deadline,"original capture budget exceeded");
  const manifest = { version: 1, scenario, sources, inventory,cleanup:cleanupResult,capture:captureBinding,trace:traceBinding,
    execution: { runtime: process.version, exitCode: result.status, signal: result.signal } };
  writeFileSync(`${output}.provenance.json`, JSON.stringify(manifest, null, 2));
  try {const verified=verifyEvidence(output, scenario);assert.ok(Date.now()<=deadline,"original capture budget exceeded during final verification");return verified;}
  catch(error){writeFileSync(`${output}.final-error.json`,JSON.stringify({error:error.message}),{flag:"wx"});throw error;}
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [operation, path, scenario, output] = process.argv.slice(2);
  if (operation === "verify") verifyEvidence(path, scenario);
  else if (operation === "capture") await capture(JSON.parse(readFileSync(path, "utf8")), output, scenario);
  else throw new Error("usage: native_evidence.mjs verify RECEIPT SCENARIO | capture CONFIG SCENARIO OUTPUT");
}
