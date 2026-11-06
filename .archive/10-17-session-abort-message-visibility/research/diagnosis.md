# Main-session stall and cancel-dependent visibility: initial diagnosis

## Status and scope

Open P1 bug, reported on 2026-10-17 local time (2026-10-16 UTC). The operator reports that another main session is blocked and newly sent messages become visible only after Cancel. Bug registration and read-only diagnosis are complete. Runtime reproduction, root-cause confirmation, and repair remain open.

The exact affected Pi session is `octarium-106e0fbd0-18dea262563dc6e0-1`, with saved file:

```text
/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-octarium-ui--/2026-10-15T07-11-27-798Z_octarium-106e0fbd0-18dea262563dc6e0-1.jsonl
```

It is the parent of B5 continuation28, run `ad9edff6-4e32-4e73-9c6c-92fc86d83413`. The retained child session continues to append tool activity while requests for parent decisions time out. A live child and an unhealthy parent can coexist.

## Confirmed saved-trace facts

All times below are UTC on 2026-10-16. Add eight hours for the operator's local timeline; 16:xx UTC is 00:xx on October 17.

| Time | Entry / line | Observation |
| --- | --- | --- |
| 15:24:40.420 | `88e1bbec`, 2327 | A child supervisor decision request is appended to the parent. |
| 15:27:25.530 | `32f2dedf`, 2334 | Parent invokes two reads, symbol_search, and module_report. |
| 15:27:26.099–26.259 | 2335–2338 | All four matching tool results return with `isError: false`. |
| 15:54:24.958 | `65bfa36d`, 2339 | Empty assistant message: `stopReason: error`, `errorMessage: This operation was aborted`. |
| 15:54:57.444 → .449 | `8da6cb75` → `86677fee`, 2340–2341 | `请继续` followed by the same empty error; append interval 5 ms. |
| 16:03:41.677 | `06afe303`, 2342 | A later supervisor request reaches saved parent history. |
| 16:03:41.680 → .687 | `1764c472` → `8aa1d42a`, 2343–2344 | `请继续` followed by the same empty error; append interval 7 ms. |
| 16:04:29.509 → .515 | `e9464706` → `d746ebaa`, 2345–2346 | `请继续` followed by the same empty error; append interval 6 ms. |

All four errors identify `openai / gpt-6.1-sol / openai-responses`, have empty content, and report zero usage. The interval between the last tool result and the first error is 1,618.699 seconds (26m58.699s).

The four final tool results rule out an unresolved final read/search tool call in this persisted batch. There is no `bg_wait` call after that batch in the captured prefix. This does not rule out a provider/SDK wait, unpersisted hooks, or other runtime work.

There is also a cross-session delay for one matching supervisor request. Child entry `5f83fb28` (line 3535 in the retained child JSONL) invokes `contact_supervisor` at 15:58:35.525 with the text beginning “Narrow pending decision now ONLY”. Parent custom entry `06afe303` appends that same request at 16:03:41.677, 306.152 seconds later, immediately before the next saved `请继续`. The child file is the affected parent's session directory plus `4f86f41b-5796-407b-b7d8-8707f7485771/run-0/session.jsonl`. See `cross-session-notice.json` for bounded metadata. This supports investigating parent notification queuing/adoption as well as paint; it does not prove the exact queue insertion time, a Cancel event, or the same delay for ordinary user messages.

**Interpretation limits:** append intervals are not measured provider request latency or original Send-click timestamps. Zero reported usage does not establish that no provider request occurred. The error text contains “aborted,” but the structured reason is `error`, not `aborted`; it does not independently identify a user cancellation, the aborting component, or a reused AbortSignal. Saved session JSONL is not a complete RPC event log and cannot prove whether `agent_settled` was emitted, delivered, or adopted. No exact Cancel timestamp or screenshot was captured. The phrase “becomes visible” could mean the conversation, queue card, or restored editor; keep that distinction open.

## Current-source findings and implications

These are bounded observations of the current working tree, not proof of the running binary's source revision or of this incident's exact path.

1. `crates/domain/src/session/projection.rs`, `ConversationState::apply`: `MessageEnd` commits a normalized message to the timeline. `QueueUpdate` updates steering/follow-up lists and can set the phase to Queued; it does not insert a committed user message. Therefore an accepted queued input and an already-consumed conversation message are different states.
2. `crates/backend/src/sessions/service.rs`, `queue_projection`: accepted queued prompts can be exposed as queue cards using the actual host-owned request and lease. Their absence from the conversation alone does not prove loss. Whether those cards updated in this incident is unknown.
3. `crates/sessions-ui/src/ui/sessions/controller/queue.rs`, `restore_returned_queue` / `restore_queue_payloads`: Stop/clear recovery flushes the visible editor and restores returned inputs to Steer/Follow-up or idle Prompt. This is a concrete mechanism by which Cancel can make input visible again **in the editor** without proving it was newly delivered to the model.
4. `crates/backend/src/backend/queue_control.rs`: queue control starts a correlated clear phase, then advances to abort for Stop. Exact receipts and returned payloads matter; Cancel must not be treated as a transcript refresh workaround without checking these outcomes.
5. `crates/backend/src/sessions/resource/routing.rs`: `MessageEnd` can finish the failed presentation, but `AgentSettled` is the event that marks `parent_settled` and drives runtime state to Idle. An error message does not authorize fabricated runtime settlement.
6. `crates/sessions-ui/src/ui/sessions/panel/presentation.rs`, `item`: current code creates a separate MessageError atom for a failed assistant, including an empty original message. An invisible error could therefore involve event delivery, normalization/adoption, stale rendered data, or an older running build. It is not established that this code simply lacks an error row.

Relevant contracts: [pi-rpc-gui-contract.md](../../../docs/spec/architecture/pi-rpc-gui-contract.md) (command lifecycle and message failure feedback), [session-composer-transitions-contract.md](../../../docs/spec/sessions/session-composer-transitions-contract.md), and [queue-control-contract.md](../../../docs/spec/sessions/queue-control-contract.md).

## Ranked investigation branches, not confirmed causes

No deterministic live reproduction was attempted: injecting prompts or Cancel into the active parent would change its state and could affect the sole B5 writer's coordination. The diagnosis skill's reproduce/minimize phases are therefore incomplete. These branches describe the next discriminating measurements; they are not root-cause conclusions.

| Priority | Candidate | Prediction / discriminating observation |
| --- | --- | --- |
| 1 | Cancellation/error cleanup or reused cancellation state in Pi/SDK/provider integration | A fresh attempt receives an already-cancelled signal or an immediate AbortError before any new external cancel. Capture attempt ID, signal identity/state at creation, abort source and timing. A fresh attempt signal should remove this branch's signature. |
| 2 | Missing or unadopted settlement and queue progress | After failed MessageEnd, actual `get_state`, `agent_end` / `agent_settled`, host pending prompt, queue snapshots and UI runtime state disagree. Correlating a real settlement changes admission/consumption without replaying an accepted prompt. |
| 3 | Accepted queued input has no timely visible feedback, or failure publication is stale | Backend query/bootstrap contains the accepted queue or error while SessionChanged/panel does not; a later Stop/reconciliation publishes it. Compare the same lease/revision at every stage. |
| 4 | The observed post-Cancel text is recovery rather than transcript publication | `clear_queue` returns the exact input and the editor shows it after recovery, while the corresponding user `message_start/end` never occurred. This supports a queue/recovery UX issue rather than late transcript paint. |

Earlier `terminated` errors occur at 14:59:33 and 15:06:41, after which the parent does execute more tools. They are context only; no network hop, provider outage, deadlock, or common cause is inferred.

## Reproduction and fix verification to perform later

Use an isolated test session and a controllable provider/runtime stream. Retain real ordered request IDs, generation/lease, monotonic timestamps, queue snapshots, MessageStart/End, AgentEnd/Settled, and rendered queue/transcript/editor observations.

1. Hold a parent model attempt after its last tool returns; send a distinguishable input while it is busy. Assert immediate visible queued/accepted/refused status before any Cancel.
2. Fail or cancel that attempt with an empty `error / This operation was aborted` message. Verify the error is visible, and runtime controls track actual settlement.
3. After true settlement send a fresh input. Verify it does not inherit an aborted signal, and is consumed or rejected with a visible reason exactly once.
4. Separately exercise Stop with an unconsumed queued input. Distinguish returned draft from consumed transcript; assert exact text/images, no duplicate message and no replay.
5. Keep a child active across parent failure and recovery. Preserve its ownership/lifetime and show outstanding/expired supervisor requests without requiring cancellation of the parent.
6. Compare live and reopened history. Only then accept a runtime regression test and a root-cause claim.

## Evidence verification and limits

Run from the repository root:

```bash
python3 .archive/10-17-session-abort-message-visibility/research/verify-captured-trace.py
```

The script reads only the recorded parent prefix, checks its SHA-256, header identity, matching completed tool calls, final empty errors and retry pairs, and prints a bounded report. `--output <path>` writes a redacted derived receipt. It never prompts, cancels, edits saved JSONL, or calls providers. A passing result verifies this captured incident signature; it does **not** reproduce or fix the runtime/visibility bug. The separate cross-session notice observation is not included in this verifier's assertions.

No Cargo gates ran: only bug-record/evidence files were created. Production implementation and B5 task state were not changed. The generic read-only search worker failed before investigation because its configured `gpt-5.5` model returned HTTP 404 (retired); source inspection was performed directly, with no replacement implementation agent or CLI launched.
