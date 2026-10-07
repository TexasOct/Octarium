# Handle Pi information stream events

## Goal

Present a readable Pi conversation after startup, reconnect, and live streaming. Known session entries must follow Pi's visibility rules instead of appearing as `Unknown Pi event`, and prompt/tool checkpoint messages must not expose raw runtime context in the normal transcript.

## User value

- A reopened session reads like the conversation the user saw in Pi, without protocol noise at the top.
- Model, reasoning, extension, and session metadata remain available through an intentional UI surface instead of raw JSON fallbacks.
- Background subagents and tasks keep their real lifecycle after the launch tool call returns, so "started" is not mistaken for "completed".
- New Pi entry types remain inspectable without breaking later history or live events.

## Confirmed facts

- Live stdout already passes through the typed decoder in `src/pi/protocol.rs`; documented RPC lifecycle, message, tool, queue, retry, compaction, bash, and extension UI events have typed variants with a raw fallback.
- Historical `get_entries` responses bypass that decoder. `apply_entries` in `src/app.rs:1844` handles only `message`, `branch_summary`, and `compaction`; every other entry becomes `TimelineItem::Unknown`.
- Pi's documented session entries also include `model_change`, `thinking_level_change`, `usage`, `custom`, `custom_message`, `label`, and `session_info`.
- Pi defines `usage` and `custom` as non-conversation state. Usage entries are hidden from Pi's conversation tree.
- Pi defines `custom_message.display` as the conversation visibility flag. `display: false` messages participate in model context but are hidden from the user transcript.
- Persisted system messages are prompt and tool checkpoints. They contain named prompt sections, tool declarations, and later patches; they are state reconstruction data rather than ordinary user-facing conversation messages.
- `normalize_message` in `src/pi/protocol.rs:483` currently retains the raw message but does not project `display` or a transcript visibility policy.
- The current unknown renderer in `src/app.rs:1385` uses the generic label `Unknown Pi event` and expands to raw JSON.
- The current reducer marks every `tool_execution_end` activity succeeded. That is incorrect for detached work whose launch tool returns before the child process or agent reaches a terminal state.
- The installed background-task extension returns a structured `details.task` snapshot from launch and status tools. It later emits a visible `background-task-notification` custom message whose `details` contain the same task ID and a terminal snapshot.
- The installed subagent extension returns `details.status: "background"` and `details.agentId` from detached `Agent` calls. It later emits a visible `subagent-notification` custom message keyed by the same agent ID; grouped notifications carry additional agents in `details.others`.
- Background task IDs and subagent IDs are stable correlation keys across launch, status, terminal notification, and result or log retrieval.
- No tests currently exercise historical `get_entries` projection, system-message visibility, or `custom_message.display`.

## Requirements

### R1. One historical-entry projection boundary

- Move `get_entries` interpretation out of ad hoc UI parsing into a typed session-entry projection boundary shared by history loading and tests.
- Preserve entry identity, parent identity, append order, timestamp, and raw payload where present.
- Advance the durable history cursor for every entry with an ID, including entries that do not create a timeline item.
- Keep `leafId` authoritative after a full or incremental response.

### R2. Pi-compatible visibility

- Do not add persisted `system` messages to the normal transcript. Retain enough raw data for local diagnostics and future prompt-state features.
- Do not create timeline items for `usage` or extension `custom` state entries.
- Do not create timeline items for `session_info` or `label`; project them into session metadata when the current UI owns a matching field, otherwise retain them as recognized metadata.
- Normalize `custom_message` into the existing custom-message representation. Render it only when `display` is `true`; retain but hide it when `display` is `false`.
- Continue rendering user, assistant, tool result, bash execution, branch summary, and compaction summary content in append order.

### R3. State-change presentation

- Recognize `model_change` and `thinking_level_change` as typed state changes rather than unknown events.
- Update the owning session's latest model and thinking-level state when these entries are loaded incrementally or in a full history response.
- Render each model or thinking-level change as a compact timeline marker while retaining the raw entry for diagnostics.

### R4. Detached activity adapters

- Recognize structured background-task snapshots from launch results, `bg_status` results, and `background-task-notification` messages without depending on one exact tool name.
- Recognize detached subagent launches and `subagent-notification` messages, including every member of a grouped notification.
- Correlate each detached activity by the extension's stable task or agent ID. Keep the initiating tool-call ID as source metadata, not as the long-running activity identity.
- Represent queued, running, completed, failed, killed or stopped, aborted, and interrupted states without collapsing them into generic tool success.
- A successful launch tool result must leave detached work running or queued. Only a structured terminal snapshot or notification may mark it completed, failed, killed, stopped, or aborted.
- Repeated launch, status, and notification payloads for the same external ID must update one activity item rather than append duplicates.
- Retain detached activity kind, label, external ID, current state, provenance, and the latest structured details in the owning session, including completed and failed work. The later accepted Session Stream R12/AC10 decision hides the existing shelf while preserving this data and its updates; that task owns subsequent activity presentation.
- Render terminal background notifications as compact, purpose-built timeline markers rather than exposing their XML-like message body as ordinary custom-message text.
- Reconstruct known detached activity state from historical tool results and custom notifications when a session is reopened.
- Preserve generic tool behavior for tools that do not match a validated detached-activity payload shape.

### R5. Honest unknown fallback

- Reserve the unknown timeline fallback for genuinely unsupported entry or event types.
- Label the fallback with the raw `type` when available, keep it collapsed by default, and preserve formatted local JSON for inspection.
- A malformed or unknown entry must not stop later entries from being projected.
- Unsupported live RPC events must continue to use the existing lossless fallback.

### R6. Resync behavior

- Rebuilding a selected session from `get_entries` must not duplicate timeline items or leak stale projection state.
- Incremental `get_entries { since }` responses must apply the same normalization and visibility rules as a full history load.
- Live streaming behavior, tool correlation, queues, retries, compaction, and extension dialogs must remain unchanged.

### R7. Regression coverage

- Add a realistic `get_entries` fixture containing system, user, assistant, model change, thinking-level change, usage, custom, hidden and visible custom messages, label, session info, branch summary, compaction, and an unknown future entry.
- Test that known metadata does not render as `Unknown Pi event`.
- Test that system and `display: false` custom messages are absent from the normal transcript while later visible messages remain ordered.
- Test that a genuine unknown entry remains inspectable and does not block later entries.
- Test full-load and cursor-based incremental projection through the same boundary.
- Add fixtures for a background-task launch, status refresh, and terminal notification sharing one task ID.
- Add fixtures for detached subagent launch and individual and grouped completion notifications sharing agent IDs.
- Test that launch-tool completion does not prematurely mark detached work completed and that repeated status payloads do not duplicate activity items.

### R8. Extension notification severity

- Preserve `extension_ui_request.notifyType` as typed `Info`, `Warning`, `Error`, or forward-compatible unknown severity instead of flattening it into diagnostic text.
- Project extension notifications into a dedicated timeline variant rather than `TimelineItem::Diagnostic`.
- Render normal info notifications as compact low-emphasis rows, warnings as restrained warning rows, and errors as error treatment.
- Reserve the red Diagnostic block for actual malformed records, runtime failures, extension errors, stderr failures, and other error paths.
- Do not copy ordinary extension notifications into the global application-error banner.
- Preserve the original notification message and unknown severity string for local inspection and compatibility.

## Constraints

- Pi session JSONL remains read-only. All behavior is derived from RPC responses or existing files.
- Raw prompt sections, tool declarations, and hidden custom context remain local and must not appear in the normal transcript.
- Unknown values remain recoverable; compatibility work must not replace lossless fallbacks with silent drops.
- Detached-activity recognition must use validated structured fields, not string parsing of tool prose or notification XML.
- The change stays within event/session normalization, conversation and activity state, and timeline rendering. It must not expand into session-tree navigation or model configuration controls.

## Out of scope

- Editing Pi system prompt sections or tool declarations.
- Exposing usage analytics, cost dashboards, labels, or extension custom-state viewers.
- Full session-tree and abandoned-branch navigation.
- Adding model or thinking-level controls.
- Direct GUI invocation of extension tools such as `bg_status`, `bg_logs`, `get_subagent_result`, or `steer_subagent` through synthetic prompts.
- Parsing human-readable tool-result text when an extension does not provide structured lifecycle details.
- Redesigning retry, compaction, queue, or extension-dialog handling.

## Acceptance Criteria

- [x] Reopening the session shape shown in the reported screenshot produces no `Unknown Pi event` rows for documented Pi entry types.
- [x] Persisted system prompt/tool checkpoints and hidden custom messages do not appear in the normal transcript.
- [x] Visible custom messages, ordinary messages, branch summaries, and compaction summaries retain append order.
- [x] Model and thinking-level entries update current session state and render as compact timeline markers.
- [x] A detached background task remains queued or running after its launch tool ends, then updates one activity item when status or terminal snapshots arrive.
- [x] A detached subagent remains queued or running after its `Agent` tool ends, then updates one activity item when individual or grouped completion notifications arrive.
- [x] Reopening a session reconstructs known detached task and subagent terminal states without showing raw notification markup.
- [x] Generic tools still follow the existing tool-call lifecycle when no detached-activity adapter matches their structured result.
- [x] A truly unknown entry remains available in a collapsed fallback labeled with its type, and later entries still render.
- [x] Full and incremental `get_entries` responses use the same typed projection and do not duplicate existing timeline items.
- [x] Focused history-projection tests pass alongside the existing protocol, domain, and runtime suites.
- [x] `cargo fmt --check`, `cargo check`, `cargo test`, and `cargo clippy --all-targets -- -D warnings` pass.
- [x] Extension info notifications render as compact informational rows rather than red Diagnostic blocks or global error banners.
- [x] Extension warning and error notifications retain distinct typed severity and matching presentation.
- [x] Existing diagnostics, malformed records, runtime failures, and extension errors remain error-styled.

## Notes

- Pi documentation consulted: `docs/session-format.md`, `docs/sessions.md`, `docs/rpc.md`, `docs/compaction.md`, and the relevant display settings in `docs/settings.md` from the installed Pi package.
- The 2026-10-04 completion review links the final reducer follow-up to specific passing tests and matching source fingerprints. See `research/completion-review.md`. The historical shelf presentation was superseded by the user's recorded decision in `09-27-polish-m3-session-stream`; the event/state contract remains verified.
