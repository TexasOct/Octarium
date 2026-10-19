# Subagent observation contract

This records the locally implemented all-run observation boundary. Full runner,
adverse lifecycle and native desktop acceptance remain open in
[10-12-all-subagent-tracking](../../evidence/archive/2026-10/10-12-all-subagent-tracking/research/implementation-progress.md).
The current local producer is `0.77.0-minipi-observer.2`, based on upstream `v0.77.0`
commit `1ac9b964eb9cda1662507c52f5277764637daccc`. Do not attribute its new
capabilities to the unchanged published package.

## Owners and data flow

- The maintained producer owns execution facts, exact identities, routes and
  canonical artifacts. Public `observe`/`inspect` and invalidation do not enter
  execution, controls, model turns or registry reconciliation.
- `minipi-pi/src/process/subagents_bridge.ts` transports the public contract.
  The existing process lease owns a private app entry and both liveness and
  observation modules; the supervisor retains the complete lease for each worker.
- `minipi-pi/src/protocol/subagents/observation.rs` validates incoming widgets
  and command encoding. Bounds/JSON/path handling stay outside domain/UI.
- `minipi-domain/src/session/subagents/observation.rs` retains neutral facts.
  `ConversationSnapshot` carries these facts through the existing service bus
  and typed client; no separate subfield cursor or runtime owner is introduced.
- Backend resource routing admits owner/session/runtime generation before
  projection. The controller facade chooses a typed inspection target. In the
  attached typed path the backend owns discovery, dispatch, cancellation and
  deadline settlement for both protocols; it borrows the existing runtime lease.
- The existing retained Subagents Entity renders the feed across Dock and sidebar
  placements. Display row keys are not command targets.

The full read flow is producer → app bridge → Pi decode → backend resource →
domain projection → existing service snapshot/event cursor → UI resource →
retained surface. Saved index reading runs in existing saved-opening workers.

## Wire identity and compatibility

Discover `ping.capabilities.runObservation.version === 1`. The producer's event
bus remains `subagents:rpc:v1:request`, `subagents:rpc:v1:ready` and
`subagents:rpc:v1:reply:<requestId>`; observation invalidation is
`subagents:observer:v1:changed`. A hint is not an adopted snapshot.

Identity is the complete `(ownerSessionUuid, providerId, runId, nodeId)` tuple.
An inspection target adds the producer epoch. Never join by agent name, session
path, label, workflow key or parsed Fleet/display row ID. Nested declared parents
must match their containing nodes. Same-name children remain distinct. Detach
does not allocate another execution; an evidenced predecessor is a different
attempt.

Dedicated widget channels:

| Widget | Prefix | JSON kind |
| --- | --- | --- |
| `minipi-subagents` | `MINIPI_SUBAGENTS_JSON:` | `minipi.subagents.snapshot` |
| `minipi-subagents-inspect` | `MINIPI_SUBAGENTS_INSPECT_JSON:` | `minipi.subagents.inspect-reply` |

Decode these before legacy async-v1. Prefer the new owner feed once available;
keep the old async decoder and old inspection command for a legacy producer.
Compatible unknown JSON fields survive exact live detail source retention.

The bridge observes at a bounded cadence and coalesces invalidation. Failure or
capability loss retracts live freshness; recovery can republish the same revision.
Shutdown/replacement revokes listeners and pending requests. Detail publish and
retraction do not discard the retained correlated reply.

## Admission and retention

The controller's `SubagentInspectionTarget` chooses the protocol without parsing
display IDs. Live admission requires an already-running matching generation,
open owner resource, no registration/retirement barrier, current epoch and exact
node membership. Recheck immediately before transport admission. The existing
`InspectSubagent` command/result retain their legacy payload. Observation uses
`InspectSubagentObservation` / `ObservationInspectionDispatched`, sharing the
backend's pending-discovery owner and `CancelSubagentInspection` withdrawal.
The UI validates the original typed request and current lease on completion.
Fresh command discovery must identify the actual extension command. New targets use
`/minipi-subagents-inspect <unpadded-base64url-json>`; arbitrary separators in
opaque IDs remain data.

No inspection starts a dormant runtime, submits a model turn, changes drafts or
queues, or installs a launcher. Selection change and close cancel discovery;
late replies cannot replace a newer selected request. Backend rejects foreign
owners before projection. Domain rejects lower revisions within an epoch and
retired epochs, clears old details on replacement and retains eight inspections.

Disconnect marks freshness and retains the producer's execution state. A former
`running` node must not become `complete`/`stopped` solely because transport ended.
Stop live animation for last-known/disconnected rows. Observation counts, history,
visible nodes and inspector timers have **no retirement authority**. Existing
registered liveness controls process retention, including hidden work.

## Bounds and field evidence

Producer display caps are 50 roots, 1,024 nodes, depth 16 and 60 KiB JSON. Native
frames are capped at 64 KiB; identity/epoch fields and counters are validated.
Counter values stay in the JavaScript safe-integer range; presentation additions
use saturation rather than trusting incoming omission sums.
Optional timestamps are nonnegative safe-integer milliseconds. Filesystem
`mtimeMs` can be fractional: the producer floors a finite valid value and omits
invalid optional facts before encoding. Native decoding must not truncate or
accept malformed timestamps on the consumer's behalf.

Inspect accepts only an exact target and limit 1–200. Task, transcript and output
have independent availability, truncation and errors. A transcript failure must
not erase authored task/output evidence. Forked parent messages are not inferred
to be a delegated task. Raw live Copy uses the exact received widget JSON.

Canonical child execution receipts may arrive after a composite workflow receipt.
Preserve identity and prefer execution-owned references; retain at most two
producer-assigned alternatives when both refer to the observed execution. Never
guess filenames from report labels or promote pending result payloads. Validate
payload owner/run ID, regular-file bounds and canonical result scope; rejected
symlinks retain independent task evidence.

Normal delivery can consume the one-shot pending/public result payload. Each
async execution step retains its own `SingleResult.artifactPaths.outputPath` as
`status.steps[].outputFile`, through the summary and tracker to observation
artifacts. This applies to sequential, static parallel and dynamic parallel
steps. A new attempt clears the previous pointer before running. Inspect reads
the registered step artifact with the existing bounded, no-follow file adapter;
it must not substitute an aggregate job output pointer or derive output from
transcript text. A missing referenced file is unavailable for that field and
does not erase another step's output. Replay readers that prune expired records
or result locators that promote pending payloads are forbidden in observation.

## Dormant saved history

The producer's version-1 index is
`<parent-session-directory>/subagent-artifacts/observer/<owner>/index-v1.json`.
It is an observation cache, not execution authority. The native saved reader uses
exact parent ownership, canonical index containment, no-follow regular-file reads
and a 1 MiB cap. It opens no referenced transcript/output/result file.

Restore the bounded tree and inline task/output as last-known with zero live
executions. Invalid observer history does not reject valid Pi conversation
history. Late hydration cannot replace a live feed. Dormant selection/refresh
reads inline cache with no Pi query. Unsupported full transcript/artifact history
stays an open capability. Saved Raw detail is the serialized artifact entry,
distinct from byte-exact live RPC source. Box observation history inside
`SavedHistory` so asynchronous opening envelopes do not become oversized variants.

## Verification boundaries

Required checks include source-pinned producer tests, actual native scripted
children through public RPC, app-bridge frames through the Rust decoder, backend
owner/generation routing, controller refusal/rechecks, retained GPUI pointer/Copy
and dormant history tests. The native frame receipt test is explicitly ignored
in ordinary runs and must be executed with its fixture/receipt for an acceptance claim.

Virtual GPUI scenes and scripted native sessions do not establish desktop
compositor/system-input acceptance. `coverage.complete` remains false until the
whole required matrix passes. Preserve original failed receipts and full-suite
failures; a scoped pass is not a full UI PASS. Do not silently install the fork,
change global settings or approve project trust. Integration must preserve the
primary checkout's newer concurrent work.

## Scenario: workspace browser and exact Agent Dock control

### 1. Scope / trigger

Current-workspace main Dock conversations share one selector: “All conversations”
and sessions with an exact `WorkspaceTabKey::Session` registration or current
saved main-tab slot. Intersect that presence with active-workspace membership.
Retained resources and `Subagents`/`Agent` tabs alone do not qualify. The same
`subagent_sources` projection bounds All-scope history hydration. Do not
substitute agent/workflow category filters or load every workspace-owned session.
The browser scope survives main conversation selection; removing its main tab
withdraws the named choice without selecting a neighbouring session. Reopening
that main tab restores eligibility. A docked session with no agent tree still
exposes the browser entry. Aggregate groups identify their owning session;
dormant history loads through `open_retained` without starting Pi or mounting
another conversation Stream.

All-conversation content renders only sources whose retained surface has actual
child run rows. Empty, unavailable and not-yet-populated sources do not create
placeholder groups in this aggregate; explicitly selecting such a conversation
keeps its normal loading/empty/error presentation. Main-tab eligibility and the
selector's named choices are unchanged. The browser observes source surfaces so
the first arriving run adds a group and removing all runs removes it without a
scope change or source replacement. Group titles normalize hard line breaks and
truncate to a single line while retaining the original accessible value.

The retained `SubagentsBrowser` owns one toolbar across Dock and sidebar hosts.
The selector starts at the left and flexes with `min_w_0`; placement and
close actions remain in a nonshrinking row to the right. Use `spacing::SM` (8 px)
once for toolbar padding and for both selector/action and inter-button gaps.
Placement transfer updates the toolbar's captured owner/placement while keeping
the existing selector, scope and scroll. Host composition must not add a second
toolbar above the browser. Auxiliary-only restored owners remain retained, but
are not offered as selectable main conversations.

### 2. Signatures

`WorkspaceTabKey::Agent { session_id, identity }` and `MiniPiAgentPanel` identify a
Dock view. Its payload is `{kind:"agent", sessionId, identity}`; the nested identity
contains only ownerSessionUuid/providerId/runId/nodeId. Owner must equal sessionId.
Epoch, control routes, drafts and runtime leases are never restored from this wire.

`Command::SteerSubagentObservation { lease, request }` returns
`CommandResult::ChildSteeringDispatched { lease, request }` on extension transport
dispatch. Producer acceptance is a separate `ObservationControlReceipt`, carried
by `ObservationEvent::Control`, not that dispatch completion.

### 3. Contracts

Discover `ping.capabilities.observedAgentControl.version === 1`.
`/minipi-subagents-steer <base64url-json>` carries requestId, full target plus epoch,
message, and boolean receiptOnly. Text is nonblank, UTF-8 ≤8 KiB; the encoded JSON
is ≤24 KiB and the actual RPC frame is bounded. Receipt IDs match
`[A-Za-z0-9_-]{1,128}`. Dedicated widget `minipi-subagents-control`, prefix
`MINIPI_SUBAGENTS_CONTROL_JSON:`, kind `minipi.subagents.control-reply` carries
version/requestId/target/state/reason.

Backend and UI inspection maps key by `(SessionId, requestId)`. At most four
discoveries per owner and 256 total may remain pending. Completed UI dispatch
records are bounded and may be removed to admit a new reader. A view cancels only
its own inspection. Runtime/session teardown invalidates all owner inspections.
Prompt-shaped extension transport registers `subagent-command` host receipts,
preventing parent draft/queue mutation handling.

### 4. Validation and error matrix

| Condition | Result |
| --- | --- |
| Foreign workspace/session, retired lease, stale epoch or missing node | Refuse before dispatch |
| Terminal/history/disconnected/external target or missing controls | Readable detail; input unavailable |
| Empty/malformed/oversized text | Refuse; retain draft |
| Same ID + same exact target/text | Original producer receipt; no second send |
| Same ID + changed target/text, or full receipt ledger | Refuse; no write |
| Supervisor ask waiting | Refuse; no implicit answer |
| Unknown transport outcome | Keep original ID/draft; disable new send |
| Receipt query failure | Keep prior uncertainty; never convert it to proof of no send |

### 5. Good/base/bad cases

Good: two same-name executions have separate Agent keys, drafts and inspectors;
an accepted receipt clears text only when the current draft still exactly equals
its sent text. Base: a saved Agent tab restores read-only inline evidence without
a runtime. Bad: parsing `child:0` as executor index, choosing a neighbour after
owner removal, or applying a late reply to a new view/epoch.

### 6. Tests required

Check producer callback/inbox uniqueness, exact text consumption, supervisor and
settlement refusal; backend admission and pre-dispatch lease/epoch checks;
independent typed readers/cancellation; GPUI real input, repeated Send, edited
draft preservation, unknown receipt reads, terminal disabled input, exact Dock
reuse/restore/close, current workspace filtering and locale propagation.
`selector_tracks_only_main_dock_tabs_and_all_scope_skips_undocked_history`
checks retained, Agent-only, Subagents-only and unopened owners, main-tab
removal/reopening, preserved scope/draft and zero runtime starts.
`pending_main_dock_tab_is_eligible_for_history_hydration_without_runtime`
covers a current restored Session placeholder. Placement tests exercise the
combined toolbar and reachable buttons in Dock and sidebar hosts;
virtual bounds do not establish desktop compositor pixels.
`all_conversations_hides_empty_groups_and_updates_when_runs_arrive` verifies empty
group filtering, live appearance/removal, long and multiline title containment,
preserved scope and zero runtime starts.
Run `actual_native_child_control_frames_keep_exact_receipt_and_grant_no_liveness`
explicitly with `MINIPI_NATIVE_CONTROL_EVIDENCE`; ordinary ignored tests are not
native acceptance. Virtual-window and offline SDK receipts are separate from
desktop acceptance.

### 7. Wrong vs correct

Wrong: Agent Send calls parent `submit_prompt`, legacy `steer`, broad reconciliation
or automatic recovery. Correct: an explicit typed command checks the original
owner/lease/epoch/execution and calls only the existing child callback or inbox.
Closing a Dock view cancels read work only; it neither stops the child nor cancels
an accepted steer nor grants process keepalive authority. Model/thinking and
parent queues remain controlled by their original owner.

## Scenario: simplified inspector and child conversation

### 1. Scope / trigger

The selected tree row's lower inspector shows Task only. Transcript, Output and
Raw data are no longer tabs. An observed Agent leaf offers the text-labelled
“打开对话” / “Open conversation” action. Run/workflow/host wrappers and legacy rows
without an exact observation identity do not invent a child target.

### 2. Signatures

`minipi_sessions_ui::render_subagent_stream(id: &str,
inspection: &ObservationInspection, locale: SupportedLocale, cx: &App) -> AnyElement`
is a read-only renderer beside the existing Stream Markdown code. Workspace UI
retains the Agent Dock surface, scroll, polling, input and control receipts.

### 3. Contracts

The button routes through `open_agent_panel` and reuses `WorkspaceTabKey::Agent`.
The child view renders returned structured messages directly, with user bubbles,
assistant Markdown and attributed tool messages. Structured messages take
precedence over an alternative plain transcript for both display and Copy.
Plain transcript fallback remains literal. Without a transcript, label the
history limitation and show available task/output separately; never fabricate
messages from final output or delivery receipts. Truncation and field errors
remain visible. During a correlated refresh, retain the last reply until the new
reply arrives, including unrelated resource notifications between the two.

### 4. Validation and error matrix

| Condition | Behavior |
| --- | --- |
| Reopen the same child | Focus its existing Dock surface and draft |
| Same name, different full identity | Separate Dock surfaces and document namespaces |
| Terminal/disconnected or missing control capability | Readable conversation evidence; no steer admission |
| No full historical transcript | Explicit limitation, available task/output only |
| Close child Dock | Withdraw reads only; preserve child execution and accepted steering |

### 5. Good/base/bad cases

Good: render bounded producer-returned messages with the existing Markdown
selection implementation and a view-specific namespace. Base: saved output is
readable with an explicit unavailable-history notice. Bad: create a parent
SessionPanel or start a replacement runtime to make a child view look active.

### 6. Tests required

`minipi-sessions-ui/tests/subagent_stream.rs` uses normal-library production
rendering under stock Root: pointer/keyboard source Copy, tool attribution and
history-to-message refresh. Workspace tests cover the actual Open conversation
button and exact Dock reuse. Existing close/steering tests remain required;
the current extracted workspace library test target has unresolved legacy
private-controller/handle references, so its compile failure must not be reported
as a passing Dock/control regression run.

### 7. Wrong vs correct

Wrong: poll clears the visible transcript on each unrelated resource update, or
the child input calls parent Send. Correct: adopt only a correlated new reply,
observe the child draft for button refresh, and retain exact child steering with
its original receipt and lifecycle owners.
