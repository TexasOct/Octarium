import { randomUUID } from "node:crypto";

const REQUEST = "subagents:rpc:v1:request";
const READY = "subagents:rpc:v1:ready";
const CHANGED = "subagents:observer:v1:changed";
const SNAPSHOT_KEY = "minipi-subagents";
const DETAIL_KEY = "minipi-subagents-inspect";
const CONTROL_KEY = "minipi-subagents-control";
const MAX_BYTES = 64 * 1024;
const TARGET_FIELDS = ["ownerSessionUuid", "epoch", "providerId", "runId", "nodeId"];
const identityText = value => typeof value === "string" && value.length > 0 && value.length <= 256 && !/[\u0000-\u001f]/u.test(value);
const sameTarget = (a, b) => a && b && TARGET_FIELDS.every(field => a[field] === b[field]);

/** Observation remains read-only; explicit child control uses a separate exact-target method. */
export default function subagentsBridge(pi) {
  let current, generation = 0, capable = false, controlCapable = false, lastSource;
  let sampler, debounce, observePending, pingPending, fullPending, fullCapable = false, lastFullSource;
  const pending = new Map();
  const subscriptions = [];
  let restoreWidget, publishingFull = false, ownsFull = false, rendererRevision = 0, rendererArgs;
  const watchWidget = ctx => {
    const original = ctx.ui.setWidget;
    const wrapped = function(key, ...args) {
      if (key === "subagent-async") {
        if (!publishingFull) {
          rendererArgs = args;
          if (ownsFull) { refresh(); return; }
          lastFullSource = undefined;
          rendererRevision++;
        }
        ownsFull = publishingFull;
      }
      return original.call(this, key, ...args);
    };
    ctx.ui.setWidget = wrapped;
    restoreWidget = () => { if (ctx.ui.setWidget === wrapped) ctx.ui.setWidget = original; };
  };
  const publishFull = (...args) => {
    publishingFull = true;
    try { current.ui.setWidget("subagent-async", ...args); }
    finally { publishingFull = false; }
  };
  const owner = () => current?.sessionManager.getSessionId();
  const validContext = ctx => current && ctx.mode === "rpc" && ctx.sessionManager.getSessionId() === owner();
  const request = (method, params, controlRequestId) => new Promise((resolve, reject) => {
    if (!current) { reject(new Error("Subagent observation is not attached.")); return; }
    if (pending.size >= 4) { reject(new Error("Subagent query capacity reached.")); return; }
    const requestId = controlRequestId ?? `minipi-observe-${randomUUID()}`;
    if (pending.has(requestId)) { reject(new Error("Child request is already pending.")); return; }
    const lease = generation;
    let off, timer;
    const finish = (error, data) => {
      if (!pending.delete(requestId)) return;
      off?.(); clearTimeout(timer);
      if (error) reject(error); else resolve(data);
    };
    pending.set(requestId, { cancel: () => finish(new Error("Subagent observation was replaced.")) });
    off = pi.events.on(`subagents:rpc:v1:reply:${requestId}`, reply => {
      if (lease !== generation || reply?.version !== 1 || reply.requestId !== requestId || reply.method !== method) return;
      if (!reply.success) { finish(new Error("Subagent producer refused the query.")); return; }
      if (method === "inspect" && (reply.data?.requestId !== requestId || !sameTarget(reply.data.target, params.target))) {
        finish(new Error("Subagent inspection identity does not match.")); return;
      }
      if ((method === "steerObserved" || method === "controlReceipt") && (reply.data?.version !== 1 || reply.data.requestId !== requestId || !sameTarget(reply.data.target, params.target)
          || !["queued", "delivered", "refused", "unknown"].includes(reply.data.state))) {
        finish(new Error("Child control receipt identity does not match.")); return;
      }
      finish(undefined, reply.data);
    });
    timer = setTimeout(() => finish(new Error("Subagent observation timed out.")), 2000);
    timer.unref?.();
    try { pi.events.emit(REQUEST, { version: 1, requestId, method, ...(params ? { params } : {}) }); }
    catch { finish(new Error("Subagent observation transport is unavailable.")); }
  });
  const wire = (key, prefix, data) => {
    const source = JSON.stringify(data);
    if (Buffer.byteLength(source) > MAX_BYTES) throw new Error("Subagent reply exceeds the transport bound.");
    current.ui.setWidget(key, [`${prefix}${source}`]);
    return source;
  };
  const retract = () => {
    if (!current || lastSource === undefined) return;
    try { current.ui.setWidget(SNAPSHOT_KEY, undefined); }
    finally { lastSource = undefined; }
  };
  const observe = () => {
    if (!current || !capable || observePending) return observePending;
    const lease = generation, expectedOwner = owner();
    const operation = request("observe").then(snapshot => {
      if (lease !== generation || expectedOwner !== owner()) return;
      if (snapshot?.version !== 1 || snapshot.ownerSessionUuid !== expectedOwner || !identityText(snapshot.epoch)
          || !Number.isSafeInteger(snapshot.revision) || snapshot.revision < 0 || !Array.isArray(snapshot.roots)) {
        throw new Error("Subagent observation ownership or version is invalid.");
      }
      const data = { ...snapshot, kind: "minipi.subagents.snapshot" };
      const source = JSON.stringify(data);
      if (source === lastSource) return;
      wire(SNAPSHOT_KEY, "MINIPI_SUBAGENTS_JSON:", data);
      lastSource = source;
    }).catch(error => {
      if (lease === generation && expectedOwner === owner()) { capable = false; retract(); }
      throw error;
    }).finally(() => { if (observePending === operation) observePending = undefined; });
    observePending = operation;
    return operation;
  };
  const retractFull = () => {
    if (current && ownsFull && lastFullSource !== undefined) publishFull(...(rendererArgs ?? [undefined]));
    ownsFull = false;
    lastFullSource = undefined;
  };
  const fullStatus = () => {
    if (!current || capable || !fullCapable || fullPending) return fullPending;
    const lease = generation, expectedOwner = owner(), rendererAtRequest = rendererRevision;
    const operation = request("status", { projection: "full" }).then(data => {
      if (lease !== generation || expectedOwner !== owner() || capable || !fullCapable || rendererAtRequest !== rendererRevision) return;
      const snapshot = data?.asyncSnapshot;
      if (snapshot?.projection !== "full" || snapshot.projectionError || snapshot.version !== 1) throw new Error("Invalid full snapshot");
      const source = JSON.stringify(snapshot);
      if (Buffer.byteLength(source) > 4 * 1024 * 1024) throw new Error("Full snapshot exceeds transport bound");
      if (source !== lastFullSource) publishFull([`PI_SUBAGENT_ASYNC_JSON:${source}`]);
      lastFullSource = source;
    }).catch(() => { if (lease === generation && expectedOwner === owner()) retractFull(); })
      .finally(() => { if (fullPending === operation) fullPending = undefined; });
    fullPending = operation;
    return operation;
  };
  const refresh = () => {
    if (!current || debounce) return;
    debounce = setTimeout(() => { debounce = undefined; if (capable) void observe()?.catch(() => {}); else void fullStatus(); }, 100);
    debounce.unref?.();
  };
  const adoptCapability = data => {
    capable = data?.capabilities?.runObservation?.version === 1;
    controlCapable = data?.capabilities?.observedAgentControl?.version === 1;
    fullCapable = data?.capabilities?.asyncStatusSnapshot?.fullTree === 1;
    if (capable || !fullCapable) retractFull();
    if (!capable) retract();
    if (capable || fullCapable) refresh();
  };
  const discover = () => {
    if (!current || pingPending) return;
    const lease = generation;
    const operation = request("ping").then(data => { if (lease === generation) adoptCapability(data); })
      .catch(() => {}).finally(() => { if (pingPending === operation) pingPending = undefined; });
    pingPending = operation;
  };
  const stop = () => {
    try { retract(); retractFull(); } catch { /* Cleanup still revokes every subscription. */ }
    restoreWidget?.(); restoreWidget = undefined; ownsFull = false; rendererArgs = undefined;
    generation++;
    clearInterval(sampler); clearTimeout(debounce);
    sampler = undefined; debounce = undefined;
    for (const subscription of subscriptions.splice(0)) subscription();
    for (const query of [...pending.values()]) query.cancel();
    observePending = undefined; pingPending = undefined; fullPending = undefined; fullCapable = false;
    current = undefined; capable = false; controlCapable = false; lastSource = undefined;
  };
  pi.on("session_start", (_event, ctx) => {
    stop();
    if (ctx.mode !== "rpc") return;
    current = ctx;
    watchWidget(ctx);
    subscriptions.push(pi.events.on(READY, adoptCapability));
    subscriptions.push(pi.events.on(CHANGED, hint => {
      if (hint?.version === 1 && hint.ownerSessionUuid === owner()) refresh();
    }));
    discover();
    sampler = setInterval(() => { if (capable) void observe()?.catch(() => {}); else if (fullCapable) void fullStatus(); else discover(); }, 1000);
    sampler.unref?.();
  });
  pi.on("session_shutdown", stop);
  pi.registerCommand("minipi-subagents-observe", {
    description: "Read current subagent observations without starting work",
    handler: async (_args, ctx) => {
      if (!validContext(ctx) || !capable) throw new Error("All-run subagent observation is unavailable.");
      await observe();
    },
  });
  pi.registerCommand("minipi-subagents-inspect", {
    description: "Read the exact selected subagent target",
    handler: async (encoded, ctx) => {
      if (!validContext(ctx) || !capable) throw new Error("All-run subagent observation is unavailable.");
      if (typeof encoded !== "string" || encoded.length > 8192 || !/^[A-Za-z0-9_-]+$/u.test(encoded)) throw new Error("Invalid inspection encoding.");
      const decoded = Buffer.from(encoded, "base64url");
      if (decoded.length > 4096 || decoded.toString("base64url") !== encoded) throw new Error("Invalid inspection encoding.");
      const input = JSON.parse(decoded.toString("utf8"));
      if (!input || Object.keys(input).some(key => !["requestId", "target", "limit"].includes(key)) || !identityText(input.requestId)
          || !input.target || Object.keys(input.target).some(key => !TARGET_FIELDS.includes(key))
          || !TARGET_FIELDS.every(field => identityText(input.target[field])) || input.target.ownerSessionUuid !== owner()) throw new Error("Invalid inspection target.");
      const limit = input.limit ?? 100;
      if (!Number.isInteger(limit) || limit < 1 || limit > 200) throw new Error("Invalid inspection limit.");
      const lease = generation;
      const detail = await request("inspect", { target: input.target, limit });
      if (lease !== generation) return;
      wire(DETAIL_KEY, "MINIPI_SUBAGENTS_INSPECT_JSON:", { ...detail, kind: "minipi.subagents.inspect-reply", nodeKind: detail.kind, requestId: input.requestId });
      current.ui.setWidget(DETAIL_KEY, undefined);
    },
  });
  pi.registerCommand("minipi-subagents-steer", {
    description: "Steer one exact existing child, or read its retained delivery receipt",
    handler: async (encoded, ctx) => {
      if (!validContext(ctx) || !capable || !controlCapable) throw new Error("Exact child steering is unavailable.");
      if (typeof encoded !== "string" || encoded.length > 32768 || !/^[A-Za-z0-9_-]+$/u.test(encoded)) throw new Error("Invalid child control encoding.");
      const bytes = Buffer.from(encoded, "base64url");
      if (bytes.length > 24 * 1024 || bytes.toString("base64url") !== encoded) throw new Error("Invalid child control encoding.");
      const input = JSON.parse(bytes.toString("utf8"));
      if (!input || Object.keys(input).some(key => !["requestId", "target", "message", "receiptOnly"].includes(key))
          || typeof input.requestId !== "string" || !/^[A-Za-z0-9_-]{1,128}$/.test(input.requestId)
          || !input.target || Object.keys(input.target).some(key => !TARGET_FIELDS.includes(key))
          || !TARGET_FIELDS.every(field => identityText(input.target[field])) || input.target.ownerSessionUuid !== owner()
          || typeof input.message !== "string" || Buffer.byteLength(input.message) > 8192
          || typeof input.receiptOnly !== "boolean" || (!input.receiptOnly && !input.message.trim())) throw new Error("Invalid exact child control request.");
      const lease = generation;
      let receipt;
      try {
        receipt = await request(input.receiptOnly ? "controlReceipt" : "steerObserved", { target: input.target, ...(!input.receiptOnly ? { message: input.message } : {}) }, input.requestId);
      } catch {
        receipt = { version: 1, requestId: input.requestId, target: input.target, state: "unknown", reason: "Child delivery could not be confirmed; check its receipt before sending again." };
      }
      if (lease !== generation) return;
      wire(CONTROL_KEY, "MINIPI_SUBAGENTS_CONTROL_JSON:", { ...receipt, kind: "minipi.subagents.control-reply" });
      current.ui.setWidget(CONTROL_KEY, undefined);
    },
  });
}
