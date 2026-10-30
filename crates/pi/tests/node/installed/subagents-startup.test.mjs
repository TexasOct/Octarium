// Exercise the same preload + actual SDK extension loader used by Desktop.
import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs';
import { join, dirname } from 'node:path';
import { tmpdir, homedir } from 'node:os';
import { spawnSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { hash } from '../../../assets/patch-pi-subagents-monitoring-current.mjs';

const installed = process.env.PI_SUBAGENTS_CURRENT_ROOT ?? join(homedir(), '.pi/agent/npm/node_modules/pi-subagents');
const sdk = process.env.MINIPI_PI_SDK_PATH ?? join(homedir(),'.pi/agent/install/releases/1.4.0/node_modules/@earendil-works/pi-coding-agent');
const manifest = JSON.parse(fs.readFileSync(new URL('../../../assets/pi-subagents-monitoring-current.patch.json',import.meta.url)));
function assets(directory) {
  for (const [target, source] of [
    ['app-bridge.mjs','../../../assets/app-bridge.mjs'],
    ['liveness.mjs','../../../assets/liveness.mjs'],
    ['subagents_preload.mjs','../../../assets/subagents_preload.mjs'],
    ['subagents_bridge.mjs','../../../assets/subagents_bridge.mjs'],
    ['pi-subagents-monitoring.mjs','../../../assets/pi-subagents-monitoring.mjs'],
    ['patch-pi-subagents-monitoring-current.mjs','../../../assets/patch-pi-subagents-monitoring-current.mjs'],
    ['pi-subagents-monitoring-current.patch.json','../../../assets/pi-subagents-monitoring-current.patch.json'],
  ]) fs.copyFileSync(new URL(source,import.meta.url),join(directory,target));
}

test('Desktop preload reaches stock producer through actual SDK discovery without patching global files',()=>{
 const temp=fs.mkdtempSync(join(tmpdir(),'minipi-sdk-observer-')),privateDir=join(temp,'private assets');fs.mkdirSync(privateDir);assets(privateDir);
 const before=manifest.files.map(entry=>hash(fs.readFileSync(join(installed,entry.path))));
 const script=`
  import {createEventBus,createAgentSession,DefaultResourceLoader,SettingsManager,SessionManager,ModelRuntime} from ${JSON.stringify(pathToFileURL(join(sdk,'dist/index.js')).href)};
  import {AuthStorage} from ${JSON.stringify(pathToFileURL(join(sdk,'dist/core/auth-storage.js')).href)};
  import fs from 'node:fs';
  const settingsManager=SettingsManager.inMemory(),eventBus=createEventBus();
  const modelRuntime=await ModelRuntime.create({credentials:AuthStorage.inMemory(),modelsPath:null,refreshOnCreate:false});
  const resourceLoader=new DefaultResourceLoader({cwd:${JSON.stringify(temp)},agentDir:${JSON.stringify(temp)},settingsManager,eventBus,noExtensions:true,noSkills:true,noPromptTemplates:true,noThemes:true,additionalExtensionPaths:[${JSON.stringify(join(installed,'bundle/index.js'))},${JSON.stringify(join(privateDir,'app-bridge.mjs'))}]});
  await resourceLoader.reload();
  const {session,extensionsResult}=await createAgentSession({cwd:${JSON.stringify(temp)},agentDir:${JSON.stringify(temp)},settingsManager,modelRuntime,resourceLoader,sessionManager:SessionManager.inMemory(${JSON.stringify(temp)})});
  if(extensionsResult.errors.length)throw new Error(JSON.stringify(extensionsResult.errors));
  try {
   await session.bindExtensions({mode:'rpc',onError:error=>{throw error;}});
   const ping=await new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(new Error('observer ping timeout')),5000);const off=eventBus.on('subagents:rpc:v1:reply:smoke',reply=>{clearTimeout(timer);off();resolve(reply);});eventBus.emit('subagents:rpc:v1:request',{version:1,requestId:'smoke',method:'ping'});});
   console.log('MINIPI_STARTUP:'+JSON.stringify({success:ping.success,capabilities:ping.data?.capabilities,loaded:[...globalThis[Symbol.for('minipi.subagents.preload.v1')].packages.values()],liveness:typeof globalThis[Symbol.for('@agegr/pi-web/session-liveness/v1')]?.register==='function',commands:!!session.extensionRunner.getCommand('minipi-subagents-inspect')}));
  } finally {await session.extensionRunner.emit({type:'session_shutdown',reason:'exit'});session.dispose();}
 `;
 try {
  const result=spawnSync(process.execPath,['--import',join(privateDir,'subagents_preload.mjs'),'--input-type=module','-e',script],{
   env:{...process.env,HOME:temp,PI_CODING_AGENT_DIR:temp,MINIPI_PI_SDK_PATH:sdk},encoding:'utf8',timeout:30000,maxBuffer:1024*1024,
  });
  assert.equal(result.status,0,result.stderr+result.stdout);
  const line=result.stdout.split('\n').find(line=>line.startsWith('MINIPI_STARTUP:'));assert.ok(line,result.stdout);
  const value=JSON.parse(line.slice('MINIPI_STARTUP:'.length));assert.equal(value.success,true);assert.equal(value.commands,true);assert.equal(value.liveness,true,'composed mjs entry loads both extensions');
  assert.equal(value.capabilities.runObservation.version,1,'real SDK loader must load observation, not legacy text');
  assert.equal(value.capabilities.eventMonitoring.inventory,'native-tree');
  assert.ok(value.loaded.some(pkg=>pkg.version==='0.83.1'&&pkg.enabled));
  assert.deepEqual(manifest.files.map(entry=>hash(fs.readFileSync(join(installed,entry.path)))),before,'global producer bytes unchanged');
 }finally{fs.rmSync(temp,{recursive:true,force:true});}
});


test('process-private loader propagates observation into the real detached runner environment',()=>{
 const temp=fs.mkdtempSync(join(tmpdir(),'minipi-detached-env-')),privateDir=join(temp,'private assets');fs.mkdirSync(privateDir);assets(privateDir);
 const peer=new URL('../../support/host-pi-sdk.mjs',import.meta.url).href;
 const script=`
  import * as fs from 'node:fs';import cp from 'node:child_process';import {registerHooks,syncBuiltinESMExports} from 'node:module';import {fileURLToPath} from 'node:url';
  const {registerHostSdk}=await import(${JSON.stringify(peer)});registerHostSdk();
  const paths=['src/runs/background/async-execution.js','bundle/chunk-UUP372DR.js'];
  registerHooks({load(url,context,next){const loaded=next(url,context);if(paths.some(path=>url.endsWith('/'+path)))return {...loaded,source:loaded.source+'\\nexport { spawnRunner };\\n'};return loaded;}});
  const observer=await import(${JSON.stringify(pathToFileURL(join(privateDir,'pi-subagents-monitoring.mjs')).href)});
  const owner='actual-owner',parentFile=${JSON.stringify(join(temp,'parent.jsonl'))};
  observer.monitoringCapabilities({sessionManager:{getSessionId:()=>owner,getSessionFile:()=>parentFile}},'native-tree');
  let captured;cp.spawn=(command,args,options)=>{captured={command,args,options};throw new Error('STYLE_TEST_SPAWN_CAPTURED');};syncBuiltinESMExports();
  for(const path of paths){
   const {spawnRunner}=await import(${JSON.stringify(pathToFileURL(installed+'/').href)}+path);
   captured=undefined;const id='env-'+path.replaceAll('/','-')+'-'+Date.now();const directory=${JSON.stringify(temp)}+'/'+id;fs.mkdirSync(directory);
   spawnRunner({id,sessionId:parentFile,asyncDir:directory,steps:[{parentSessionId:parentFile}]},id,${JSON.stringify(temp)},{},directory+'/status.json',parentFile);
   if(!captured)throw new Error('Runner did not reach native spawn');
   const observerArg=captured.args.find(arg=>typeof arg==='string'&&arg.endsWith('/subagents_preload.mjs'));
   if(!observerArg||observerArg.startsWith(${JSON.stringify(privateDir)}))throw new Error('Detached preload must use durable argv assets');
   if(captured.options.env.NODE_OPTIONS!=='--no-warnings')throw new Error('Observer leaked into tool NODE_OPTIONS');
   const node=cp.spawnSync(process.execPath,['--import',observerArg,'--eval','console.log(\"durable-observer-loaded\")'],{env:captured.options.env,encoding:'utf8',timeout:10000});
   if(node.status!==0)throw new Error(node.stderr);
   const grant=JSON.parse(captured.options.env.MINIPI_SUBAGENTS_MONITOR);
   if(grant.ownerSessionUuid!==owner)throw new Error('Path owner did not join UUID');
   const config=captured.args.at(-1);if(typeof config==='string'&&config.includes(id))fs.rmSync(config,{force:true});
  }
  console.log('MINIPI_DETACHED_ENV:ok');
 `;
 try{
  const result=spawnSync(process.execPath,['--import',join(privateDir,'subagents_preload.mjs'),'--input-type=module','-e',script],{env:{...process.env,HOME:temp,PI_CODING_AGENT_DIR:temp,MINIPI_PI_SDK_PATH:sdk,NODE_OPTIONS:'--no-warnings'},encoding:'utf8',timeout:30000,maxBuffer:1024*1024});
  assert.equal(result.status,0,result.stderr+result.stdout);assert.ok(result.stdout.includes('MINIPI_DETACHED_ENV:ok'));
 }finally{fs.rmSync(temp,{recursive:true,force:true});}
});


test('unknown producer release remains unchanged and reports observation unavailable',()=>{
 const temp=fs.mkdtempSync(join(tmpdir(),'minipi-unknown-observer-')),privateDir=join(temp,'assets'),producer=join(temp,'producer');fs.mkdirSync(privateDir);fs.mkdirSync(producer);assets(privateDir);
 fs.writeFileSync(join(producer,'package.json'),JSON.stringify({name:'pi-subagents',version:'99.0.0',type:'module'}));
 fs.writeFileSync(join(producer,'index.js'),'export default "stock-source-still-executes";');
 try{
  const script=`const module=await import(${JSON.stringify(pathToFileURL(join(producer,'index.js')).href)});console.log(JSON.stringify({value:module.default,error:globalThis[Symbol.for('minipi.subagents.preload.v1')].error}));`;
  const result=spawnSync(process.execPath,['--import',join(privateDir,'subagents_preload.mjs'),'--input-type=module','-e',script],{encoding:'utf8',timeout:10000});
  assert.equal(result.status,0,result.stderr);const value=JSON.parse(result.stdout.trim());assert.equal(value.value,'stock-source-still-executes');assert.match(value.error,/does not support/);
 }finally{fs.rmSync(temp,{recursive:true,force:true});}
});
