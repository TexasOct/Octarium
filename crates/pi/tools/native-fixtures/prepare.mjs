// Safe authoring step: inventories bytes and writes configs; never starts Pi.
import { writeFileSync, mkdirSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { inventory } from "./closure.mjs";
const output=resolve(process.argv[2]); mkdirSync(output,{recursive:true});
const pins=inventory();
assert.equal(pins.missing.filter(item=>!item.optional).length,0,"incomplete required closure");
const pinsPath=join(output,"closure-candidate.json");
writeFileSync(pinsPath,JSON.stringify(pins,null,2),{flag:"wx"});
const producer=pins.packages.find(p=>p.root===pins.producerRoot);
const sdk=pins.packages.filter(p=>p!==producer).flatMap(p=>p.sources.map(s=>s.path));
for(const scenario of ["wire","control","outlive"]) {
  const config={ fixture:join(dirname(fileURLToPath(import.meta.url)),"harness.mjs"),
    // pinsPath also binds the helper/bridge/liveness source inventory; the
    // harness checks all those hashes before starting any SUT process.
    producer:[...producer.sources.map(s=>s.path),pinsPath], sdk,inventory:pinsPath,
    helpers:pins.harnessSources.map(source=>source.path),app:pins.appSources.map(source=>source.path),
    args:[scenario,"--execute-reviewed",pinsPath] };
  writeFileSync(join(output,`${scenario}.config.json`),JSON.stringify(config,null,2),{flag:"wx"});
}
console.log(JSON.stringify({output,packages:pins.packages.length,missingOptional:pins.missing,scenarios:["wire","control","outlive"]}));
