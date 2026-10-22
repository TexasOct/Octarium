// Pure finite validation of the observed producer wake; no SDK/session substitutes.
import assert from "node:assert/strict";
import { resolve, sep } from "node:path";
export const WAKE_TEXT="Inspect subagent updates above. Answer pending supervisor requests within your authority. For completed work, read saved results and resume the already-authorized parent task, or report completion. If approval is required, explicitly ask the user. Do not silently yield, rerun completed work, or infer new authorization.";
export function validateWake({prompt,sessionId,notification,launches,root,seen}) {
  assert.equal(prompt,WAKE_TEXT,"unknown wake prompt");
  assert.equal(notification?.type,"custom_message");
  assert.equal(notification.customType,"subagent-notify");
  const runs=notification.details?.runs;
  assert.ok(runs?.length>0 && runs.length<=6,"bounded native completion batch");
  assert.match(notification.content,/^Background tasks? completed/);
  const ids=new Set();
  for(const run of runs) {
    assert.equal(run.agent,"fixture");assert.equal(run.status,"completed");
    assert.ok(!ids.has(run.runId)&&!seen.has(run.runId),"duplicate completion wake");ids.add(run.runId);
    const launch=launches.find(event=>event.sessionId===sessionId && event.reply?.success===true && event.reply.data?.details?.runId===run.runId);
    assert.ok(launch,"completion must belong to this actual parent session");
    assert.ok(launch.reply.requestId?.startsWith("fixture-spawn-"));
    const task=launch.reply.requestId?.replace(/^fixture-spawn-/,"");
    assert.match(task,/^(wire-[0-5]|direct)$/,"finite async fixture task");
    assert.equal(run.asyncDir,launch.reply.data.details.asyncDir);
    assert.ok(resolve(run.asyncDir).startsWith(resolve(root,"tmp")+sep));
    assert.equal(run.sessionLabel,"Session file");
    assert.ok(resolve(run.sessionValue).startsWith(resolve(root,"sessions")+sep));
    assert.ok(run.sessionValue.includes(`${sessionId}/`),"completion session path belongs to parent");
    const expected=task==="direct"?"OUTLIVING_NATIVE_DESCENDANT_OUTPUT":`NATIVE_${task}_OUTPUT`;
    assert.ok(notification.content.includes(expected),"known actual child output in native notice");
  }
  assert.ok(seen.size+ids.size<=6,"finite completion acknowledgement budget");
  return [...ids];
}
