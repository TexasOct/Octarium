#!/usr/bin/env node
// Add only observation to the stock current producer; never change package version.
import { readFileSync, writeFileSync, existsSync, mkdirSync, unlinkSync } from 'node:fs';
import { resolve, dirname, join } from 'node:path';
import { homedir } from 'node:os';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';

export const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const readJson = path => {
  try { return JSON.parse(readFileSync(path, 'utf8')); }
  catch { throw new Error(`Invalid monitoring manifest: ${String(path)}`); }
};
const once = (source, old, replacement) => {
  if (source.split(old).length !== 2) throw new Error(`Current monitoring anchor mismatch: ${old.slice(0, 100)}`);
  return source.replace(old, () => replacement);
};
const bundled = {
  rpc: 'bundle/chunk-5YIITCPD.js', execution: 'bundle/chunk-UUP372DR.js',
  session: 'bundle/chunk-F5DBXJ2G.js', projection: 'bundle/chunk-UYK5MZWE.js',
};
export function patchContent(path, input) {
  let source = input;
  const bundle = path.startsWith('bundle/');
  const module = bundle ? '../src/minipi-monitoring.js' : path.includes('/extension/') ? '../minipi-monitoring.js' : '../../minipi-monitoring.js';
  if (path === 'src/extension/rpc.js' || path === bundled.rpc) {
    source = `import { monitoringCapabilities, attachMonitoring, monitoringQuery, withInventoryCompanion, readMonitoringHistoryReference } from ${JSON.stringify(module)};\n` + source;
    const call = 'buildAsyncStatusSnapshotForState(options.state, sessionId)';
    if (source.split(call).length !== 3) throw new Error('Expected two native inventory RPC sites');
    source = source.replaceAll(call, `withInventoryCompanion(${call}, sessionId)`);
    const start = source.indexOf('function pingData(ctx, options) {');
    if (start < 0) throw new Error('Missing native ping');
    source = source.slice(0,start) + once(source.slice(start), 'capabilities: {', 'capabilities: { ...monitoringCapabilities(ctx, "native-tree"),');
    source = once(source, '"ping", "status", "manage", "spawn", "steer", "interrupt", "stop", "resume", "cost"', '"ping", "observe", "inspect", "status", "manage", "spawn", "steer", "interrupt", "stop", "resume", "cost"');
    source = once(source, 'async function handleRequest(request, options, fleetKeys) {', 'async function handleRequest(request, options, fleetKeys) {\n  if (request.method === "observe" || request.method === "inspect") return monitoringQuery(request, options);');
    source = once(source, 'function registerSubagentRpcBridge(options) {', 'function registerSubagentRpcBridge(options) {\n  const monitoring = attachMonitoring(options);');
    source = once(source, 'request = parseRequest(raw);', 'request = parseRequest(raw);\n      if (request.method === "ping") monitoring.attach();');
    source = once(source, 'emitReady: (ctx) => {', 'emitReady: (ctx) => {\n      monitoring.attach();');
    const tail = source.indexOf('function registerSubagentRpcBridge(options) {');
    const dispose = source.indexOf('dispose: () => {', tail);
    if (dispose < 0) throw new Error('Missing native bridge disposal');
    source = source.slice(0,dispose) + source.slice(dispose).replace('dispose: () => {', 'dispose: () => {\n      monitoring.dispose();');
  }
  if (path === 'src/runs/background/inspect-rpc.js' || path === bundled.rpc) {
    if (!bundle) source = `import { readMonitoringHistoryReference } from ${JSON.stringify(module)};\n` + source;
    const start = source.indexOf('function buildInspectReply('), end = source.indexOf('function encodeInspectReply(', start);
    if (start < 0 || end < 0) throw new Error('Missing native inspection boundary');
    let body = source.slice(start,end);
    body = once(body, 'status: node.status.state,', `status: node.status.state,
            ...(sessionFile ? { history: readMonitoringHistoryReference(sessionFile, trustedRoots, deps.state?.trustedSessionFileRoot,
              (step?.context ?? node.status.context) === "fresh") } : {}),`);
    source = source.slice(0,start)+body+source.slice(end);
  }
  const child = path === 'src/runs/background/run-child-session.js';
  if (child || path === 'src/runs/foreground/execution.js' || path === bundled.execution) {
    source = `import { createMonitoringCapture } from ${JSON.stringify(module)};\n` + source;
    const name = child ? 'raw' : 'evt';
    // Foreground result validation continues after the promise resolves. Keep
    // the observer outside that promise and settle only at finalized returns.
    if (!child) source = once(source, 'const exitCode = await new Promise(', 'let minipiCapture;\n    const exitCode = await new Promise(');
    source = once(source, `const processEvent = (${name}) => {`, `${child ? 'let minipiCapture;\n        ' : ''}const processEvent = (${name}) => {\n            minipiCapture?.event(${name});`);
    source = once(source, 'session = created;', `session = created;\n        minipiCapture = createMonitoringCapture(${child
      ? '{ detached: true, runId: input.childEventContext?.runId, index: input.childEventContext?.stepIndex ?? 0, label: input.childEventContext?.agent, task: input.prompt }'
      : '{ ownerSessionUuid: options.parentSessionId, runId: options.runId, index: options.index ?? 0, label: agent.name, task }'}, created);`);
    if (child) {
      source = once(source, 'resolve(result);', 'minipiCapture?.finish(result.exitCode === 0 ? "complete" : "failed", result.error);\n                resolve(result);');
    } else {
      const result = bundle ? 'result2' : 'result';
      const start = source.indexOf('let minipiCapture;'), end = source.indexOf(bundle ? '\nfunction writeStructuredOutputArtifacts(' : '\n/** Keep the structured output artifact', start);
      if (start < 0 || end < 0) throw new Error('Missing finalized foreground result boundary');
      let body = source.slice(start, end);
      const anchor = `return ${result};`;
      if (body.split(anchor).length !== 3) throw new Error('Expected two finalized foreground returns');
      body = body.replaceAll(anchor, `minipiCapture?.finish(${result}.exitCode === 0 ? "complete" : "failed", ${result}.error);\n    ${anchor}`);
      source = source.slice(0, start) + body + source.slice(end);
    }
  }
  if (path === 'src/runs/background/async-execution.js' || path === bundled.execution) {
    source = `import { registerDetachedMonitoring } from ${JSON.stringify(module)};\n` + source;
    source = once(source, 'writePrivateAtomicJson(cfgPath, launchConfig);', 'launchConfig.minipiMonitoring = registerDetachedMonitoring(cfg, runnerProcessInstanceId);\n    writePrivateAtomicJson(cfgPath, launchConfig);');
    source = once(source, '...omitGitRoutingEnv(omitExtensionBindingsEnv(process.env)),', '...omitGitRoutingEnv(omitExtensionBindingsEnv(process.env)),\n      MINIPI_SUBAGENTS_MONITOR: launchConfig.minipiMonitoring ? JSON.stringify(launchConfig.minipiMonitoring) : undefined,');
  }
  if (path === 'src/runs/shared/child-session.js' || path === bundled.session) {
    source = once(source, 'subscribe: (listener) => session.subscribe((event) => listener(event)),', `monitorCommit: (message) => {
          const entry = session.sessionManager.getBranch().find(entry => entry.type === "message" && entry.message === message);
          return entry ? { canonicalId: entry.id, committedThrough: session.sessionManager.getLeafId() } : undefined;
        },
        monitorLeaf: () => session.sessionManager.getLeafId(),
        monitorMetadata: () => ({
          model: session.model?.id, provider: session.model?.provider, thinking: session.thinkingLevel,
          contextTokens: session.getContextUsage?.()?.tokens ?? undefined,
          contextWindow: session.getContextUsage?.()?.contextWindow,
        }),
        subscribe: (listener) => session.subscribe((event) => listener(event)),`);
  }
  if (path === 'src/runs/shared/async-status-projection.js' || path === bundled.projection) {
    source = `import { linkInventoryNode, fitInventoryLinks } from ${JSON.stringify(module)};\n` + source;
    const start = source.indexOf('function projectRun(job, ctx, depth, childrenByParent, liveRoots, omitSteps = false) {');
    const end = source.indexOf('function snapshotBytes(', start);
    if (start < 0 || end < 0) throw new Error('Missing native projection boundary');
    let body = source.slice(start,end);
    body = once(body, 'return projectStep(step, index, childDepth, ctx);', 'return linkInventoryNode(projectStep(step, index, childDepth, ctx), job, index);');
    body = once(body, 'return node;', 'return job.mode === "single" || omitSteps ? linkInventoryNode(node, job, 0) : node;');
    source = source.slice(0,start)+body+source.slice(end);
    source = once(source, 'enforceByteLimit(snapshot);', 'fitInventoryLinks(snapshot, caps.maxSerializedBytes);\n    enforceByteLimit(snapshot);');
  }
  return source;
}

export function install(root, restore = false) {
  const manifest = readJson(new URL('./pi-subagents-monitoring-current.patch.json', import.meta.url));
  const pkg = readJson(join(root, 'package.json'));
  if (pkg.name !== 'pi-subagents' || pkg.version !== manifest.version) throw new Error(`Only stock pi-subagents ${manifest.version} is supported; no downgrade or package installation is performed`);
  const module = readFileSync(new URL('./pi-subagents-monitoring.mjs', import.meta.url));
  if (hash(module) !== manifest.moduleSha256) throw new Error('Current monitoring module hash mismatch');
  const moduleTarget = join(root,'src/minipi-monitoring.js'), backups = join(root,'.minipi-monitoring-current-backup');
  if (existsSync(moduleTarget) && hash(readFileSync(moduleTarget)) !== manifest.moduleSha256) throw new Error('Unknown monitoring module; restore its matching patch first');
  const changes = manifest.files.map(entry => {
    const target = join(root,entry.path), backup = join(backups,entry.path), bytes=readFileSync(target,'utf8');
    const digest=hash(bytes);
    if (![entry.sha256,entry.patchedSha256].includes(digest)) throw new Error(`Unknown current producer file hash: ${entry.path}`);
    if ((digest===entry.patchedSha256 || existsSync(backup)) && (!existsSync(backup) || hash(readFileSync(backup))!==entry.sha256)) throw new Error(`Invalid current producer backup: ${entry.path}`);
    const original=digest===entry.sha256 ? bytes : readFileSync(backup,'utf8');
    const content=restore ? original : patchContent(entry.path,original);
    if(hash(content)!==(restore?entry.sha256:entry.patchedSha256)) throw new Error(`Current producer patched hash mismatch: ${entry.path}`);
    return {target,backup,original,content,changed:content!==bytes};
  });
  if(!restore && !existsSync(moduleTarget)) writeFileSync(moduleTarget,module,{flag:'wx'});
  for(const change of changes){
    if(!restore && !existsSync(change.backup)){mkdirSync(dirname(change.backup),{recursive:true});writeFileSync(change.backup,change.original,{flag:'wx'});}
    if(change.changed)writeFileSync(change.target,change.content);
  }
  if(restore && existsSync(moduleTarget))unlinkSync(moduleTarget);
  return changes.filter(change=>change.changed).length;
}
if(process.argv[1] && resolve(process.argv[1])===fileURLToPath(import.meta.url)){
  const args=process.argv.slice(2), root=resolve(args.find(arg=>!arg.startsWith('--')) ?? join(homedir(),'.pi/agent/npm/node_modules/pi-subagents'));
  console.log(`${install(root,args.includes('--restore'))} observation-only files changed; package version unchanged; fresh Pi runtime required`);
}
