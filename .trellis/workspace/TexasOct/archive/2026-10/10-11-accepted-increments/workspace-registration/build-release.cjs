const fs=require('fs'),cp=require('child_process');
const repo='/Users/texas/Workspace/minipi-ui',out='/tmp/minipi-missing-workspace-bijWSn';
const args=['build','-p','minipi-desktop','--bin','minipi-ui','--release','--locked','--offline','-j1'];
const env={...process.env,CARGO_TARGET_DIR:repo+'/target',TMPDIR:out,TMP:out,TEMP:out};for(const k of ['GIT_DIR','GIT_WORK_TREE','GIT_INDEX_FILE'])delete env[k];
const stdout=fs.openSync(out+'/build-release.log','wx'),stderr=fs.openSync(out+'/build-release.stderr','wx'),start=new Date().toISOString(),p=cp.spawn('cargo',args,{cwd:repo,env,stdio:['ignore',stdout,stderr]});
fs.writeFileSync(out+'/build-release.running.json',JSON.stringify({pid:p.pid,start,args,target:env.CARGO_TARGET_DIR})+'\n');
p.on('exit',(exit,signal)=>{fs.closeSync(stdout);fs.closeSync(stderr);fs.writeFileSync(out+'/build-release.receipt.json',JSON.stringify({args,start,end:new Date().toISOString(),exit,signal,stderrTail:fs.readFileSync(out+'/build-release.stderr','utf8').split('\n').slice(-15)},null,2)+'\n');});
