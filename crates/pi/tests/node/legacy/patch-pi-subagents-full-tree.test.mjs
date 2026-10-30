import test from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { homedir } from 'node:os';
import { registerHostSdk } from '../../support/host-pi-sdk.mjs';
const root = process.env.PI_SUBAGENTS_ROOT ?? `${homedir()}/.pi/agent/npm/node_modules/pi-subagents`;
const { projectAsyncStatusSnapshot: project } = await import(pathToFileURL(`${root}/bundle/chunk-NNLASTQE.js`));
const jobs = n => Array.from({length:n}, (_,i)=>({asyncId:`run-${i}`, status:'running', agents:['agent'], steps:[]}));
const flatten = snapshot => { const nodes=[...snapshot.runs], ids=[]; while(nodes.length){const n=nodes.pop();ids.push(n.id); nodes.push(...n.children??[]);} return ids.sort(); };
test('actual bundle preserves full identity beyond bounded projection',()=>{
 const input=jobs(25); input[0].steps=Array.from({length:1100},(_,i)=>({workflowKey:`step-${i}`,agent:'a'.repeat(160),status:'running'}));
 let child={id:'deep-8',state:'running'}; for(let i=7;i>=0;i--)child={id:`deep-${i}`,state:'running',children:[child]}; input[1].nestedChildren=[child];
 const full=project(input,{projection:'full'}); assert.equal(full.projection,'full');
 assert.deepEqual(flatten(full),[...input.map(j=>j.asyncId),...input[0].steps.map(s=>s.workflowKey),...Array.from({length:9},(_,i)=>`deep-${i}`)].sort());
 assert.deepEqual(full.omitted,{runs:0,children:0,byteLimitExceeded:false}); assert.ok(Buffer.byteLength(JSON.stringify(full))>32768);
 assert.ok(project(input).runs.length<=20);
});
test('full overflow rejects rather than truncates',()=>{
 let child={id:'bottom',state:'running'};for(let i=0;i<49;i++)child={id:`d${i}`,state:'running',children:[child]};
 const input=jobs(1);input[0].nestedChildren=[child];assert.throws(()=>project(input,{projection:'full'}),/depth/);
 assert.throws(()=>project(jobs(100001),{projection:'full'}),/node/);
 const wide=jobs(1);wide[0].steps=Array.from({length:30000},(_,i)=>({workflowKey:`s${i}`,agent:'x'.repeat(160),status:'running'}));assert.throws(()=>project(wide,{projection:'full'}),/byte/);
 assert.throws(()=>project([],{projection:'invalid'}),/projection/);
});

test('actual bundled RPC renderer keeps terminal defaults and emits explicit projection errors',async()=>{
 const hooks=registerHostSdk();
 const {renderWidget}=await import(pathToFileURL(`${root}/bundle/chunk-2ZSNH26H.js`));
 const widgets=[];const ctx={mode:'rpc',hasUI:true,ui:{setWidget:(_key,lines)=>widgets.push(lines)}};
 const saved=process.env.MINIPI_SUBAGENTS_FULL_TREE;
 try {
  delete process.env.MINIPI_SUBAGENTS_FULL_TREE;renderWidget(ctx,jobs(25));assert.equal(JSON.parse(widgets.at(-1)[0].split('PI_SUBAGENT_ASYNC_JSON:')[1]).runs.length,20);
  process.env.MINIPI_SUBAGENTS_FULL_TREE='1';renderWidget(ctx,jobs(25));assert.equal(JSON.parse(widgets.at(-1)[0].split('PI_SUBAGENT_ASYNC_JSON:')[1]).runs.length,25);
  renderWidget(ctx,jobs(100001));assert.match(widgets.at(-1)[0],/projectionError/);
 } finally {hooks.deregister();if(saved===undefined)delete process.env.MINIPI_SUBAGENTS_FULL_TREE;else process.env.MINIPI_SUBAGENTS_FULL_TREE=saved;}
});

test('patch transaction is repeatable, restores all backups, and refuses unknown versions/hashes',async()=>{
 const {mkdtempSync,mkdirSync,readFileSync,writeFileSync,rmSync}=await import('node:fs');
 const {tmpdir}=await import('node:os');const {dirname,join}=await import('node:path');const {spawnSync}=await import('node:child_process');
 const temp=mkdtempSync(join(tmpdir(),'minipi-patch-'));
 const manifest=JSON.parse(readFileSync(new URL('../../../../../scripts/pi-subagents-full-tree.patch.json',import.meta.url),'utf8'));
 const run=(...args)=>spawnSync(process.execPath,[fileURLToPath(new URL('../../../../../scripts/patch-pi-subagents-full-tree.mjs',import.meta.url)),temp,...args],{encoding:'utf8'});
 try {
  writeFileSync(join(temp,'package.json'),JSON.stringify({version:'0.81.0'}));
  for(const entry of manifest){const file=join(temp,entry.path);mkdirSync(dirname(file),{recursive:true});writeFileSync(file,readFileSync(`${root}/.minipi-full-tree-backup/${entry.path}`));}
  assert.equal(run().status,0);assert.match(run().stdout,/0 files changed/);
  const backup=join(temp,'.minipi-full-tree-backup',manifest[0].path), original=readFileSync(backup);
  rmSync(backup);assert.match(run().stderr,/Missing or invalid original backup/);writeFileSync(backup,'corrupt');assert.match(run().stderr,/Missing or invalid original backup/);writeFileSync(backup,original);
  assert.match(run().stdout,/0 files changed/);assert.equal(run('--restore').status,0);assert.match(run('--restore').stdout,/0 files changed/);
  writeFileSync(join(temp,'package.json'),JSON.stringify({version:'0.82.0'}));assert.notEqual(run().status,0);
  writeFileSync(join(temp,'package.json'),JSON.stringify({version:'0.81.0'}));writeFileSync(join(temp,manifest[0].path),'unknown');assert.match(run().stderr,/Unknown file hash/);
 }finally{rmSync(temp,{recursive:true,force:true});}
});

test('full retains more than 32 valid host rows and rejects malformed host facts',()=>{
 const input=jobs(1);input[0].hostSteps=Array.from({length:40},(_,i)=>({version:1,kind:'host-step',id:`host-${i}`,label:`Host ${i}`,monitorKind:'ci',state:'running',updatedAt:1}));
 assert.equal(project(input,{projection:'full'}).runs[0].children.length,40);
 assert.ok(project(input).runs[0].children.length<=8);
 input[0].hostSteps.push({id:'bad'});assert.throws(()=>project(input,{projection:'full'}));
});

test('RPC advertises fullTree, validates projection, and forwards options through both status branches',async()=>{
 const hooks=registerHostSdk();
 try {
 const {registerSubagentRpcBridge}=await import(pathToFileURL(`${root}/src/extension/rpc.js`));
 let handler,reply,executed=0;
 const sessionId='session';const input=jobs(25).map(job=>({...job,sessionId}));
 const state={currentSessionId:sessionId,statusProjectionSessionId:sessionId,foregroundControls:new Map(),asyncJobs:new Map(input.map(job=>[job.asyncId,job]))};
 const registration=registerSubagentRpcBridge({events:{on:(_event,fn)=>{handler=fn;return()=>{};},emit:(_event,data)=>{reply=data;}},state,getContext:()=>({sessionManager:{getSessionId:()=>sessionId,getSessionFile:()=>null}}),execute:async(_id,params)=>{executed++;assert.equal(params.projection,undefined);return {content:[]};}});
 const query=async(method,params)=>{await handler({version:1,requestId:'test',method,params});return reply;};
 assert.equal((await query('ping')).data.capabilities.asyncStatusSnapshot.fullTree,1);
 for(const targeted of [false,true]) {const result=await query('status',{projection:'full',...(targeted?{id:'run-0'}:{})});assert.equal(result.success,true,JSON.stringify(result));assert.equal(result.data.asyncSnapshot.runs.length,25);assert.equal(result.data.asyncSnapshot.projection,'full');}
 assert.equal(executed,1);
 assert.equal((await query('status',{projection:'bad'})).success,false);
 assert.equal((await query('status')).data.asyncSnapshot.runs.length,20);
 registration.dispose();
 }finally{hooks.deregister();}
});

for (const modulePath of ['src/runs/shared/nested-events.js','bundle/chunk-VJHOELQP.js']) {
 test(`actual ingestion retains full nested facts: ${modulePath}`, async()=>{
  const api=await import(pathToFileURL(`${root}/${modulePath}`));
  const saved=process.env.MINIPI_SUBAGENTS_FULL_TREE;
  const route=api.createNestedRoute(`test-${Date.now()}-${Math.random().toString(16).slice(2)}`);
  const child=(id)=>({id,parentRunId:route.rootRunId,state:'running',path:[],depth:0});
  try {
   process.env.MINIPI_SUBAGENTS_FULL_TREE='1';
   let deep=child('deep-8');for(let i=7;i>=0;i--)deep={...child(`deep-${i}`),children:[deep]};
   const first={...child('first'),depth:8,path:Array.from({length:9},(_,i)=>({runId:`path-${i}`,agent:'path-agent'})),steps:Array.from({length:20},(_,i)=>({agent:`a${i}`,status:'running'})),children:[deep]};
   api.writeNestedEvent(route,{type:'subagent.nested.updated',ts:1,parentRunId:route.rootRunId,child:first});
   for(let i=0;i<25;i++)api.writeNestedEvent(route,{type:'subagent.nested.updated',ts:i+2,parentRunId:route.rootRunId,child:child(`sibling-${i}`)});
   api.writeNestedEvent(route,{type:'subagent.nested.updated',ts:30,parentRunId:route.rootRunId,child:{...first,children:[child('merged')]}});
   const job=jobs(1)[0];job.asyncId=route.rootRunId;job.nestedRoute=route;api.updateAsyncJobNestedProjection(job);
   assert.equal(job.nestedChildren.length,26);assert.equal(job.nestedChildren[0].steps.length,20);
   const ids=flatten(project([job],{projection:'full'}));assert.ok(ids.includes('deep-8'));assert.ok(ids.includes('merged'));
   api.updateAsyncJobNestedProjection(job);assert.ok(flatten(project([job],{projection:'full'})).includes('deep-8'));
   const fs=await import('node:fs');
   fs.writeFileSync(`${route.eventSink}/overflow.json`,'x'.repeat(4*1024*1024+1));assert.throws(()=>api.updateAsyncJobNestedProjection(job),/byte/);fs.unlinkSync(`${route.eventSink}/overflow.json`);
   fs.writeFileSync(`${route.eventSink}/partial.json`,'{}\npartial');assert.throws(()=>api.updateAsyncJobNestedProjection(job),/partial/);fs.unlinkSync(`${route.eventSink}/partial.json`);
   assert.throws(()=>api.sanitizeSummary({...child('wide'),children:Array.from({length:100001},(_,i)=>child(`n${i}`))}),/byte|node/);
   const {writeFileSync}=await import('node:fs');
   writeFileSync(`${route.eventSink}/bad.json`,JSON.stringify({type:'subagent.nested.updated',ts:99,rootRunId:route.rootRunId,capabilityToken:route.capabilityToken,parentRunId:route.rootRunId,child:child('legacy')}));
   assert.throws(()=>api.updateAsyncJobNestedProjection(job),/predates/);assert.throws(()=>project([job],{projection:'full'}),/incomplete/);
   const {unlinkSync}=await import('node:fs');unlinkSync(`${route.eventSink}/bad.json`);api.updateAsyncJobNestedProjection(job);assert.ok(project([job],{projection:'full'}));
   const registryPath=`${(await import('node:path')).dirname(route.eventSink)}/registry.json`;
   const large={...child('large'),steps:Array.from({length:80},(_,i)=>({agent:`large-${i}`,status:'running',error:'e'.repeat(1024)}))};
   api.writeNestedEvent(route,{type:'subagent.nested.updated',ts:101,parentRunId:route.rootRunId,child:large});api.updateAsyncJobNestedProjection(job);assert.equal(job.nestedChildren.find(n=>n.id==='large').steps.length,80);
   assert.equal(job.nestedChildren[0].path.length,9);assert.equal(job.nestedChildren[0].depth,8);
   assert.equal(api.nestedSummaryFromAsyncStatus({runId:'status',state:'running',steps:first.steps},'/tmp/status',{id:'status',parentRunId:route.rootRunId,depth:0,ts:1}).steps.length,20);
   const sourceProject=(await import(pathToFileURL(`${root}/src/runs/shared/async-status-projection.js`))).projectAsyncStatusSnapshot;assert.deepEqual(flatten(sourceProject([job],{projection:'full'})),flatten(project([job],{projection:'full'})));
   const fullRegistry=fs.readFileSync(registryPath,'utf8');const legacyRegistry=JSON.parse(fullRegistry);delete legacyRegistry.projection;fs.writeFileSync(registryPath,JSON.stringify(legacyRegistry));
   assert.throws(()=>api.updateAsyncJobNestedProjection(job),/registry predates/);assert.throws(()=>project([job],{projection:'full'}),/incomplete/);fs.writeFileSync(registryPath,fullRegistry);api.updateAsyncJobNestedProjection(job);
   assert.throws(()=>api.sanitizeSummary({parentRunId:route.rootRunId}),/identity/);
   assert.throws(()=>api.sanitizeSummary({...child('too-deep'),children:[(()=>{let n=child('bottom');for(let i=0;i<50;i++)n={...child(`d${i}`),children:[n]};return n;})()]}),/depth/);
   assert.throws(()=>api.writeNestedEvent(route,{type:'subagent.nested.updated',ts:102,parentRunId:route.rootRunId,child:{...child('oversize'),error:'x'.repeat(4*1024*1024)}}),/byte|validation/);
   assert.throws(()=>api.updateAsyncJobNestedProjection(job),/writer rejected/);assert.throws(()=>project([job],{projection:'full'}),/incomplete/);
   delete process.env.MINIPI_SUBAGENTS_FULL_TREE;assert.equal(api.sanitizeSummary(first).steps.length,12);
  }finally{const {rmSync}=await import('node:fs');const {dirname}=await import('node:path');rmSync(dirname(route.eventSink),{recursive:true,force:true});if(saved===undefined)delete process.env.MINIPI_SUBAGENTS_FULL_TREE;else process.env.MINIPI_SUBAGENTS_FULL_TREE=saved;}
 });
}

test('canonical history source and actual bundle preserve original records and expose omissions', async () => {
 const {mkdtempSync,writeFileSync,rmSync,symlinkSync,realpathSync}=await import('node:fs');
 const {tmpdir}=await import('node:os'); const {join}=await import('node:path');
 const directory=mkdtempSync(join(tmpdir(),'minipi-child-history-'));
 try {
  for(const module of ['src/runs/background/fleet-view.js','bundle/chunk-KSWQVGDW.js']) {
   const {readSessionHistoryTail:read}=await import(pathToFileURL(`${root}/${module}`));
   const file=join(directory,'child.jsonl');
   const entries=[{type:'session',id:'session'}, {type:'message',id:'u',parentId:null,message:{role:'user',content:[{type:'text',text:'**task**'},{type:'image',mimeType:'image/png',data:'AAAA'}]}}, {type:'message',id:'a',parentId:'u',message:{role:'assistant',content:[{type:'thinking',thinking:'why'},{type:'toolCall',id:'call',name:'read',arguments:{path:'x'}}]}}, {type:'message',id:'t',parentId:'a',message:{role:'toolResult',toolCallId:'call',details:{kept:true},isError:true,content:[{type:'text',text:'error'}]}}];
   writeFileSync(file,entries.map(e=>JSON.stringify(e)).join('\n')+'\n');
   const result=read(file,200,[directory]); assert.equal(result.sessionId,'session');assert.equal(result.sessionFile,realpathSync(file));assert.equal(result.leafId,'t');assert.deepEqual(result.entries,entries.slice(1));assert.equal(result.truncated.earlier,false);
   const tail=read(file,1,[directory]);assert.deepEqual(tail.entries,[entries.at(-1)]);assert.equal(tail.truncated.earlier,true);
   writeFileSync(file,'{bad}\n'+JSON.stringify({type:'message',id:'large',parentId:null,message:{role:'assistant',content:'x'.repeat(50000)}})+'\n{"partial":');
   const omitted=read(file,200,[directory]);assert.equal(omitted.truncated.malformedRecords,1);assert.equal(omitted.truncated.partialRecords,1);assert.equal(omitted.truncated.oversizedRecords,1);assert.deepEqual(omitted.entries,[]);
   assert.match(read(file,20,[]).error,/trusted/);
   const link=join(directory,`link-${module.includes('bundle')}.jsonl`);symlinkSync(file,link);assert.match(read(link,20,[directory]).error,/symlink/);
   writeFileSync(file,JSON.stringify(entries[0])+'\n'+('x'.repeat(300000))+'\n'+JSON.stringify(entries[1])+'\n');
   const scanned=read(file,200,[directory]);assert.equal(scanned.truncated.earlier,true);assert.equal(scanned.truncated.partialRecords,1);assert.deepEqual(scanned.entries,[entries[1]]);
  }
 } finally {rmSync(directory,{recursive:true,force:true});}
});

test('source and shipped inspections carry bounded canonical history without reconciliation', async () => {
 const hooks=registerHostSdk();

 const {mkdtempSync,mkdirSync,writeFileSync,readFileSync,readdirSync,rmSync}=await import('node:fs');
 const {tmpdir}=await import('node:os');const {join}=await import('node:path');
 const dir=mkdtempSync(join(tmpdir(),'minipi-child-inspect-'));
 try {
  const asyncRoot=join(dir,'async'),resultsDir=join(dir,'results'),runDir=join(asyncRoot,'run');mkdirSync(runDir,{recursive:true});mkdirSync(resultsDir);
  const sessionFile=join(dir,'child.jsonl');const original=Array.from({length:120},(_,i)=>({type:'message',id:`entry-${i}`,parentId:i?`entry-${i-1}`:null,message:{role:i%2?'assistant':'user',content:[{type:'text',text:'x'.repeat(1800)},{type:'thinking',thinking:'unaltered'}]}}));
  writeFileSync(sessionFile,JSON.stringify({type:'session',id:'child-session'})+'\n'+original.map(e=>JSON.stringify(e)).join('\n')+'\n');
  const status={runId:'run',sessionId:'owner',mode:'single',state:'running',sessionRoot:dir,sessionFile,steps:[{agent:'same-name',sessionFile}],pid:99999999};writeFileSync(join(runDir,'status.json'),JSON.stringify(status));
  for(const module of ['src/runs/background/inspect-rpc.js','bundle/chunk-V3BIUPLU.js']) {
   const {buildInspectReply}=await import(pathToFileURL(`${root}/${module}`));
   const before=readFileSync(join(runDir,'status.json'),'utf8');let killed=0;
   const reply=buildInspectReply({requestId:'exact',asyncId:'run',lines:200},{asyncDirRoot:asyncRoot,resultsDir,state:{currentSessionId:'owner',trustedSessionRoots:[dir]},kill:()=>{killed++;return false;}});
   assert.equal(reply.error,undefined);assert.equal(reply.history.sessionId,'child-session');assert.equal(reply.history.sessionFile,(await import('node:fs')).realpathSync(sessionFile));assert.equal(reply.history.leafId,'entry-119');assert.ok(reply.history.truncated.earlier);assert.ok(reply.history.entries.length>0);assert.ok(Buffer.byteLength(JSON.stringify(reply))<=60*1024);
   for(const entry of reply.history.entries)assert.deepEqual(entry,original[Number(entry.id.split('-')[1])]);
   assert.equal(killed,0);assert.equal(readFileSync(join(runDir,'status.json'),'utf8'),before);assert.deepEqual(readdirSync(resultsDir),[]);
   const foreign=buildInspectReply({requestId:'foreign',asyncId:'run'},{asyncDirRoot:asyncRoot,resultsDir,state:{currentSessionId:'other'}});assert.equal(foreign.error.code,'foreign_session');assert.equal(foreign.history,undefined);
  }
 } finally {hooks.deregister();rmSync(dir,{recursive:true,force:true});}
});

for (const module of ['src/runs/background/fleet-view.js','bundle/chunk-KSWQVGDW.js']) {
 test(`active ancestry excludes abandoned tool calls: ${module}`,async()=>{
  const {mkdtempSync,writeFileSync,rmSync}=await import('node:fs');const {tmpdir}=await import('node:os');
  const dir=mkdtempSync(`${tmpdir()}/ancestry-`);
  try {
   const {readSessionHistoryTail:read}=await import(pathToFileURL(`${root}/${module}`));
   const entries=[{type:'message',id:'u',parentId:null,message:{role:'user',content:'task'}},{type:'message',id:'a',parentId:'u',message:{role:'assistant',content:[{type:'toolCall',id:'wrong',name:'read',arguments:{}}]}},{type:'message',id:'b',parentId:'u',message:{role:'toolResult',toolCallId:'wrong',content:'replacement'}}];
   const file=`${dir}/session.jsonl`;const write=values=>writeFileSync(file,[{type:'session',id:'session'},...values].map(JSON.stringify).join('\n')+'\n');
   write(entries);const result=read(file,200,[dir]);assert.deepEqual(result.entries,[entries[0],entries[2]]);assert.equal(result.truncated.earlier,false);
   const hooks=registerHostSdk();
   try {
    const {SessionManager}=await import('@earendil-works/pi-coding-agent');
    const manager=SessionManager.inMemory();manager.fileEntries=[{type:'session',id:'session'},...entries];manager._buildIndex();
    assert.equal(result.leafId,manager.getLeafId());assert.deepEqual(result.entries,manager.getBranch());
   } finally {hooks.deregister();}

   const meta={type:'branch_summary',id:'summary',parentId:'b',summary:'branch'};const custom={type:'custom',id:'custom',parentId:'summary',customType:'test',data:{raw:true}};
   write([...entries,meta,custom]);assert.deepEqual(read(file,200,[dir]).entries,[entries[0],entries[2],meta,custom]);
   assert.deepEqual(read(file,2,[dir]).entries,[meta,custom]);
   write([...entries,{type:'message',id:'big',parentId:'b',message:{role:'assistant',content:'x'.repeat(50000)}}]);assert.deepEqual(read(file,200,[dir]).entries,[]);assert.match(read(file,200,[dir]).error,/leaf/i);
   write([...entries,{...entries[2]}]);assert.match(read(file,200,[dir]).error,/duplicate/i);
   write([{type:'custom',id:'c',parentId:'d'},{type:'custom',id:'d',parentId:'c'}]);assert.match(read(file,200,[dir]).error,/cycle/i);
   write([{type:'custom',id:'suffix',parentId:'missing'}]);assert.equal(read(file,200,[dir]).truncated.earlier,true);
   write(entries);writeFileSync(file,'{"unfinished":',{flag:'a'});assert.deepEqual(read(file,200,[dir]).entries,[]);
  }finally{rmSync(dir,{recursive:true,force:true});}
 });
}
