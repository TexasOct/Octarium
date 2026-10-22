// Loaded by real Pi sessions; never replaces the child-session factory.
import { readFileSync, appendFileSync, existsSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { join } from "node:path";
import assert from "node:assert/strict";
import { WAKE_TEXT, validateWake } from "./wake.mjs";
export default async function scriptedProvider(pi) {
  const pins = JSON.parse(readFileSync(process.env.MINIPI_FIXTURE_PINS));
  const ai = pins.packages.find(p => p.root === pins.direct["@earendil-works/pi-ai"]);
  const { createAssistantMessageEventStream } = await import(pathToFileURL(join(ai.root, "dist/index.js")));
  const trace = event => appendFileSync(process.env.MINIPI_FIXTURE_TRACE, `${JSON.stringify({ at: Date.now(), pid: process.pid, ...event })}\n`);
  pi.on("message_end", (event, ctx) => {
    trace({ event: "sdk-message-end", sessionId: ctx.sessionManager.getSessionId(), message: event.message });
  });
  pi.on("agent_settled", (_event, ctx) => trace({ event: "sdk-settled", sessionId: ctx.sessionManager.getSessionId() }));
  let wakeContext;
  const seenWakes=new Set();
  pi.on("before_agent_start", (event,ctx)=>{
    wakeContext=event.prompt===WAKE_TEXT ? {prompt:event.prompt,sessionId:ctx.sessionManager.getSessionId(),
      notification:ctx.sessionManager.getBranch().findLast(entry=>entry.type==="custom_message" && entry.customType==="subagent-notify")} : undefined;
  });
  pi.registerProvider("minipi-offline-fixture", {
    api: "openai-completions", apiKey: "local-script-only", baseUrl: "http://network-forbidden.invalid",
    models: [{ id: "scripted", name: "Scripted offline fixture", reasoning: false, input: ["text"],
      contextWindow: 32768, maxTokens: 1024, cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 } }],
    streamSimple(model, context, options) {
      const stream = createAssistantMessageEventStream();
      void (async () => {
        const message = { role: "assistant", api: model.api, provider: model.provider, model: model.id,
          timestamp: Date.now(), content: [], stopReason: "pending", usage: { input: 0, output: 0,
            cacheRead: 0, cacheWrite: 0, totalTokens: 0, cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 } } };
        try {
          assert.equal(model.provider, "minipi-offline-fixture");
          await options?.onPayload?.({ fixture: true }, model);
          stream.push({ type: "start", partial: message });
          const text = context.messages.filter(m => m.role === "user").map(m => typeof m.content === "string" ? m.content : m.content.filter(c=>c.type==="text").map(c=>c.text).join("\n")).join("\n");
          const userTexts=context.messages.filter(m=>m.role==="user").map(m=>typeof m.content==="string"?m.content:m.content.filter(c=>c.type==="text").map(c=>c.text).join("\n"));
          let marker;
          if(userTexts.at(-1)===WAKE_TEXT) {
            const launches=readFileSync(process.env.MINIPI_FIXTURE_TRACE,"utf8").trim().split("\n").map(line=>JSON.parse(line)).filter(event=>event.event==="producer-spawn-reply");
            const ids=validateWake({...wakeContext,launches,root:process.env.MINIPI_FIXTURE_ROOT,seen:seenWakes});
            ids.forEach(id=>seenWakes.add(id));
            trace({event:"scripted-native-wake",sessionId:wakeContext.sessionId,runIds:ids});
            marker="acknowledged-native-completion";
          } else marker=text.match(/FIXTURE_TASK:(wire-[0-5]|controller|control|direct|nested|parent)/)?.[1];
          assert.ok(marker, "unrecognised input; refuse model fallback");
          trace({ event: "scripted-request", marker });
          if (["control", "direct", "nested"].includes(marker)) {
            const deadline = Date.now() + 15000;
            while (!existsSync(join(process.env.MINIPI_FIXTURE_ROOT, `release-${marker}`))) {
              if (options?.signal?.aborted) throw new Error("aborted");
              assert.ok(Date.now() < deadline, "scripted model gate deadline");
              await new Promise(r=>setTimeout(r, 10));
            }
          }
          const alreadyDelegated = context.messages.some(m => m.role === "toolResult" && m.toolName === "subagent");
          if (["direct", "controller"].includes(marker) && !alreadyDelegated) {
            const toolCall = { type: "toolCall", id: "fixture-nested-call", name: "subagent", arguments: {
              agent: "fixture", task: marker === "controller" ? "FIXTURE_TASK:control" : "FIXTURE_TASK:nested", async: false, context: "fresh", agentScope: "user" } };
            message.content.push(toolCall);
            stream.push({ type: "toolcall_start", contentIndex: 0, partial: message });
            stream.push({ type: "toolcall_delta", contentIndex: 0, delta: JSON.stringify(toolCall.arguments), partial: message });
            stream.push({ type: "toolcall_end", contentIndex: 0, toolCall, partial: message });
            message.stopReason = "toolUse";
          } else {
            const output = marker === "acknowledged-native-completion" ? "ACK_NATIVE_COMPLETION" : marker === "direct" ? "OUTLIVING_NATIVE_DESCENDANT_OUTPUT" : marker === "nested" ? "EXACT_NATIVE_GRANDCHILD_OUTPUT" : `NATIVE_${marker}_OUTPUT`;
            message.content.push({ type: "text", text: output });
            stream.push({ type: "text_start", contentIndex: 0, partial: message });
            stream.push({ type: "text_delta", contentIndex: 0, delta: output, partial: message });
            stream.push({ type: "text_end", contentIndex: 0, content: output, partial: message });
            message.stopReason = "stop";
          }
          stream.push({ type: "done", reason: message.stopReason, message }); stream.end();
        } catch (error) {
          message.stopReason = options?.signal?.aborted ? "aborted" : "error"; message.errorMessage = error.message;
          stream.push({ type: "error", reason: message.stopReason, error: message }); stream.end();
        }
      })();
      return stream;
    },
  });
}
