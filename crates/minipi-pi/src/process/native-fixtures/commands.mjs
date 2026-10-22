// Only a native ExtensionAPI is supplied by the real RPC host.
import { appendFileSync } from "node:fs";
export default function commands(pi) {
  const trace = event => appendFileSync(process.env.MINIPI_FIXTURE_TRACE, `${JSON.stringify({ at: Date.now(), pid: process.pid, ...event })}\n`);
  pi.registerCommand("fixture-spawn", {
    description: "Offline fixture: public producer async spawn",
    async handler(task, ctx) {
      const requestId = `fixture-spawn-${task}`;
      const data = await new Promise((resolve, reject) => {
        const timer = setTimeout(() => { off(); reject(new Error("spawn deadline")); }, 2000);
        const off = pi.events.on(`subagents:rpc:v1:reply:${requestId}`, reply => {
          clearTimeout(timer); off(); trace({ event: "producer-spawn-reply", sessionId:ctx.sessionManager.getSessionId(), reply });
          reply.success ? resolve(reply.data) : reject(new Error(JSON.stringify(reply.error)));
        });
        pi.events.emit("subagents:rpc:v1:request", { version: 1, requestId, method: "spawn",
          params: { agent: "fixture", task: `FIXTURE_TASK:${task}`, context: "fresh", agentScope: "user" } });
      });
      ctx.ui.notify(JSON.stringify({ fixture: "spawn", requestId, data }), "info");
    },
  });
  pi.registerCommand("fixture-liveness", {
    description: "Offline fixture: sample actual app liveness host",
    handler(_args, ctx) {
      const sample = globalThis[Symbol.for("@agegr/pi-web/session-liveness/v1")]
        [Symbol.for("minipi.session-liveness.host/v1")].sample(ctx.sessionManager.getSessionId());
      trace({ event: "registered-liveness-sample", sample });
      ctx.ui.notify(JSON.stringify({ fixture: "liveness", sample }), "info");
    },
  });
}
