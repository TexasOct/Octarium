# Subagent observation contract

[Session contracts](README.md) · [Spec index](../README.md)

This records the locally implemented observation boundary. The earlier
`10-12-all-subagent-tracking` task did not close full runner, adverse lifecycle
or native Desktop acceptance; its linked progress artifact is not present in
this checkout. Current acceptance scope and limitations are described below.
Current production uses independent Octarium Pi extensions and documented producer
interfaces. It does not transform plugin source or install module-loader hooks.
The former 0.83.1/0.81.0 patch implementations and 0.77.0 fork remain historical
compatibility evidence, not production prerequisites. Do not downgrade or patch
a user's installation. Changed extensions require a fresh Pi runtime.

## Public extension observation

`app-bridge.mjs` composes the liveness host, independent observer owner and existing
widget/command bridge. Node starts the SDK directly, with an explicit extension
path and no observer preload, plugin hash/version gate, private source import,
Map wrapping or runner argv/environment rewrite.

The parent discovers the registered `subagent` tool's public `sourceInfo.path`
and resolves only the documented `pi-subagents/required-child-extensions` export
from that package. Its optional registration supplies an owned `.mjs` observer
path to native foreground/detached/nested launches; it does not use
`requireForAllRunners`, so external execution is not rejected for monitoring.
Missing provenance/export, duplicate registration or setup failure disables child
capture and reports that limitation. Existing required-extension load/bind errors
follow the producer's own launch policy; all observer event handlers return no
execution changes and isolate their errors.

The child observes its own public Pi session/message/tool hooks. It sends bounded
absolute snapshots over a private token-bearing local socket, without launching
work, changing messages/drafts or granting control/keepalive authority. Only
public `turn_end` message/result receipts supply canonical IDs; compacted result
receipts are joined through their actual committed tool-call identity, not array
position, text, timestamps or object equality. `getBranch()`/`getLeafId()` provide
bounded inline active history (200 entries / 256 KiB), never an inferred delegated
task, `sessionFile` read grant or final execution leaf. The assistant
`message_start` hook reads the committed branch before that assistant enters
history: user `message_end` handlers precede SDK persistence and miss the first
prompt. Frame sends retain that snapshot until the next safe lifecycle boundary,
so an assistant awaiting its `turn_end` receipt does not appear in both history
and the live stream. No provisional user entry ID is synthesized. History can be
incomplete until assistant start or turn/settlement snapshots. `agent_settled`
means paused session work,
not successful plugin execution; disconnect retains state and retracts freshness.

The capture namespace is `providerId:"pi-session-observer"`, with actual child
session ID as `runId` and an observer-allocated capture ID as `nodeId`. These are
not plugin run/node/attempt identities. Snapshot
`inventoryMode:"independent-companion"` keeps the producer's bounded native tree
as internal runtime evidence. The browser and its count expose only captured
child conversations, including in the full-tree presentation. An empty or absent
capture feed never falls back to plugin job rows. Child labels come from their
own session name, first user request, or a short session ID; current tool names
come from that child's tool lifecycle. No inventory link, parent
relationship, foreground/async mode or deduplication is guessed from names,
paths, labels or tool timing. Exact owner/epoch/capture fencing still applies.

Stock inventory uses the documented `ping`/`status` RPC and capability-advertised
`jobsChanged`, `asyncStarted`, `childStatus`, `asyncComplete`, `processTerminal`
event names. Subscribe before the first status read, coalesce events and drain
dirty state after an in-flight query. Capability-only READY must not discard the
last advertised event names. Stock caps/omission counters remain unchanged; no
full-tree query is sent unless explicitly advertised. There is no bridge idle
sampler or silent source-patch fallback.

Bounds: 50 retained captures / 8 MiB per owner, 64 socket connections, two-second
authentication deadline, 512 KiB per frame, 32 live slots and a bounded latest
pending frame per child. Disconnected captures can yield to newer captures;
capacity loss is explicit. Durable child extension files are private, immutable,
verified before reuse and quota-bounded as described in the
[asset owner](../../../crates/pi/assets/README.md). The parent socket is revoked
on replacement/shutdown; a retained child cannot reconnect to a new owner.

Coverage stays incomplete. External-runner streaming, exact execution joins and
outcomes, delegated task/output attribution, steering of independent captures,
exact fork/attempt boundaries, saved capture discovery and post-parent-exit
streaming are unsupported. Native async inventory remains available internally,
but its unlinked job rows are not conversation-browser entries. Its former
inspect RPC and preview-stream path are removed. Validated observation is the
only detail transport; the detailed execution-owned identity, artifact, history
handoff and control contracts below apply only when
those producers actually supply the evidence, not automatically to the independent
companion.

`tests/node/observer-extension.test.mjs` exercises registration, transport,
backpressure, bounds, commit receipts and partial coverage. The installed startup
control uses the actual Pi SDK with an offline fixture provider through an
unchanged stock producer and the public slash-command path; it verifies package
bytes stay unchanged. Local evidence currently uses Pi 1.4.0 / pi-subagents
0.84.0. This is not real-model, detached-outlive-parent or native Desktop acceptance.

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
  deadline settlement for observation; it borrows the existing runtime lease.
- The existing retained Subagents Entity renders the feed across Dock and sidebar
  placements. Display row keys are not command targets.

Active transport crosses `octarium_agent_protocol::SubagentObserver`, independently of passive
`SubagentEvents`. Pi exposes the optional port and normalizes bounded discovery
into typed capabilities; an absent port or missing discovered operation refuses
active work without suppressing passive facts. Exact observation identity/epoch,
original request ID, limits and receipt-only uncertainty probes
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

This section describes negotiated execution-owned producer compatibility. The
independent companion above has its own namespace and no inferred links.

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
| `octarium-subagents` | `OCTARIUM_SUBAGENTS_JSON:` | `octarium.subagents.snapshot` |
| `octarium-subagents-inspect` | `OCTARIUM_SUBAGENTS_INSPECT_JSON:` | `octarium.subagents.inspect-reply` |

Decode these before legacy async-v1. With negotiated
`eventMonitoring.inventory="full-tree"`, the observation snapshot declares
`inventoryMode:"full-tree-companion"`: the complete legacy async inventory stays
canonical, and the bounded observation feed supplies stream/detail companions.
Preserve uncaptured historical, workflow, host and nested inventory rows, without
restoring their retired inspection routes. The full snapshot may carry
`observationCompanion:{version:1,ownerSessionUuid,epoch}`. A node may carry an
optional full `observationTarget` only from the producer's actual execution-owned
session/run/step/capture registration. Validate owner/provider/epoch and identity
bounds before use; never derive a target from a display ID or tree position.
Optional links and the full-frame marker yield to the existing full-tree byte
budget, without removing inventory nodes. The companion's inventory mode still
identifies canonical inventory when the optional full-frame marker is omitted.
Union a foreground companion only when its exact target is absent from inventory;
same-name executions are not duplicates. A link outside current admitted companion
membership cannot authorize a detail read. Native async producers retain their
inventory decoder, not a separate inspect command or preview stream. Compatible
unknown JSON fields survive exact live observation detail source retention.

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
Only registration of `octarium-subagents-observe` permits dispatch of the fixed
`/octarium-subagents-observe` command. That command rediscovers producer capabilities
and reconciles observations even if the recovered producer emits no READY event.
Backend retains the original request and capacity slot through discovery,
dispatch and adoption of a validated current-owner snapshot received after
admission. Dispatch acknowledgement alone does not complete recovery; an already
cached snapshot is not fresh evidence. Snapshot-before-discovery-completion and
same-revision republication are valid, as are rotated or removed child captures.
Retraction clears pending recovery evidence. Backend owns the single ten-second
deadline and retires the original completion on owner/runtime retirement. The UI
only presents this outcome; it does not run a second recovery timer or require an
old child target to reappear. The restored validated snapshot can then admit
exact detail again. This is an explicit operation with the existing pending
limits; there is no idle retry, dormant-runtime start or relaxed detail admission.

## Admission and retention

The controller's `SubagentInspectionTarget` carries an exact observation target
without parsing display IDs. Live admission requires an already-running matching generation,
open owner resource, no registration/retirement barrier, current epoch and exact
node membership. Recheck immediately before transport admission. The existing
inspection command/result pair is
`InspectSubagentObservation` / `ObservationInspectionDispatched`, using the
backend's pending-discovery owner and `CancelSubagentInspection` withdrawal.
There is no native async inspect command, legacy reply cache or preview renderer.
The UI validates the original typed request and current lease on completion.
Fresh command discovery must identify the actual extension command. New targets use
`/octarium-subagents-inspect <unpadded-base64url-json>`; arbitrary separators in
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
metadata headroom). No separate legacy inspection budget remains. Identity/epoch fields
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

One observed child conversation owns one row and one pane. A capture node id
names the connection that currently carries a child, so a reconnect replaces the
presentation of that child instead of adding a second card, and a restored epoch
keeps an existing link instead of appending the capture again. Presentation
follows the child across captures; dispatch, inspection and steer still address
the exact live capture.

Child conversation content uses validated typed canonical history and Octarium's
own bounded capture frames. An inspect reply names its producer. A plugin may
authorize canonical history through its validated locator, but its preview
messages, task, final output and live projections never enter the conversation
stream. A child without capture or admitted canonical history shows an explicit
unavailable state instead of plugin text that would merely look like a conversation.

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

When a live observation inspection supplies an exact absolute
`history.sessionFile` and session ID, the backend hydrates its complete
current-format session file on the existing opening worker pool. Verified file
capture and header validation precede replay; owner, runtime lease, exact target
and epoch admission are checked before scheduling and
again before adopting results. No runtime is started for history loading.
The producer authorizes the path against its artifact roots; the native reader
uses that exact path and never infers a filename from an agent label.

Execution-owned observation producers may publish optional `history.executionLeafId`,
captured from that child's SessionManager when its execution settles, including
queued message commit reconciliation. Current independent public-extension
captures supply neither this execution boundary nor `history.sessionFile`. This is distinct from the bounded wire tail's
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
backend teardown release watches. Child conversations
use the shared session transcript renderer. Its update evidence and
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

The former 0.81.0 producer patch supplied verified session paths; that is
historical compatibility evidence, not an installation or upgrade instruction.
Production no longer patches a producer. Already-running Pi processes retain
cached modules, so loading changed Octarium extensions requires a fresh runtime.

Current checks include ordinary Rust decoder compatibility, backend owner/
generation routing, controller refusal/rechecks, retained GPUI pointer/Copy and
dormant history tests. Actual SDK/stock-plugin public observation is tested by
`crates/pi/tests/node/installed/subagents-startup.test.mjs`; its offline foreground,
detached and nested scenarios do not certify execution-owned file/boundary
hydration or steering. The fork-bound ignored native frame tests and their
fixture harness were deleted, not converted into passing current acceptance.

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

`WorkspaceTabKey::Agent { session_id, identity }` and `OctariumAgentPanel` identify a
Dock view. Its payload is `{kind:"agent", sessionId, identity}`; the nested identity
contains only ownerSessionUuid/providerId/runId/nodeId. `sessionId` is the logical
Octarium parent; `ownerSessionUuid` is the native runtime owner and may differ.
Dock decoding validates their shapes without granting runtime authority. UI read
preflight compares the target with the adopted observation's owner, epoch and
exact node. Backend admission binds that native owner to the logical resource's
current runtime. Legacy async identities retain their logical-owner equality.
Epoch, control routes, drafts and runtime leases are never restored from this wire.

`Command::SteerSubagentObservation { lease, request }` returns
`CommandResult::ChildSteeringDispatched { lease, request }` on extension transport
dispatch. Producer acceptance is a separate `ObservationControlReceipt`, carried
by `ObservationEvent::Control`, not that dispatch completion.

### 3. Contracts

Discover `ping.capabilities.observedAgentControl.version === 1`.
`/octarium-subagents-steer <base64url-json>` carries requestId, full target plus epoch,
message, and boolean receiptOnly. Text is nonblank, UTF-8 ≤8 KiB; the encoded JSON
is ≤24 KiB and the actual RPC frame is bounded. Receipt IDs match
`[A-Za-z0-9_-]{1,128}`. Dedicated widget `octarium-subagents-control`, prefix
`OCTARIUM_SUBAGENTS_CONTROL_JSON:`, kind `octarium.subagents.control-reply` carries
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
The fork-bound native child-control test and its evidence environment gate have
been removed with the obsolete producer harness. Current independent captures
do not implement execution-owned steering; synthetic receipt tests do not certify
that capability. Run `tests/node/installed/subagents-startup.test.mjs` under the Pi
crate with `OCTARIUM_REQUIRE_PUBLIC_OBSERVER=1` for actual SDK/stock-plugin public
observation: foreground, detached and nested sessions, live/canonical receipts,
parent settlement with child liveness and separate runner close proof. Those
checks establish no capture-to-execution join or steering delivery. Virtual-window
and offline SDK receipts remain separate from native Desktop acceptance.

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
remain without tabs. Model, provider, recorded thinking level and context usage
keep stable labelled rows. Public captures send current child-owned runtime
metadata from `ctx.model`, `pi.getThinkingLevel()` and `ctx.getContextUsage()` in
bounded `stream.metadata`, refreshed on lifecycle events including model changes
and compaction. Context usage is the SDK's estimated occupancy, not cumulative
usage; an unknown reading clears the previous count. Validated active-ancestry
history supplies recorded facts when runtime metadata is absent, using the main
session's usage projection for recorded request tokens. Missing values display
the localized unavailable state; parent settings never supply child defaults.
Compute these facts when evidence changes, not on every animation frame. An observed Agent leaf offers the
text-labelled “打开对话” / “Open conversation” action. Run/workflow/host wrappers and legacy rows
without an exact observation identity do not invent a child target.

### 2. Signatures

`octarium_ui_subagents::render_subagent_stream(id: &str,
inspection: &ObservationInspection, locale: SupportedLocale, cx: &App) -> AnyElement`
is a read-only renderer using the shared Markdown implementation.
`octarium_ui_subagents` retains the Agent surface, scroll, event-driven detail, input and control
receipts; app UI composes it into the current workspace Dock.

### 3. Contracts

The button calls the exact-target `OpenAgentSink`, which routes through app UI
`Intent::Agent` → `SelectedFeatures::open_agent` →
`octarium_ui_subagents::host::agent_key` and the current workspace Dock, reusing
`WorkspaceTabKey::Agent` with the full owner/provider/run/node identity.
The child view uses the shared transcript renderer for admitted canonical history
and capture evidence, with user bubbles, assistant Markdown and attributed tools.
Capture-provided structured messages take precedence over an alternative plain
transcript for display and Copy. Capture transcript fallback remains literal;
available capture task/output stays separate. Plugin preview messages, transcript
and task/output never substitute for conversation evidence. Never fabricate
messages from final output or delivery receipts. Field errors remain visible; ordinary history-limit and truncation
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
| No full historical transcript | Render admitted capture evidence if available; otherwise show unavailable, never plugin previews |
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

## Producer compatibility and acceptance limits

Superseded 0.83.1/0.81.0 source-transforming observers, preloads, patch
installers/manifests and dedicated controls/helpers have been deleted rather
than archived as executable alternatives. Desktop does not set a full-tree
patch activation environment variable. Current observation is exclusively the
[public extension implementation](#public-extension-observation).

Existing wire decoders still accept bounded native inventory and explicitly
negotiated full-tree/observation messages. Compatibility decoding does not
promise that a stock producer supplies those messages, recover already-omitted
facts, or authorize source rewriting. Full projection is requested only when
advertised and retains its rejection-only 4 MiB / 100,000-node / depth-48 bounds;
ordinary inventory/inspection remains bounded by its own transport contract.
Renderer restoration, duplicate suppression, exact identity/epoch admission and
read cancellation remain independently tested. Native inventory retains its
actual producer caps and omission counters.

Current installed tests use an unchanged stock package and offline fixture
provider to exercise both foreground and detached native Pi children. Detached
verification requires a matching public runner-close proof, not completion text
or PID disappearance, before successful fixture teardown. This does not certify
real-model Desktop behavior, external runners, remote placement or surviving the
parent's exit. Frozen historical receipts/provenance are unchanged; they are not
current execution paths or acceptance claims.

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
bounded block lacks one. Updating a loaded observer extension requires a fresh Pi
runtime, not just rebuilding the UI.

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

Changed observer modules require a **fresh Pi runtime**; a rebuilt UI does not
upgrade an existing runtime. No installer, private source hook or module hash
compatibility gate participates in current observation.
