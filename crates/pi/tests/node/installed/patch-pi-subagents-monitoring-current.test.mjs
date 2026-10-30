import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs';
import { join, dirname } from 'node:path';
import { tmpdir, homedir } from 'node:os';
import { pathToFileURL } from 'node:url';
import { spawn, spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { install, hash } from '../../../assets/patch-pi-subagents-monitoring-current.mjs';
import { registerHostSdk } from '../../support/host-pi-sdk.mjs';

const installed = process.env.PI_SUBAGENTS_CURRENT_ROOT ?? join(homedir(), '.pi/agent/npm/node_modules/pi-subagents');
const manifest = JSON.parse(fs.readFileSync(new URL('../../../assets/pi-subagents-monitoring-current.patch.json', import.meta.url)));
const before = manifest.files.map(entry => hash(fs.readFileSync(join(installed, entry.path))));
const versionBefore = fs.readFileSync(join(installed,'package.json'),'utf8');
const temp = fs.mkdtempSync(join(tmpdir(), 'minipi-monitoring-current-test-')), root = join(temp,'package');
fs.cpSync(installed,root,{recursive:true,filter:path=>!path.slice(installed.length).startsWith('/node_modules')&&!path.slice(installed.length).includes('/.minipi-')});
fs.symlinkSync(dirname(installed),join(root,'node_modules'),'dir');
assert.equal(install(root),manifest.files.length);
const sdk=registerHostSdk();
after(()=>{
  sdk.deregister();
  assert.deepEqual(manifest.files.map(entry=>hash(fs.readFileSync(join(installed,entry.path)))),before,'installed current runtime untouched');
  assert.equal(fs.readFileSync(join(installed,'package.json'),'utf8'),versionBefore,'no downgrade or manifest mutation');
  fs.rmSync(temp,{recursive:true,force:true});
});
const load=path=>import(pathToFileURL(join(root,path)));
const api=await load('src/minipi-monitoring.js');
const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function wait(predicate){const deadline=Date.now()+5000;while(!predicate()){assert.ok(Date.now()<deadline,'current observer did not settle');await delay(5);}}
function fixture(){
  const owner=randomUUID(), listeners=new Map();
  const state={currentSessionId:owner,statusProjectionSessionId:owner,foregroundControls:new Map(),asyncJobs:new Map(),fleetJobs:new Map()};
  const ctx={cwd:temp,sessionManager:{getSessionId:()=>owner,getSessionFile:()=>null}};
  const options={state,getContext:()=>ctx,events:{
    on(name,fn){const set=listeners.get(name)??new Set();set.add(fn);listeners.set(name,set);return()=>{set.delete(fn);if(!set.size)listeners.delete(name);};},
    emit(name,value){for(const fn of [...listeners.get(name)??[]])fn(value);},
  }};
  const monitor=api.attachMonitoring(options);monitor.attach();
  api.monitoringCapabilities(ctx,'native-tree');
  const observe=()=>api.monitoringQuery({method:'observe'},options);
  const target=node=>({...node.identity,epoch:observe().epoch});
  const inspect=target=>api.monitoringQuery({method:'inspect',requestId:'exact',params:{target}},options);
  return{owner,options,monitor,listeners,observe,target,inspect};
}
function session(){
  const commits=new Map();
  return{sessionId:randomUUID(),sessionFile:undefined,messages:[],
    subscribe(fn){this.listener=fn;return()=>{this.listener=undefined;};},
    steer:async()=>{},followUp:async()=>{},dispose:async()=>{},abort:async()=>{},
    monitorCommit:message=>commits.get(message),
    emit(type,message){this.listener?.({type,message});if(type==='message_end'){this.messages.push(message);commits.set(message,{canonicalId:`record-${commits.size}`,committedThrough:`record-${commits.size}`});}},
  };
}

test('current observer validates all hashes, never changes version, and restores stock bytes',()=>{
  assert.equal(JSON.parse(fs.readFileSync(join(root,'package.json'))).version,'0.83.1');
  assert.equal(install(root),0);
  for(const entry of manifest.files){const result=spawnSync(process.execPath,['--check',join(root,entry.path)],{encoding:'utf8'});assert.equal(result.status,0,`${entry.path}: ${result.stderr}`);}
  const first=manifest.files[0], target=join(root,first.path), original=fs.readFileSync(target);
  fs.appendFileSync(target,'\n// unknown');assert.throws(()=>install(root),/hash/);fs.writeFileSync(target,original);
  const pkg=join(root,'package.json');fs.writeFileSync(pkg,'{"name":"pi-subagents","version":"0.81.0"}');assert.throws(()=>install(root),/no downgrade/);fs.writeFileSync(pkg,versionBefore);
  assert.equal(install(root,true),manifest.files.length);
  assert.deepEqual(manifest.files.map(entry=>hash(fs.readFileSync(join(root,entry.path)))),manifest.files.map(entry=>entry.sha256));
  assert.equal(fs.existsSync(join(root,'src/minipi-monitoring.js')),false);
  assert.equal(install(root),manifest.files.length);
});

for(const path of ['src/extension/rpc.js','bundle/chunk-5YIITCPD.js']){
 test(`current native RPC negotiates observation without replacing execution/status contracts: ${path}`,async()=>{
  if(path.startsWith('bundle/'))fs.appendFileSync(join(root,path),'\nexport { registerSubagentRpcBridge, handleInspectRpcArgs };\n');
  const {registerSubagentRpcBridge}=await load(path), f=fixture();
  const registration=registerSubagentRpcBridge({...f.options,execute:()=>{throw new Error('observation must not execute');}});registration.emitReady();
  const query=(method,params)=>new Promise(resolve=>{const requestId=randomUUID();const off=f.options.events.on(`subagents:rpc:v1:reply:${requestId}`,reply=>{off();resolve(reply);});f.options.events.emit('subagents:rpc:v1:request',{version:1,requestId,method,params});});
  try{
   const ping=await query('ping');assert.equal(ping.data.capabilities.eventMonitoring.inventory,'native-tree');assert.equal(ping.data.capabilities.runtimeAcknowledgedExtensions.version,1);
   const child=session(),capture=api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'current',label:'same'},child);
   capture.event({type:'message_update',message:{role:'assistant',content:[{type:'text',text:'long live '.repeat(3000)}]}});
   const observed=await query('observe');assert.equal(observed.data.inventoryMode,'native-tree-companion');
   const target=f.target(observed.data.roots[0]);assert.ok((await query('inspect',{target})).data.stream.messages[0].text.length>1000);
   assert.equal((await query('inspect',{target:{...target,epoch:'foreign'}})).success,false);
   const status=await query('status');assert.equal(status.success,true);assert.equal(status.data.asyncSnapshot.projection,undefined);assert.equal(status.data.asyncSnapshot.caps.maxRuns,20);
   capture.finish();
  }finally{registration.dispose();f.monitor.dispose();}
  assert.equal(f.listeners.size,0);
 });
}

for(const path of ['src/runs/foreground/execution.js','bundle/chunk-UUP372DR.js']){
 test(`current foreground subscribes before prompt, preserves identity and completion: ${path}`,async()=>{
  if(path.startsWith('bundle/'))fs.appendFileSync(join(root,path),'\nexport { runSync };\n');
  const {runSync}=await load(path),f=fixture(),child=session();let release,early;
  child.prompt=async()=>{const message={role:'assistant',content:[{type:'text',text:'current foreground'}],stopReason:'stop'};child.emit('message_start',message);child.emit('message_update',message);await new Promise(resolve=>{release=resolve;});child.emit('message_end',message);};
  const result=runSync(temp,[{name:'same',description:'',systemPrompt:'',tools:[]}],'same','task',{
    runId:randomUUID(),parentSessionId:f.owner,cwd:temp,context:'fresh',artifactConfig:{enabled:false},acceptance:{level:'none',reason:'scripted observer test'},childSessionFactory:{create:async()=>child},
  });
  void result.then(value=>{early=value;});
  try{
    await wait(()=>release||early);assert.ok(release,JSON.stringify(early));
    assert.equal(f.inspect(f.target(f.observe().roots[0])).stream.messages[0].text,'current foreground');
    release();const completed=await result;assert.equal(completed.exitCode,0,JSON.stringify(completed));assert.equal(f.observe().roots[0].state,'complete');assert.equal(child.listener,undefined);
  }finally{release?.();f.monitor.dispose();}
 });
 test(`current foreground publishes finalized failure rather than promise exit code: ${path}`, async () => {
  const {runSync}=await load(path),f=fixture(),child=session();
  child.prompt=async()=>child.emit('message_end',{role:'assistant',content:[],stopReason:'stop',usage:{input:0,output:0,cacheRead:0,cacheWrite:0,totalTokens:0,cost:{input:0,output:0,cacheRead:0,cacheWrite:0,total:0}}});
  try {
    const result=await runSync(temp,[{name:'same',description:'',systemPrompt:'',tools:[]}],'same','task',{
      runId:randomUUID(),parentSessionId:f.owner,cwd:temp,context:'fresh',artifactConfig:{enabled:false},
      acceptance:{level:'none',reason:'scripted observer test'},childSessionFactory:{create:async()=>child},
    });
    assert.equal(result.exitCode,1,JSON.stringify(result));
    const node=f.observe().roots[0],detail=f.inspect(f.target(node));
    assert.equal(node.state,'failed');
    assert.equal(detail.executionError,result.error);
    assert.ok(detail.executionError.length>0);
  } finally { f.monitor.dispose(); }
 });
}

for(const path of ['src/runs/shared/child-session.js','bundle/chunk-F5DBXJ2G.js']){
 test(`current commit adapter uses actual SDK entry identity: ${path}`,async()=>{
  const {SessionManager}=await import('@earendil-works/pi-coding-agent');
  const source=fs.readFileSync(join(root,path),'utf8'),start=source.indexOf('monitorCommit: (message) => {'),end=source.indexOf('subscribe: (listener)',start);
  const methods=new Function('session',`return ({${source.slice(start,end)}})`);
  const manager=SessionManager.inMemory(),message={role:'user',content:'same text'};
  const wrapper=methods({sessionManager:manager,model:{id:'actual-model',provider:'actual-provider'},thinkingLevel:'xhigh',getContextUsage:()=>({tokens:1234,contextWindow:100000})});
  assert.deepEqual(wrapper.monitorMetadata(),{model:'actual-model',provider:'actual-provider',thinking:'xhigh',contextTokens:1234,contextWindow:100000});
  const monitorCommit=wrapper.monitorCommit;
  assert.equal(monitorCommit(message),undefined);const id=manager.appendMessage(message);assert.deepEqual(monitorCommit(message),{canonicalId:id,committedThrough:id});assert.equal(monitorCommit({...message}),undefined);
  assert.equal(wrapper.monitorLeaf(),id);
 });
}

for(const path of ['src/runs/shared/async-status-projection.js','bundle/chunk-UYK5MZWE.js']){
 test(`native inventory retains stock caps and omitted counts with exact optional links: ${path}`,async()=>{
  const f=fixture(),child=session();api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'captured',label:'same',index:0},child);
  const jobs=Array.from({length:25},(_,index)=>({asyncId:index===0?'captured':`job-${index}`,sessionId:f.owner,status:'running',mode:'single',agents:['same'],steps:[{index:0,agent:'same',status:'running'}]}));
  const {projectAsyncStatusSnapshot:project}=await load(path);
  const {projectAsyncStatusSnapshot:stock}=await import(pathToFileURL(join(installed,path)));
  try{
    const actual=project(jobs,{generatedAt:1}), baseline=stock(jobs,{generatedAt:1});
    const copy=structuredClone(actual),strip=node=>{delete node.observationTarget;for(const child of node.children??[])strip(child);};copy.runs.forEach(strip);
    assert.deepEqual(copy,baseline,'native inventory and omissions are not replaced by bounded captures');
    assert.equal(actual.runs.length,20);assert.equal(actual.omitted.runs,5);
    const linked=actual.runs.find(node=>node.id==='captured');assert.ok(linked?.observationTarget||linked?.children?.[0]?.observationTarget);
    const wrapped=api.withInventoryCompanion(actual,f.owner);assert.ok(Buffer.byteLength(JSON.stringify(wrapped))<=wrapped.caps.maxSerializedBytes);
  }finally{f.monitor.dispose();}
 });
}

test('current exact child history reference is captured rather than guessed from labels',()=>{
 const f=fixture(),child=session();child.sessionFile=join(temp,'actual-session.jsonl');
 api.createMonitoringCapture({ownerSessionUuid:f.owner,runId:'history',label:'same'},child);
 const detail=f.inspect(f.target(f.observe().roots[0]));
 assert.equal(detail.history.sessionId,child.sessionId);assert.equal(detail.history.sessionFile,child.sessionFile);assert.deepEqual(detail.history.entries,[]);
 f.monitor.dispose();
});

test('native producer jobsChanged invalidates inventory without adding a sampler',async()=>{
 const f=fixture();let count=0;const off=f.options.events.on('subagents:observer:v1:changed',()=>count++);
 f.options.events.emit('subagent:jobs-changed',{version:1});assert.equal(count,1);await delay(120);assert.equal(count,1);
 off();f.monitor.dispose();assert.equal(f.listeners.size,0);
});


test('current background runChildSession transports updates and final commit without old history patch',async()=>{
 const f=fixture(),directory=join(temp,randomUUID());fs.mkdirSync(directory);
 const descriptor=api.registerDetachedMonitoring({sessionId:f.owner,id:'current-detached',asyncDir:directory},randomUUID());
 const support=new URL('../../support/host-pi-sdk.mjs',import.meta.url).href;
 const script=`
  import {randomUUID} from 'node:crypto';
  const {registerHostSdk}=await import(${JSON.stringify(support)});const sdk=registerHostSdk();
  const {runChildSession}=await import(${JSON.stringify(pathToFileURL(join(root,'src/runs/background/run-child-session.js')).href)});
  const child=(${session.toString()})();
  child.sessionFile=${JSON.stringify(join(temp,'background-session.jsonl'))};
  child.monitorLeaf=()=>child.messages.length ? 'record-0' : null;
  child.prompt=async()=>{const message={role:'assistant',content:[{type:'text',text:'current background '.repeat(1000)}],stopReason:'stop'};
   child.emit('message_start',message);child.emit('message_update',message);process.send('stream');
   await new Promise(resolve=>process.once('message',resolve));child.emit('message_end',message);};
  const result=await runChildSession({factory:{create:async()=>child},launch:{session:{runtime:{},hooks:[]},capture:{toolDiagnostic:()=>undefined}},prompt:'task',childEventContext:{runId:'current-detached',stepIndex:0,agent:'same'},writeOutputLine:()=>{},appendChildEvent:()=>{}});
  process.send({done:true,code:result.exitCode,error:result.error});sdk.deregister();process.disconnect();`;
 const proc=spawn(process.execPath,['--input-type=module','-e',script],{env:{...process.env,MINIPI_SUBAGENTS_MONITOR:JSON.stringify(descriptor)},stdio:['ignore','pipe','pipe','ipc']});
 let phase,stderr='',processError;proc.on('message',value=>{phase=value;});proc.on('error',error=>{processError=error;});proc.stderr.on('data',bytes=>{stderr+=bytes;});
 try{
  await wait(()=>phase==='stream'||proc.exitCode!==null||processError);assert.equal(processError,undefined);assert.equal(phase,'stream',stderr);
  await wait(()=>f.observe().roots.length>0);const target=f.target(f.observe().roots[0]);assert.ok(f.inspect(target).stream.messages[0].text.length>1000);
  await new Promise((resolve,reject)=>proc.send('finish',error=>error?reject(error):resolve()));
  await wait(()=>phase?.done);assert.equal(phase.code,0,JSON.stringify(phase)+stderr);
  await wait(()=>f.observe().roots[0].state==='complete');assert.equal(f.inspect(target).stream.messages[0].canonicalId,'record-0');
  assert.equal(f.inspect(target).history.executionLeafId,'record-0');
 }finally{if(proc.exitCode===null)proc.kill();f.monitor.dispose();}
});


for (const path of ['src/runs/background/inspect-rpc.js','bundle/chunk-5YIITCPD.js']) {
 test(`native legacy inspection supplies actual session history reference: ${path}`,async()=>{
  const {handleInspectRpcArgs}=await load(path);
  const directory=join(temp,randomUUID()),asyncRoot=join(directory,'runs'),results=join(directory,'results'),sessions=join(directory,'sessions');
  fs.mkdirSync(join(asyncRoot,'legacy-run'),{recursive:true});fs.mkdirSync(results,{recursive:true});fs.mkdirSync(sessions,{recursive:true});
  const file=join(sessions,'actual-child.jsonl');
  fs.writeFileSync(file,[{type:'session',version:3,id:'actual-child-id',cwd:temp},
    {type:'model_change',id:'model',parentId:null,provider:'real-provider',modelId:'real-model'},
    {type:'message',id:'delegated',parentId:'model',message:{role:'user',content:'Task: delegated wrapper'}},
    {type:'message',id:'answer',parentId:'delegated',message:{role:'assistant',content:[{type:'text',text:'answer'}],model:'real-model',provider:'real-provider',usage:{input:1234}}}
  ].map(value=>JSON.stringify(value)).join('\n')+'\n');
  fs.writeFileSync(join(asyncRoot,'legacy-run','status.json'),JSON.stringify({runId:'legacy-run',sessionId:'parent',state:'completed',mode:'single',context:'fresh',sessionFile:file,sessionRoot:sessions,steps:[{index:0,agent:'same',status:'completed',sessionFile:file,context:'fresh'}]}));
  const payload=join(results,'legacy-run.json');fs.writeFileSync(payload,JSON.stringify({runId:'legacy-run',sessionId:'parent',summary:'answer'}));
  const index=join(results,'result-index','sessions','parent');fs.mkdirSync(index,{recursive:true});fs.writeFileSync(join(index,'legacy-run.json'),JSON.stringify({version:1,runId:'legacy-run',sessionId:'parent',file:'legacy-run.json',writtenAt:1}));
  const reply=handleInspectRpcArgs('history-read legacy-run --lines 20',{asyncDirRoot:asyncRoot,resultsDir:results,state:{currentSessionId:'parent',trustedSessionRoots:[sessions],foregroundControls:new Map()}});
  assert.equal(reply.error,undefined,JSON.stringify(reply));
  assert.equal(reply.history?.sessionId,'actual-child-id','Backend hydration requires the actual child header UUID');
  assert.equal(reply.history?.sessionFile,fs.realpathSync(file));assert.equal(reply.history?.taskEntryId,'delegated');
 });
}
