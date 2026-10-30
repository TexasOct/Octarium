import { createConnection } from "node:net";
import { randomUUID } from "node:crypto";

const MAX_FRAME = 512 * 1024;
const MAX_HISTORY = 256 * 1024;
const MAX_MESSAGE = 128 * 1024;
const bytes = (value) => Buffer.byteLength(JSON.stringify(value));

/** One bounded latest frame survives backpressure and a bounded graceful close. */
export function latestWriter(connection) {
  let pending,
    blocked = false,
    closing = false,
    ended = false,
    closeTask;
  const drain = () => {
    if (ended || connection.destroyed || !connection.writable || blocked)
      return;
    if (pending !== undefined) {
      const source = pending;
      pending = undefined;
      try {
        blocked = !connection.write(source);
      } catch {
        connection.destroy();
        return;
      }
    }
    if (closing && pending === undefined) {
      ended = true;
      connection.end();
    }
  };
  connection.on("drain", () => {
    blocked = false;
    drain();
  });
  connection.on("connect", drain);
  return {
    push(source) {
      if (!closing && !ended) {
        pending = source;
        drain();
      }
    },
    close() {
      if (closeTask) return closeTask;
      closeTask = new Promise((resolve) => {
        if (connection.destroyed) {
          resolve();
          return;
        }
        // This referenced deadline and returned promise are intentional: native
        // runners may explicitly exit immediately after awaited shutdown hooks.
        const deadline = setTimeout(() => {
          connection.destroy();
          resolve();
        }, 200);
        connection.once("close", () => {
          clearTimeout(deadline);
          resolve();
        });
        closing = true;
        drain();
      });
      return closeTask;
    },
  };
}

/** Observe this Pi session only. No plugin imports, model messages or controls. */
export default function childObserver(pi, grant) {
  let socket,
    current,
    timer,
    sequence = 0,
    capture,
    messageSequence = 0,
    assistantKey;
  let state = "paused",
    live = new Map(),
    history,
    omitted = false,
    writer;
  const lost = new Map(),
    completedTools = new Map();
  const loss = (key, canonicalId) => {
    if (lost.has(key) || lost.size < 200) lost.set(key, canonicalId);
    else omitted = true;
  };
  const on = (name, handler) =>
    pi.on(name, async (...args) => {
      // Optional diagnostics must never veto model/execution lifecycle hooks.
      try {
        await handler(...args);
      } catch {
        omitted = true;
      }
    });
  const snapshotHistory = () => {
    const entries = current.sessionManager.getBranch();
    const selected = [];
    let size = 0,
      earlier = false;
    for (let index = entries.length - 1; index >= 0; index--) {
      const entry = structuredClone(entries[index]),
        length = bytes(entry);
      if (selected.length >= 200 || size + length > MAX_HISTORY) {
        earlier = true;
        break;
      }
      size += length;
      selected.unshift(entry);
    }
    history = {
      version: 1,
      sessionId: current.sessionManager.getSessionId(),
      leafId: current.sessionManager.getLeafId(),
      entries: selected,
      truncated: {
        earlier,
        oversizedRecords: 0,
        malformedRecords: 0,
        partialRecords: 0,
      },
    };
    const committed = new Set(selected.map((entry) => entry.id));
    for (const [key, id] of lost) if (id && committed.has(id)) lost.delete(key);
  };
  const flush = () => {
    clearTimeout(timer);
    timer = undefined;
    if (!current) return;
    const frame = {
      version: 1,
      token: grant.token,
      owner: grant.owner,
      capture,
      sessionId: current.sessionManager.getSessionId(),
      sequence: ++sequence,
      state,
      history,
      messages: [...live.values()],
      ...(omitted || lost.size
        ? {
            contentLoss: {
              canonicalIds: [...new Set([...lost.values()].filter(Boolean))],
              unidentified: omitted || [...lost.values()].some((id) => !id),
            },
          }
        : {}),
    };
    let source = JSON.stringify(frame);
    if (Buffer.byteLength(source) > MAX_FRAME) {
      frame.messages = [];
      frame.contentLoss = { canonicalIds: [], unidentified: true };
      source = JSON.stringify(frame);
    }
    // At most one pending absolute snapshot, plus the socket's bounded queue.
    if (Buffer.byteLength(source) <= MAX_FRAME) writer?.push(source + "\n");
  };
  const schedule = () => {
    if (!timer) {
      timer = setTimeout(() => {
        try {
          flush();
        } catch {
          omitted = true;
        }
      }, 40);
      timer.unref?.();
    }
  };
  const retain = (key, value) => {
    // Map insertion order is recency, not first-seen order. Never evict an
    // active assistant merely because tools updated after its first delta.
    lost.delete(key);
    live.delete(key);
    live.set(key, value);
    const committed = new Set(history?.entries.map((entry) => entry.id));
    while (live.size > 32 || bytes([...live.values()]) > MAX_HISTORY) {
      const reconciled = [...live].find(
        ([id, slot]) =>
          id !== key && slot.canonicalId && committed.has(slot.canonicalId),
      );
      const evicted = reconciled?.[0] ?? live.keys().next().value;
      const slot = live.get(evicted);
      live.delete(evicted);
      if (!slot?.canonicalId || !committed.has(slot.canonicalId))
        loss(evicted, slot?.canonicalId);
    }
  };
  const message = (key, value, phase, canonicalId) => {
    const rawMessage = structuredClone(value);
    if (bytes(rawMessage) > MAX_MESSAGE) {
      loss(key, canonicalId);
      live.delete(key);
      return;
    }
    const text =
      typeof value.content === "string"
        ? value.content
        : (value.content ?? [])
            .filter(
              (block) => block.type === "text" || block.type === "thinking",
            )
            .map((block) => block.text ?? block.thinking ?? "")
            .join("\n");
    retain(key, {
      key,
      role: value.role,
      kind: value.role === "toolResult" ? "toolResult" : "text",
      text,
      phase,
      rawMessage,
      ...(value.role === "toolResult"
        ? {
            toolCallId: value.toolCallId,
            name: value.toolName,
            isError: !!value.isError,
          }
        : {}),
      ...(canonicalId ? { canonicalId } : {}),
    });
  };
  const stop = () => {
    clearTimeout(timer);
    timer = undefined;
    if (current) {
      try {
        flush();
      } catch {}
    }
    // The connection-local writer retains its final pending frame even after
    // a new session has replaced these closure variables.
    const closed = writer?.close();
    writer = undefined;
    socket = undefined;
    current = undefined;
    live.clear();
    history = undefined;
    return closed;
  };
  on("session_start", async (_event, ctx) => {
    await stop();
    if (!grant?.endpoint || !grant?.token || !grant?.owner) return;
    current = ctx;
    capture = randomUUID();
    sequence = 0;
    messageSequence = 0;
    assistantKey = undefined;
    state = "paused";
    omitted = false;
    lost.clear();
    completedTools.clear();
    snapshotHistory();
    const connection = createConnection(grant.endpoint);
    socket = connection;
    writer = latestWriter(connection);
    connection.unref();
    connection.on("error", () => connection.destroy());
    connection.on("connect", () => {
      if (socket === connection) {
        try {
          flush();
        } catch {}
      }
    });
  });
  on("agent_start", () => {
    if (current) {
      state = "running";
      schedule();
    }
  });
  on("message_start", (event) => {
    if (current && event.message.role === "assistant")
      assistantKey = `assistant:${++messageSequence}`;
  });
  on("message_update", (event) => {
    if (current) {
      assistantKey ??= `assistant:${++messageSequence}`;
      message(assistantKey, event.message, "streaming");
      schedule();
    }
  });
  on("message_end", (event) => {
    if (current && event.message.role === "assistant") {
      assistantKey ??= `assistant:${++messageSequence}`;
      message(assistantKey, event.message, "complete");
      schedule();
    }
  });
  on("tool_execution_update", (event) => {
    if (!current || completedTools.has(event.toolCallId)) return;
    const toolEvent = structuredClone(event);
    if (bytes(toolEvent) > MAX_MESSAGE) {
      loss(`tool:${event.toolCallId}`);
      return;
    }
    retain(`tool:${event.toolCallId}`, {
      key: `tool:${event.toolCallId}`,
      role: "toolResult",
      kind: "toolResult",
      text: "",
      phase: "streaming",
      toolCallId: event.toolCallId,
      name: event.toolName,
      toolEvent,
    });
    schedule();
  });
  on("turn_end", (event) => {
    if (!current) return;
    // Public persistence receipts, never text/time/object matching. Use the
    // actual committed envelope, including changes made by other extensions.
    const committed = new Map(
      current.sessionManager.getBranch().map((entry) => [entry.id, entry]),
    );
    const assistant = committed.get(event.messageEntryId);
    if (
      assistant?.type === "message" &&
      assistant.message?.role === "assistant"
    ) {
      assistantKey ??= `assistant:${++messageSequence}`;
      message(assistantKey, assistant.message, "complete", assistant.id);
    }
    // Receipt arrays may omit unresolved results. Materialize each actual
    // receipt-backed result, even if the parallel event omits its result body.
    for (const id of event.toolResultEntryIds ?? []) {
      const entry = committed.get(id);
      if (entry?.type === "message" && entry.message?.role === "toolResult") {
        const toolId = entry.message.toolCallId;
        completedTools.delete(toolId);
        completedTools.set(toolId, id);
        while (completedTools.size > 200)
          completedTools.delete(completedTools.keys().next().value);
        message(`tool:${toolId}`, entry.message, "complete", id);
      }
    }
    snapshotHistory();
    schedule();
  });
  on("agent_settled", () => {
    if (current) {
      state = "paused";
      snapshotHistory();
      flush();
    }
  });
  on("session_shutdown", stop);
}
