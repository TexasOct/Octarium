# Subagent observation contract

[Session contracts](README.md) · [Spec index](../README.md)

This records the locally implemented all-run observation boundary. Full runner,
adverse lifecycle and native desktop acceptance remain open in
[10-12-all-subagent-tracking](../../evidence/archive/2026-10/10-12-all-subagent-tracking/research/implementation-progress.md).
The current adoption target is stock `pi-subagents 0.83.1` plus the guarded
observation-only adapter `crates/pi/assets/patch-pi-subagents-monitoring-current.mjs`
(the root `scripts/` installer is a CLI forwarding entrypoint).
Keep the current producer version: do not downgrade to apply the historical
`0.81.0` full-tree/history patch. The old `0.81.0` adapter and
`0.77.0-minipi-observer.2` fork remain compatibility evidence, not current adoption
targets. Neither an unchanged published package nor an already-running Pi process
has the new monitoring capability merely because MiniPi was rebuilt.

## Owners and data flow

- The maintained producer owns execution facts, exact identities, routes and
  canonical artifacts. Public `observe`/`inspect` and invalidation do not enter
  execution, controls, model turns or registry reconciliation.
- `crates/pi/assets/subagents_bridge.mjs` transports the public contract.
  The existing process lease owns a private app entry and both liveness and
  observation modules; the supervisor retains the complete lease for each worker.
- `pi/src/protocol/subagents/observation.rs` validates incoming widgets
  and command encoding. Bounds/JSON/path handling stay outside domain/UI.
- `domain/src/session/subagents/observation.rs` retains neutral facts.
  `ConversationSnapshot` carries these facts through the existing service bus
  and typed client; no separate subfield cursor or runtime owner is introduced.
- Backend resource routing admits owner/session/runtime generation before
  projection. The controller facade chooses a typed inspection target. In the
  attached typed path the backend owns discovery, dispatch, cancellation and
  deadline settlement for both protocols; it borrows the existing runtime lease.
- The existing retained Subagents Entity renders the feed across Dock and sidebar
  placements. Display row keys are not command targets.

Active transport crosses `minipi_agent::SubagentObserver`, independently of passive
`SubagentEvents`. Pi exposes the optional port and normalizes bounded discovery
into typed capabilities; an absent port or missing discovered operation refuses
active work without suppressing passive facts. Legacy run/child IDs, observed
identity/epoch, original request ID, limits and receipt-only uncertainty probes
cross this seam unchanged. Dispatch receipts remain distinct from producer
acceptance/delivery receipts. Boxed composition preserves `None`; reserved
composition checks its current execution claim before every active send.

Pi normalizes child messages, tool execution events and adjacent producer blocks
before adoption. Domain retains typed message/execution evidence and explicit
child source locators alongside raw envelopes for Source/Copy. Those typed fields
are never deserialized from producer JSON. Backend does not reparse raw source to
discover paths/capabilities; UI does not decode messages, tools or history records.
Typed history IDs select active ancestry without consulting `EntryMeta.raw`.
Complete contained captures use `AgentCatalog::read_child_history`, including an
optional exact ancestry boundary. Unsupported explicit boundaries are refused;
None keeps the adapter's default selection. Pi validates the original native
records before hydration and applies the same effective boundary to replay and
recorded model/thinking selection. The existing reader registry, commit-boundary
checks, native watch, retained cache and late result/withdrawal fences remain
Backend responsibilities.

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

Decode these before legacy async-v1. With negotiated
`eventMonitoring.inventory="full-tree"`, the observation snapshot declares
`inventoryMode:"full-tree-companion"`: the complete legacy async inventory stays
canonical, and the bounded observation feed supplies stream/detail companions.
Preserve uncaptured historical, workflow, host and nested rows and their legacy
inspection routes. The full snapshot may carry
`observationCompanion:{version:1,ownerSessionUuid,epoch}`. A node may carry an
optional full `observationTarget` only from the producer's actual execution-owned
session/run/step/capture registration. Validate owner/provider/epoch and identity
bounds before use; never derive a target from a display ID or tree position.
Optional links and the full-frame marker yield to the existing full-tree byte
budget, without removing inventory nodes. The companion's inventory mode still
identifies canonical inventory when the optional full-frame marker is omitted.
Union a foreground companion only when its exact target is absent from inventory;
same-name executions are not duplicates. A link outside current admitted companion
membership keeps the legacy read route. Legacy producers retain their existing
decoders and commands. Compatible unknown JSON fields survive exact live detail
source retention.

`ping.capabilities.eventMonitoring` advertises version 1, stream 1, inventory
`full-tree`, transport `registered-atomic-snapshot` and the negotiated epoch.
The bridge has no fixed observe/status/discovery sampler. First activation,
producer ready/reconnect, actual invalidation and explicit commands reconcile
absolute snapshots. Owner/epoch/sequence-checked hints coalesce through an
event-started debounce; dirty state received during a query drains afterward.
Gaps reconcile the current absolute state rather than replaying missing deltas.
Observe/inspect reads, renderer animation and the bridge's own widget writes do
not create invalidation feedback. Actual registered inventory-file refreshes and
structural inventory changes invalidate the full feed as well as the companion.

Failure or capability loss retracts live freshness; recovery can republish the
same revision. Unsupported incremental monitoring and query failures emit visible
deduplicated Pi notices; no silent polling fallback is used. Shutdown/replacement
revokes listeners and pending requests. Detail publication and retraction retain
the last correlated good reply. Explicit Refresh remains available.

For a disconnected observed child on an existing running lease, toolbar Refresh
uses typed `RefreshSubagentObservation { lease }` and bounded extension discovery.
Only registration of `minipi-subagents-observe` permits dispatch of the fixed
`/minipi-subagents-observe` command. That command rediscovers producer capabilities
and reconciles observations even if the recovered producer emits no READY event.
The restored validated snapshot can then admit exact detail again. This is an
explicit operation with the existing ten-second deadline and pending limits;
there is no idle retry, dormant-runtime start or relaxed detail admission.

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
queues, or installs a launcher. Selection change and close withdraw both pending
discovery and already-dispatched readers through `CancelSubagentInspection`.
The backend's bounded exact reader registry admits replies only while the
session/request/target reader is registered. Withdrawal drops its native history
watch, prevents cached replies from recreating it and rejects in-flight history
results and late inspection replies. Cached successful evidence can remain;
another session/request reader remains independent. This is read cancellation,
not execution cancellation or steering withdrawal. Late replies cannot replace a
newer selected request. Backend rejects foreign
owners before projection. Domain rejects lower revisions within an epoch and
retired epochs, clears old details on replacement and retains eight inspections.

Disconnect marks freshness and retains the producer's execution state. A former
`running` node must not become `complete`/`stopped` solely because transport ended.
Stop live animation for last-known/disconnected rows. Observation counts, history,
visible nodes and inspector timers have **no retirement authority**. Existing
registered liveness controls process retention, including hidden work.

### Finished presentation release

A finished child stops being presented, never stops running. Two windows use one
`FINISHED_LINGER` (60 s) constant in `ui-subagents`, and both are presentation
only:

- the retained list hides a terminal row (`complete`, `failed`, `partial`,
  `stopped`, `rejected`) once its own window closes, except while that row is the
  inspected row and unless every ancestor row is terminal, so a released child
  never orphans a running tree. The adopted snapshot is untouched; the filter is
  applied to the display list and to the heading count;
- the selected owner releases the exact Agent key's retained `SubagentDockPanel`,
  child `SubagentsSurface`, label and registration after the same window. Release
  keeps the host close fence and is refused while the Dock still mounts that
  registration, so a view the user is looking at is never pulled out from under
  it; it states the child's outcome instead. A released key reopens as a fresh
  object and keeps no settlement record.

The tracked instant is when this presentation first observed the terminal state,
not the producer's completion time. Neither window authorizes stopping a child,
withdrawing an accepted control, cancelling a read on a view that is still shown,
or releasing a backend runtime; owner retirement and liveness keep that authority.

## Bounds and field evidence

Producer inventory caps are 50 roots, 1,024 nodes, depth 16 and 60 KiB JSON.
Inventory/control widgets retain their 64 KiB native cap. Only exact observation
inspection widgets have a 1 MiB cap (producer budget 1,000 KiB, leaving bridge
metadata headroom); legacy inspection bounds are unchanged. Identity/epoch fields
and counters are validated.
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

The monitoring companion retains at most 50 runs, 128 captures per run and 32
live message projections per capture. Each projection has a producer key, role,
text/toolCall/toolResult kind and streaming/complete phase; text is a bounded
128 KiB UTF-8 prefix. Structured content has the same per-projection serialized
budget. `stream` carries the exact attempt, sessionId and monotonic sequence,
optional advisory `committedThrough`, and absolute messages. An optional
`blockOffset` is the original block position assigned by the producer, never
inferred from the display key. Optional `messageKey` identifies the actual
producer message slot, allowing adjacent structured blocks to rejoin one message
(including a user text/image bubble). Old producers remain per-projection; the
consumer never recovers grouping by parsing key strings. Detached transport is an explicitly registered
capability-bearing file, capped at 2 MiB. Live capture retention is additionally
bounded to 768 KiB per child and 8 MiB per owner; oldest projections yield to
recent content with explicit omission counts. Detached runners share a file-sized
retention budget. Detail budgeting drops duplicate compatibility messages first,
then history entries, then oldest live projections without mutating the capture. Register its native directory watcher
before the initial read; filter to the registered filename, survive atomic
replacement and reject symlinks, replaced directories, foreign grants, regressed
or reused sequences and overbound data. Capacity failure is observable.

Current captures publish optional `stream.contentLoss` instead of a sticky
transcript field error. Its bounded ledger contains at most 200 actual
`canonicalIds` and an `unidentified` flag. Loss survives projection eviction;
a bounded replacement may repair its own message slot, while omitted original
tool-event metadata remains outstanding until the actual result commit. The UI
clears identified loss only when the record is in the adopted active ancestry,
not on terminal state, equal text, an advisory cursor or another branch. Ledger
capacity overflow remains unidentified. Old producers' transcript field errors
stay visible; monitoring and native history errors are independent.

Optional `executionError` carries the bounded actual execution failure separately
from monitoring errors. Current foreground captures settle after final result
validation, not at the earlier promise resolution; detached captures use their
final result. A queued canonical-ID callback after finish flushes immediately,
so a runner exit cannot strand the receipt behind an unref'ed debounce timer.

Actual foreground and detached child subscriptions capture `message_update` and
tool progress. Diagnostic JSONL is not streaming truth. Event-started 40 ms
coalescing bounds detached writes; terminal events flush immediately. Only an
exact registered run/runner-attempt terminal receipt triggers final reconciliation.
Missing or incomplete capture becomes monitoring disconnect, never invented
completion. Runtime replacement/dispose closes producer listeners and watches;
the child view separately owns its backend history reader.

The UI replaces stream state for an exact target, rejects changed attempt/session
identity and regressed sequence, and layers only projections whose actual
`canonicalId` is absent from the adopted full history. IDs come from SDK persisted
message-object identity, not text/time/name matching. Completed projections and
an advisory commit cursor alone do not authorize dropping unmatched evidence.
Compatibility messages and stream are not rendered twice. If new canonical
messages could duplicate unidentified live projections, retain the previous
coherent canonical batch until actual commit IDs reconcile them. Live evidence
and manual Refresh remain readable; a broken commit adapter can delay canonical
adoption. Temporary rows never become canonical history records.

Main and child conversations use the same borrowed `TranscriptRead` and row
renderer. Observed messages enter its producer-keyed `LiveMessage` tail rather
than being inserted into the canonical timeline. Canonical and live revisions
are separate: token-only changes neither validate/replay history nor invalidate
committed source formatting. A confirmed record ID plus an original block offset
may transfer a live disclosure key to its committed row. Equal text, tool names
or advisory cursors never authorize that transfer. Old producers without block
offsets still render, but do not gain guessed disclosure handoffs.

This is event-driven absolute observation using the existing inspect reader,
not a new push subscription protocol or hot-installed Panel plugin. Closing a
Panel continues to withdraw only its reader. Native history capture may still
read/validate the complete file on invalidation; eliminating that Backend I/O is
separate from the token-only UI replay optimization.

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

### Complete local child conversations

When a live legacy or observed inspection supplies an exact absolute
`history.sessionFile` and session ID, the backend hydrates its complete
current-format session file on the existing opening worker pool. Verified file
capture and header validation precede replay; owner, runtime lease, exact target
and (for observed targets) epoch admission are checked before scheduling and
again before adopting results. No runtime is started for history loading.
The producer authorizes the path against its artifact roots; the native reader
uses that exact path and never infers a filename from an agent label.

Current observed attempts publish optional `history.executionLeafId`, captured
from that child's SessionManager when its execution settles, including queued
message commit reconciliation. This is distinct from the bounded wire tail's
`leafId`. The native reader selects that declared final ancestry even if resume
later appends to the same file. A not-yet-persisted declared leaf or incomplete
ancestry is a read failure; the reader stays registered for the final commit.
Run state and metadata remain attached to their exact attempt, never inferred
from the shared filename. A successor has its own exact target and final leaf.
Without this optional evidence (including historical adapters), retain existing
follow-current history behavior; do not guess a terminal boundary by time or text.
Existing runtimes need a fresh launch to adopt producer boundary support.

Validated successful batches survive reader withdrawal in a separate cache,
bounded to eight entries per owner and 256 globally. Replacement readers inherit
only evidence matching the current runtime lease, exact typed target (including
observed epoch), explicit path, child session identity and execution leaf. This preserves the
full conversation and Copy when the old watch is cancelled before a replacement
reply or native read arrives. Missing, foreign-header or incomplete JSONL reads
retain that last-good batch; nonempty JSONL must end at a newline commit boundary
before adoption. Cache entries grant no reader/watch authority and are pruned on
lease change; ordinary withdrawal and late-reply fences still apply.

Each registered inspection reader is tracked independently so multiple child
windows can follow appended records. Backend history uses a native parent-directory
watch registered before its initial read, filtered to the exact authorized file.
There is no periodic full-file reread. One dirty bit coalesces bursts and survives
reads in flight; access-only notifications are ignored to avoid self-read feedback.
Replacement/rescan events reconcile through the same validated reader. Successful
reads replace the validated history batch; failed or partial reads retain the
previous successful conversation. Native watch failure remains visible through
`reply.history.error`, even when a good batch exists, until a fresh correlated
manual inspection retries registration. A successful later read clears read
failure without hiding a still-failed watcher. Terminal status alone does not
unsubscribe: the final canonical commit must still be adopted while the reader
remains registered. Close/withdrawal, eviction, lease/epoch invalidation and
backend teardown release watches. Both child
protocols use the shared session transcript renderer. Its update evidence and
Copy source include the actual validated batch, independently of the bounded
wire tail. Replay selects the active ancestry and preserves original record IDs
and JSON; it does not present abandoned branches as the current conversation.

The child card heading combines its task title with compact ghost Refresh and
Copy commands. Refresh keeps its label and icon slot while loading and rejects
duplicate refreshes. Session identity stays internal for exact data correlation;
owner IDs and ordinary stale, bounded-history and truncation notices are not shown
in the child window. Actual inspection/field and history errors remain visible
below the heading, with no notice area when there is no error. The conversation
owns the remaining height and its scroll region. Missing path evidence,
unsupported saved formats and dormant owners retain their existing bounded or
unavailable-history data behavior. Active detail has no fixed two-second timer:
first activation, real epoch/revision/connection changes, reconnect, terminal
reconciliation and explicit Refresh drive inspection. A dirty bit survives an
in-flight request; own detail/history/resource publications do not repeat inspect.
Existing request/control deadlines remain timeouts, not monitoring samplers.

The updated 0.81.0 producer patch exposes the verified session path in both
source and shipped bundle. Already-running Pi processes retain cached modules;
new processes are required to adopt that producer change and the embedded bridge.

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

The selected tree row's lower inspector shows a fixed child-facts block, not the
delegated task prompt or a prompt expansion control. Transcript, Output and Raw
remain without tabs. Model, provider, recorded thinking level and latest request
context tokens keep stable labelled rows; validated active-ancestry history
supplies their values. Missing values display the localized unavailable state;
parent settings never supply child defaults. Context uses the main session's
usage projection (prompt input plus cache reads/writes, total-token fallback),
not a measurement of the currently assembled prompt. Compute these facts when
history changes, not on every animation frame. An observed Agent leaf offers the
text-labelled “打开对话” / “Open conversation” action. Run/workflow/host wrappers and legacy rows
without an exact observation identity do not invent a child target.

### 2. Signatures

`minipi_ui_subagents::render_subagent_stream(id: &str,
inspection: &ObservationInspection, locale: SupportedLocale, cx: &App) -> AnyElement`
is a read-only renderer using the shared Markdown implementation.
`minipi_ui_subagents` retains the Agent surface, scroll, event-driven detail, input and control
receipts; app UI composes it into the current workspace Dock.

### 3. Contracts

The button calls the exact-target `OpenAgentSink`, which routes through app UI
`Intent::Agent` → `SelectedFeatures::open_agent` →
`minipi_ui_subagents::host::agent_key` and the current workspace Dock, reusing
`WorkspaceTabKey::Agent` with the full owner/provider/run/node identity.
The child view renders returned structured messages directly, with user bubbles,
assistant Markdown and attributed tool messages. Structured messages take
precedence over an alternative plain transcript for both display and Copy.
Plain transcript fallback remains literal. Without a transcript, show available
task/output separately; never fabricate messages from final output or delivery
receipts. Field errors remain visible; ordinary history-limit and truncation
notices are omitted from the child window. During a correlated refresh, retain
the last reply until the new reply arrives, including unrelated resource
notifications between the two. The inspector retains its facts during refresh;
only first loading inserts loading text. Prompt length does not alter inspector
height. Explicit Copy still returns the authored task evidence without inserting
that text into the inspector. Descendant running
steps use the same stable, freshness-gated animation as tree rows and honor
reduced motion; disconnected/last-known facts do not animate.

### 4. Validation and error matrix

| Condition | Behavior |
| --- | --- |
| Reopen the same child | Focus its existing Dock surface and draft |
| Same name, different full identity | Separate Dock surfaces and document namespaces |
| Terminal/disconnected or missing control capability | Readable conversation evidence; no steer admission |
| No full historical transcript | Available task/output only; no ordinary history-limit notice |
| Close child Dock | Withdraw reads only; preserve child execution and accepted steering |

### 5. Good/base/bad cases

Good: render bounded producer-returned messages with the existing Markdown
selection implementation and a view-specific namespace. Base: saved output is
readable with an explicit unavailable-history notice. Bad: create a parent
SessionPanel or start a replacement runtime to make a child view look active.

### 6. Tests required

`ui-subagents/tests/subagent_stream.rs` uses normal-library production
rendering under stock Root: pointer/keyboard source Copy, tool attribution and
history-to-message refresh. Subagents surface tests cover fixed child-facts
inspectors without prompt/disclosure, localized unavailable values, original task
Copy, narrow/zoom geometry, refresh and retained rehosting. The model regression
checks structured-message Copy precedence and literal fallback. App UI
`rework_agent_real_open_event_keeps_label_and_updates_same_surface` covers the
labelled Open conversation button and exact Dock reuse. Existing close/steering
tests remain required.

### 7. Wrong vs correct

Wrong: an unrelated resource update clears the visible transcript, or
the child input calls parent Send. Correct: adopt only a correlated new reply,
observe the child draft for button refresh, and retain exact child steering with
its original receipt and lifecycle owners.

## Desktop full async-status compatibility (pi-subagents 0.81.0)

The desktop supervisor sets `MINIPI_SUBAGENTS_FULL_TREE=1` in the Pi child
environment before extensions load or nested events are ingested. The bridge
does not mutate the environment when contexts change. Plain TUI launches retain
the bounded defaults.
The local 0.81.0 patch advertises `ping.capabilities.asyncStatusSnapshot.fullTree=1`.
When monitoring advertises full-tree companion mode, the bridge publishes both
the canonical full inventory and bounded observation stream/detail feed. Without
that mode, legacy protocol negotiation remains compatible. Full status requests
use `{projection:"full"}` and publish `asyncSnapshot` on `subagent-async` using
`PI_SUBAGENT_ASYNC_JSON:`. These are event/explicit-command reconciliations, not
fixed status sampling.
Retraction and duplicate suppression are independent of observed snapshots.
The bridge watches writes to this shared widget. After a valid full snapshot is
published, the bridge owns publication: renderer writes cannot replace the
complete list with the renderer's shorter list or trigger companion queries.
The latest renderer value is retained for fallback on capability loss, query
failure or shutdown. A renderer write racing the initial full request also cannot
overwrite the authoritative response. The wrapper is removed when the context stops.

`projectAsyncStatusSnapshot` defaults to `projection:"bounded"`; terminal limits
remain 20 roots, 8 children, depth 3, and 32 KiB. Full ingestion retains nested steps, sibling runs, children and paths before
projection, under the existing materialized lane identities, or rejects the
complete snapshot. Its limits are 4 MiB of UTF-8 JSON, 100000 nodes, and depth 48 (root 0).
Full snapshots carry `projection:"full"` and zero omission counters. String
sanitization, host metadata validation, and serde JSON recursion checks remain.
Nested status events and registries receive the same rejection-only byte, node
and depth protections. Strings remain bounded; event-file cursors still retain
1000 filenames and remove evicted immutable records after the registry is durable.
Full events and registries carry provenance. Existing unmarked or bounded
registries/events cannot establish completeness and explicitly reject full
projection; the patch cannot recover facts discarded by older ingestion. A
nested refresh failure marks the job incomplete even when its tracker catches
the error; full projection refuses that job until ingestion succeeds again.
Because some upstream launchers catch writer errors, a failed full event write
also persists `.minipi-full-tree-incomplete.json` on its validated route. That
route remains rejected: the failed write may contain facts that were never saved.
No execution, artifact recovery, inspection, or observation limits are widened.
RPC projection errors use the existing error reply; renderer errors publish an
explicit `projectionError` widget. Rust reports these as malformed status data.
Inspection and bounded snapshots retain their 64 KiB transport limit.

Install with `node scripts/patch-pi-subagents-full-tree.mjs [package-directory]`;
restore with the same command plus `--restore`. The script verifies version
0.81.0 and exact SHA-256 file hashes and replacement counts before edits, backs up
all nine targets under `.minipi-full-tree-backup`, and supports repeated calls.
It patches shipped JS source, declaration, and the four runtime chunks because
the installed package lacks the TypeScript build checkout. `bundle/index.js`
already imports those chunks. Unknown package versions or modified targets fail
closed. Already-patched files also require a valid original backup before a
no-op install is accepted. Recognized prior patched hashes can upgrade only via
the validated original backup. Literal replacement preserves dollar sequences
in shipped JavaScript. Plugin upgrades require a reviewed new patch, not bypassing these guards.

The files on disk are updated immediately; already loaded Node modules remain
cached. A fresh desktop Pi process is required to adopt the plugin and embedded
bridge changes. Applying this patch does not restart or terminate user sessions.
Verification imports the shipped projection and renderer exports, resolving SDK
peers from the installed coding-agent package when plain Node cannot find them.

## Current producer adoption (0.83.1)

Keep the installed current producer. The shared Node launch passes the app-owned
`subagents_preload.mjs` through `node --import` before the SDK discovers configured
extensions. Its synchronous module hook validates the stock version, eleven
source/bundle hashes and observer bytes, then applies the same observation adapter
in memory. It preserves original module URLs and all unrelated extensions;
installed producer bytes, package version and settings remain unchanged. Unknown
releases or modified files are not transformed and report unsupported monitoring.

The optional standalone installer is for controlled copies, not a production
startup prerequisite:

```sh
node scripts/patch-pi-subagents-monitoring-current.mjs <pi-subagents-0.83.1-package-directory>
```

It never installs a package or rewrites its version. It validates the stock files
and backups before writes; unknown releases or modified files refuse. Restore with the same script
and `--restore`. An already patched module must be restored with its matching
script/manifest before adopting a changed observer version. New package releases
need their own compatibility review, not a relaxed version/hash guard.

The adapter retains the current producer's launch/control/lifecycle/required-child
extension features. Its native inventory remains bounded by stock caps (20 runs,
8 children, depth 3, 32 KiB by default), with original omitted counters. It does
not claim the old full-tree patch's unbounded inventory. Negotiation advertises
`eventMonitoring.inventory="native-tree"` and
`inventoryMode="native-tree-companion"`; the bridge requests ordinary status,
not the historical full projection. Exact optional observation links yield to
native inventory's byte budget; the companion never replaces uncaptured rows.

The public required-child-extensions seam can inject a child extension, but does
not provide execution-owned run/node/attempt identity. The current adapter adds
capture at the actual child creation/subscription sites and exact message commit
identity rather than joining sessions by labels or guessed paths. The live parent
SessionManager registers its exact file-path-to-UUID mapping: producer ownership
may be a session file path, whereas MiniPi observation targets always use the UUID.
All capture, detached grants, inventory links and query ownership use that exact
mapping; path basenames are never parsed. Inspector history contains an exact SDK
session ID/file reference; Backend's existing verified reader hydrates the complete
canonical file. Legacy inspections also publish a no-follow, trusted-root/header
validated reference, preserving original tool blocks/model/usage for old runs.

Capture publishes current child model/provider/thinking/context usage independently
of history hydration. Its first *new* user event identifies the delegated task
slot and, after commit, its actual entry ID. Those markers identify provenance,
not visibility: the child conversation stream retains the initial delegated user
message, inherited fork turns and later steering exactly like the main stream.
Only the selected-task inspector omits the prompt in favour of fixed child facts.
Fresh legacy history may mark its first user entry; unknown/fork context does not
guess. Canonical handoff deduplicates messages by actual record ID, not by text.

Detached runner argv explicitly loads the observer before its own peer preloader.
Content-addressed private observer assets are retained under
`~/.cache/minipi/subagent-observer` (or the explicit asset-root override), because
runners can outlive the Desktop bridge lease. They are published atomically and
validated before reuse; they are never deleted on parent close. Observation is
not injected into unrelated Node tools through `NODE_OPTIONS`. Native jobs-changed drives
inventory invalidation without adding a monitoring sampler or replacing the
producer's own lifecycle maintenance.

`node --test crates/pi/tests/node/installed/patch-pi-subagents-monitoring-current.test.mjs` tests a copy of
the current installed package (override `PI_SUBAGENTS_CURRENT_ROOT` if needed),
including source/bundle RPC, foreground capture, actual SDK commit identity,
background child capture, native inventory preservation and guarded restore. It
asserts the original package files and version remain unchanged. These scripted
fixtures are not real-model desktop acceptance. `crates/pi/tests/node/installed/subagents-startup.test.mjs`
additionally exercises the real SDK resource/extension loader against an unchanged
stock package, plus actual runner argv/env construction, durable observer assets
and exact owner mapping. Start a fresh Pi runtime from the rebuilt MiniPi;
existing processes cannot be hot-upgraded.

## Historical 0.81.0 adoption and acceptance limits

The following commands are for historical compatible test copies only, not a
reason to downgrade the current installed producer:

```sh
node scripts/patch-pi-subagents-full-tree.mjs <pi-subagents-package-directory>
node scripts/patch-pi-subagents-monitoring.mjs <pi-subagents-package-directory>
```

The monitoring installer guards version 0.81.0, eleven source/shipped targets,
original backups and the monitoring module hash. It adds `src/minipi-monitoring.js`;
unknown versions, modified targets and invalid/missing backups refuse. Repeat
adoption validates those inputs. Restore monitoring with `--restore` before
restoring the full-tree layer. Rebuild MiniPi and start a fresh Pi process to load
the embedded bridge and patched producer; loaded modules in existing sessions
remain cached. These scripts do not restart user sessions. Adoption is a separate
operation; implementation fixtures do not mean the installed runtime was patched.

Source and shipped-bundle fixtures cover foreground/detached incremental text and
tools, actual canonical commit identity, full inventory preservation, native
registered-file replacement and event/dirty/error cleanup. Rust decoder/backend
and virtual GPUI resource/entity tests cover admission, independent reader close,
retained evidence and canonical/live reconciliation. Those are distinct evidence
boundaries; no single real-model desktop end-to-end run is claimed. Ordinary
ignored native receipt tests are not acceptance receipts.

`coverage.complete` stays false: streaming captures only executions registered
by the adopted runtime, with explicit bounds; it does not retrofit historical or
uncaptured executions. The full inventory still exposes those executions through
legacy routes. Native fixtures establish macOS behavior only, not Linux/Windows
or compositor/system-input acceptance. There is no monitoring heartbeat; a totally
silent remote writer/runner failure need not be detected immediately. Existing
execution-owned liveness maintenance remains separate and does not provide a
monitoring polling fallback. Independent final review, original-root merge and
real runtime/desktop adoption acceptance remain separate gates.

### Original child message and tool-event parity

Optional `rawMessage` carries a bounded original Pi message envelope (or its
producer-declared block slice). Optional `toolEvent` instead carries the actual
`tool_execution_update` or `tool_execution_end` envelope. They are mutually
exclusive, remain within the per-projection byte budget, and must agree with
outer role/tool ID/phase/content/error evidence. Contradictory or overbound
envelopes fail admission; absent originals preserve old bounded compatibility.

The child adapter normalizes actual messages with the same Pi normalizer as main
sessions and applies actual tool events through `decode_record` / `From<PiEvent>`.
Tool progress belongs to the invocation's activity rather than a synthetic result
row. End/result metadata, details, errors, unknown fields and top-level execution
duration survive; canonical message commits replace temporary tool evidence.
Legacy synthesized routing fields are not independent source metadata. Real
unrepresented metadata remains inspectable: global Source hiding is forbidden.
Adjacent block grouping never discards available originals because a neighbouring
bounded block lacks one. Updating this capture module requires explicit guarded
adoption and a fresh Pi runtime, not just rebuilding the UI.

### Structured live tool evidence compatibility

The monitoring companion's optional `eventMonitoring.toolIdentity: 1` capability
adds `toolCallId` and `content` to live projections and compatibility messages.
IDs are copied only from the original tool-call block or tool-result event;
projection keys and canonical record IDs are not tool identities. `content`
retains Pi block semantics (including thinking), with a 128 KiB serialized
bound per projection. Optional `contentBytes` and `detailBytes` capability fields
advertise the expanded limits; older bounded producers remain readable. Oversized structured content is omitted with a visible
transcript field error; bounded text and canonical file history remain separate
sources. Optional `phase` on compatibility messages preserves streaming progress
without treating partial tool output as successful completion. Legacy producers
without identity remain unpaired and bounded-only views show partial coverage.

This requires the repository monitoring module in a **fresh Pi runtime**; a
rebuilt UI does not upgrade an existing runtime. The guarded installer still
rejects unknown installed module hashes. Restoring a previously installed patch
must use its matching original patch version before adopting this version.
