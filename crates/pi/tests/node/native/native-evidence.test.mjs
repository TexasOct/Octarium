// These are synthetic verifier unit tests, never native execution evidence.
import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync, readFileSync, rmSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { binding, capture, verifyEvidence } from "../../../tools/native-fixtures/native-evidence.mjs";

test("non-native verifier fixture binds capture, trace and all four sources; rejects tampering", () => {
  const dir = mkdtempSync(join(tmpdir(), "minipi-evidence-validator-"));
  try {
    const path = join(dir, "synthetic.json");
    const source = join(dir, "synthetic-source");
    const trace = join(dir, "synthetic.trace");
    writeFileSync(path, "{}"); writeFileSync(source, "unit test only"); writeFileSync(trace, "unit test trace");
    const manifest = { version: 1, scenario: "wire", capture: binding(path), trace: binding(trace),
      sources: { producer: [binding(source)], sdk: [binding(source)], fixture: [binding(source)],
        bridge: [binding(fileURLToPath(new URL("../../../assets/subagents_bridge.mjs", import.meta.url)))] },
      execution: { exitCode: 0, signal: null, runtime: process.version } };
    const save = value => writeFileSync(`${path}.provenance.json`, JSON.stringify(value));
    save(manifest); assert.equal(verifyEvidence(path, "wire").scenario, "wire");
    assert.throws(() => verifyEvidence(path, "outlive"));
    for (const role of ["producer", "sdk", "fixture", "bridge"]) {
      const bad = structuredClone(manifest); bad.sources[role] = []; save(bad);
      assert.throws(() => verifyEvidence(path, "wire"), /missing/);
    }
    save({ ...manifest, execution: { ...manifest.execution, exitCode: 1 } });
    assert.throws(() => verifyEvidence(path, "wire"));
    save({...manifest,cleanup:{errors:[],live:[],unknown:["unverified identity"]}});
    assert.throws(()=>verifyEvidence(path,"wire"),/unresolved cleanup identity/);
    save(manifest);
    for (const file of [source, trace, path]) {
      const original = readFileSync(file); writeFileSync(file, "tampered");
      assert.throws(() => verifyEvidence(path, "wire"), /changed bytes/);
      writeFileSync(file, original);
    }
    const nested=join(dir,"inventory-only-app"),inventory=join(dir,"inventory.json");
    writeFileSync(nested,"actual liveness helper bytes");
    writeFileSync(inventory,JSON.stringify({packages:[],harnessSources:[],appSources:[binding(nested)]}));
    save({...manifest,inventory:binding(inventory)});verifyEvidence(path,"wire");
    writeFileSync(nested,"changed independently of inventory JSON");
    assert.throws(()=>verifyEvidence(path,"wire"),/changed bytes/);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test("non-native runner fixture isolates HOME, preserves failure and detects source replacement", async () => {
  const dir = mkdtempSync(join(tmpdir(), "minipi-capture-runner-"));
  try {
    const fixture = join(dir, "synthetic.mjs");
    const source = join(dir, "source");
    writeFileSync(source, "synthetic source");
    const config = { producer: [source], sdk: [source], fixture };
    writeFileSync(fixture, `import { writeFileSync } from "node:fs";
      import assert from "node:assert/strict";
      assert.equal(process.env.HOME, process.cwd());
      assert.equal(process.env.ANTHROPIC_API_KEY, undefined);
      writeFileSync(process.argv[2], "{}");
      writeFileSync(process.argv[3], "synthetic trace; not native");`);
    const output = join(dir, "synthetic.json");
    await capture(config, output, "control");
    assert.equal(verifyEvidence(output, "control").scenario, "control");
    writeFileSync(fixture, 'process.exit(23);');
    const failed = join(dir, "failed.json");
    await assert.rejects(() => capture(config, failed, "control"), /fixture failed/);
    assert.equal(JSON.parse(readFileSync(`${failed}.execution.json`)).status, 23);
    assert.equal(existsSync(`${failed}.provenance.json`), false);
    writeFileSync(fixture, `import { writeFileSync } from "node:fs";
      import { readFileSync } from "node:fs";
      const pins = JSON.parse(readFileSync(process.env.MINIPI_NATIVE_CAPTURE_CONFIG_PATH));
      writeFileSync(pins.producer[0].path, "changed while running");
      writeFileSync(process.argv[2], "{}"); writeFileSync(process.argv[3], "trace");`);
    const replaced = join(dir, "replaced.json");
    await assert.rejects(() => capture(config, replaced, "wire"), /changed bytes/);
    assert.equal(existsSync(`${replaced}.provenance.json`), false);
  } finally { console.log(`preserved synthetic capture attempts: ${dir}`); }
});

test("non-native large source transfer stays in a private file and final verifier rehashes helpers/app",async()=>{
  const dir=mkdtempSync(join(tmpdir(),"minipi-large-transfer-"));
  const fixture=join(dir,"fixture.mjs"),source=join(dir,"source"),helper=join(dir,"helper"),app=join(dir,"app");
  writeFileSync(source,"package source");writeFileSync(helper,"helper");writeFileSync(app,"liveness");
  writeFileSync(fixture,`import {readFileSync,writeFileSync,statSync} from "node:fs";
    import assert from "node:assert/strict";
    assert.equal(process.env.MINIPI_NATIVE_CAPTURE_CONFIG,undefined);
    assert.ok(process.env.MINIPI_NATIVE_CAPTURE_CONFIG_PATH.length<1024);
    assert.ok(statSync(process.env.MINIPI_NATIVE_CAPTURE_CONFIG_PATH).size>3880257);
    assert.equal(statSync(process.env.MINIPI_NATIVE_CAPTURE_CONFIG_PATH).mode & 0o777,0o600);
    writeFileSync(process.argv[2],"{}");writeFileSync(process.argv[3],"synthetic large-config trace");`);
  const output=join(dir,"synthetic.json");
  await capture({fixture,producer:[source],sdk:Array(30000).fill(source),helpers:[helper],app:[app]},output,"wire");
  writeFileSync(helper,"changed helper");assert.throws(()=>verifyEvidence(output,"wire"),/changed bytes/);
  writeFileSync(helper,"helper");writeFileSync(app,"changed liveness");assert.throws(()=>verifyEvidence(output,"wire"),/changed bytes/);
  console.log(`preserved synthetic large-config attempt: ${dir}`);
});

test("non-native failure preserves primary plus helper/app mutations and cleans a detached TERM-resistant child",async()=>{
  const dir=mkdtempSync(join(tmpdir(),"minipi-failed-tree-")),fixture=join(dir,"fixture.mjs"),helper=join(dir,"helper"),app=join(dir,"app");
  writeFileSync(helper,"helper");writeFileSync(app,"app");
  writeFileSync(fixture,`import {spawn} from "node:child_process";import {writeFileSync,readFileSync} from "node:fs";
    const pins=JSON.parse(readFileSync(process.env.MINIPI_NATIVE_CAPTURE_CONFIG_PATH));
    const child=spawn(process.execPath,["-e",'process.on("SIGTERM",()=>{});console.log("ready");setInterval(()=>{},1000)'],{detached:true,stdio:["ignore","pipe","ignore"]});
    child.stdout.once("data",()=>{writeFileSync(pins.fixture[1].path,"helper changed");writeFileSync(pins.app[0].path,"app changed");process.exit(23);});`);
  const output=join(dir,"failed.json");
  await assert.rejects(()=>capture({fixture,producer:[helper],sdk:[app],helpers:[helper],app:[app]},output,"outlive"),/fixture failed/);
  const receipt=JSON.parse(readFileSync(`${output}.execution.json`));
  assert.match(receipt.primary,/fixture failed/);assert.ok(receipt.sourceErrors.length>=2);
  assert.deepEqual(receipt.cleanup.errors,[]);assert.deepEqual(receipt.cleanup.live,[]);
  assert.ok(receipt.cleanup.actions.some(action=>action.signal==="SIGKILL"));
  console.log(`preserved synthetic failed tree: ${dir}`);
});

test("non-native outer timeout independently cleans a wedged fixture under the original fixed budget",async()=>{
  const dir=mkdtempSync(join(tmpdir(),"minipi-timeout-tree-")),fixture=join(dir,"fixture.mjs");
  writeFileSync(fixture,`process.on("SIGTERM",()=>{});Atomics.wait(new Int32Array(new SharedArrayBuffer(4)),0,0);`);
  const output=join(dir,"timedout.json"),start=Date.now();
  await assert.rejects(()=>capture({fixture,producer:[fixture],sdk:[fixture]},output,"wire"),/scenario deadline/);
  const receipt=JSON.parse(readFileSync(`${output}.execution.json`));
  assert.match(receipt.primary,/scenario deadline/);assert.deepEqual(receipt.cleanup.errors,[]);assert.deepEqual(receipt.cleanup.live,[]);
  assert.ok(receipt.cleanup.actions.some(action=>action.signal==="SIGKILL"));assert.ok(Date.now()-start<30000);
  console.log(`preserved synthetic timeout: ${dir}`);
});

test("non-native failed initial source check records cleanup and a second source check without starting a fixture",async()=>{
  const dir=mkdtempSync(join(tmpdir(),"minipi-failed-source-")),fixture=join(dir,"fixture.mjs"),app=join(dir,"app"),inventory=join(dir,"inventory.json");
  writeFileSync(fixture,'throw new Error("must never start");');writeFileSync(app,"original");
  writeFileSync(inventory,JSON.stringify({packages:[],harnessSources:[],appSources:[binding(app)]}));
  writeFileSync(app,"changed before startup");
  const output=join(dir,"failed.json");
  await assert.rejects(()=>capture({fixture,producer:[fixture],sdk:[fixture],inventory},output,"wire"),/changed bytes/);
  const receipt=JSON.parse(readFileSync(`${output}.execution.json`));
  assert.match(receipt.primary,/changed bytes/);assert.ok(receipt.sourceErrors.some(error=>error.includes("changed bytes")));
  assert.equal(receipt.status,undefined);assert.deepEqual(receipt.cleanup.actions,[]);assert.deepEqual(receipt.cleanup.errors,[]);
  console.log(`preserved synthetic failed source-check: ${dir}`);
});
