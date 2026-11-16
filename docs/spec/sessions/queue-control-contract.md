# Backend queue control

[Session contracts](README.md) · [Spec index](../README.md)

## Scope and trigger

The bounded StopWork/ClearQueue and shared request-sequence seam has independent
PASS. This contract covers typed retained outcomes and headless execution only.
The typed item extension below also covers production controller/composer
restoration. Its integration verification and independent acceptance remain
separate from the earlier bounded StopWork evidence. See
the evidence and next lease.

## Signatures

```rust
CommandResult::QueueControlled(QueueControlReceipt)
QueueControlReceipt {
    kind: QueueControlKind, recovery: QueueControlRecovery,
    lease: RuntimeLease, request: RequestId, operation: RequestId,
    clear: Result<QueuedText, BackendError>,
    abort: Option<Result<(), BackendError>>,
}
QueueControlRecovery { ControlClear, QueueItem }
QueuedText { steering: Vec<String>, follow_up: Vec<String>,
    steering_images: Vec<PromptImage>, follow_up_images: Vec<PromptImage> }
RequestSequence::new(service: ServiceId) -> RequestSequence
RequestQueue::bounded_with_sequence(sequence: RequestSequence,
    capacity: NonZeroUsize) -> (RequestQueue<P, T>, RequestReceiver<P, T>)
decode_cleared_queue(data: Value) -> ClearedQueue
```

Private Backend methods are `admit_queue_command`, `queue_mutation_guard`,
`pending_queue_outcome`, `advance_queue_controls` and `project_queue_response`.
Private RuntimeService methods are `send_queue_phase`, `validate_queue_lifecycle`,
`queue_response_matches`, `queue_control_pending` and `finish_queue_control`.
Their executable definitions live in backend/queue/control.rs and sessions/service.rs.

## Request, response and ownership contracts

Backend retains each original completion, exact lease/open epoch, kind, first
original operation RequestId, observers, typed phases and one absolute 30-second
deadline. Runtime mutex contention before transport acceptance retains a bounded
admission request in Executing and retries under that same deadline. Each retry
rechecks lease, lifecycle and (for item changes) exact inventory/target identity;
waiting admission owns no physical queue operation. Genuine unresolved prompts,
settings mutations and foreign inventory retain their existing refusal rules.
Same-kind pending callers may coalesce with distinct original request
IDs; mixed kinds return Busy. RuntimeService/host alone own issued transport
receipts. Projection consumes correlation once after session/generation routing
and command-kind matching. Backend stores no Pi IDs or duplicate receipts.

ClearQueue remains Pending until matching acknowledgement/error/deadline.
StopWork sends one clear, waits for matching success or explicit rejection,
revalidates lifecycle/lease/remaining deadline, sends one abort, then waits for
matching abort acknowledgement/error/deadline. Unknown, foreign, wrong-command,
stale or timed-out clear never authorizes abort. Neither operation releases the
runtime, retries an accepted send, renews the deadline or changes a terminal
result after a late reply. Cleanup removes only this operation's host receipts.

For an explicitly non-queuing agent (none of QueueControl, QueueSteering or
QueueFollowUp), StopWork instead sends one universal Abort directly. It retains
the same lease/open epoch, original completion, deadline, transport correlation
and lifecycle checks, but does not require a queue-custody port or send ClearQueue.
The receipt's clear result is Ok(empty QueuedText): there was no queue payload to
recover, not a claimed native clear acknowledgement. Completion still waits for
the exact abort response, rejection or deadline. A remaining owned queue inventory
refuses this shortcut. An absent profile or any declared queue capability keeps
the existing clear/custody policy; explicit ClearQueue and item changes never
fall back to Abort. Without custody, a timed-out accepted abort retains its
physical receipt until the exact late response; disappearance is not drain proof.

Successful clear text is decoded before abort preflight and survives abort
failure or replacement. Missing/null/nonobject/wrong-type fields yield empty
lists; mixed arrays retain strings only. Preserve empty, whitespace and Unicode
strings verbatim and in order. Preserve the raw RpcResponse envelope and its
absent/present-null distinction. No raw JSON/Pi-ID bridge enters the public API.

Outer Ok means phase evidence is complete; consumers inspect both phase results.
None abort means none was issued/intended; an intended failed send is Some(Err).
Repeated RequestOutcome lookups and observer clones retain text nondestructively.
Future UI deduplicates restoration by operation/lease into client-owned drafts,
joining lists with the existing two-newline behavior. Backend persists no drafts.

Recovery ownership is explicit in `QueueControlReceipt::recovery`.
`ControlClear` permits adopting the successful clear batch once by operation/full
lease, independently of abort failure. `QueueItem` means the original
`QueueItemReceipt.recovery` owns the canonical batch, including never-sent work;
Stop observers must not additionally import their clear payload. The service
sets this from actual item custody, not request-ID comparisons. Coalesced callers
and IPC observer translation can produce `request != operation` for ordinary
Stop too. Schema 7 requires this field on the wire; missing/unknown tags and older
peer schemas fail closed. This tag does not grant a foreign observer access to
an item receipt or create a new claim transfer. Late recovery continues through
its independent claim/import/persist/ACK contract.

Pending observers and terminal queue ownership each cap at 1024. Queue-only
terminal-ID eviction removes expired backend completions and retains Expired
lookup; surviving client handles retain their own result. Queue markers protect
idle release/start/flush and competing prompt/settings/close/release mutations.
Accepted history/settings correlation, first-prompt ordering and exact release
remain under their existing owners.

LocalBackend clones one service-bound RequestSequence into command/query queues.
Its Arc-owned Mutex counter uses try_lock and checked_add. Full/closed refusal
does not advance the sequence or expose an ID; contention is Busy, poison is
WorkerFailed, exhaustion is Closed. `bounded(service, capacity)` remains
compatible for isolated queues. There is no global registry or invented offset.

## Validation and errors

| Condition | Result |
| --- | --- |
| Pre-execution cancellation | Cancelled; zero sends |
| Initial scope/lifecycle/capacity/transport refusal | Normal BackendError before accepted initial clear/abort |
| Matching clear success | Exact typed text; ClearQueue ends, StopWork attempts one revalidated abort |
| Matching clear rejection | Rejected clear; StopWork may attempt one abort |
| Clear deadline | DeadlineExceeded clear, abort None |
| Abort send/rejection/deadline failure | Retained clear result plus distinct abort error |
| Replacement/disappearance before route | StaleGeneration |
| Routed exit | NotRunning |
| Backend prepared close/release | Busy |
| Service stopping intent | Stopping |
| Supervisor contention/poison | Busy/WorkerFailed |
| Mixed kind/observer capacity | Busy; existing operation unchanged |

## Good, base and bad cases

Good: matching clear text survives a failed abort and repeated original-ID queries.
Base: ClearQueue acknowledgement returns QueueControlled without an abort.
Bad: an unmatched clear reply cannot cause any abort or terminal replacement.

## Required tests

Exercise actual command admission and issued transport IDs: held clear/no abort,
held abort/no early completion, matching success/rejection, phase send/ack errors,
foreign/duplicate/stale/replaced generation, silent/late absolute deadlines,
observer drop/cancel/coalescing/mixed Busy, idle and competing mutations. Assert
exact text/raw tolerance, original per-observer and first-operation IDs,
interleaved command/query uniqueness, nondestructive repeated outcomes and
1025-terminal eviction with surviving client handles. Preserve all original test
bodies except the explicitly approved fixture migration recorded in the evidence.

## Wrong versus correct

Wrong: complete Applied after transport admission or abort while clear is held.
Correct: retain the original completion Pending until correlated phase evidence
or the original deadline, then return the typed compound receipt.

## Typed queue item ownership

### 1. Scope / trigger

Use this extension when changing individual queued cards, Edit/Delete/Priority,
serialized clear/replay, explicit Stop takeover or typed client restoration.
Keep startup on `SessionController::from_backend`; the runtime service and host
remain the only transport owners. This describes implemented contracts, not a
whole-task acceptance verdict.

### 2. Signatures

```rust
// identity: private lease and nonzero sequence, exposed through accessors.
QueueItemId::new(lease: RuntimeLease, sequence: NonZeroU64) -> QueueItemId
Command::ChangeQueueItem { lease: RuntimeLease, item: QueueItemId,
    action: QueueItemAction } // Edit | Delete | Priority | Resume
SessionSnapshot { queue: Vec<QueueItemSnapshot>, /* existing fields */ }
QueueItemSnapshot { item: QueueItemId, mode: PromptMode, text: String,
    image_count: usize, mutable: bool }
CommandResult::QueueItemChanged(QueueItemReceipt)
QueueItemReceipt { request: RequestId, operation: RequestId,
    lease: RuntimeLease, item: QueueItemId, action: QueueItemAction,
    disposition: QueueItemDisposition, recovery: Vec<QueuePayload>,
    error: Option<BackendError> }
QueuePayload { text: String, images: Vec<PromptImage>, mode: PromptMode }
// disposition: Applied | Recovered | Stopped
```

### 3. Contracts

Backend issues identities from the host sequence scoped by the complete runtime
lease. Construction by a caller grants no authority. Admission revalidates the
exact retained identity, lease/open epoch, lifecycle, no pending original prompt
receipt/settings/competing mutation, and complete ordered inventory in both
slots. `mutable` is observed availability only. No public contract contains Pi
request strings or JSON. Snapshot/query/subscription publish the same typed cards;
host-owned never-sent waiting cards remain immutable during replay.

One correlated clear precedes serial replay acknowledgements under the original
absolute 30-second deadline. Revalidate inventory at clear acknowledgement.
Edit returns the selected original; Delete omits only that original; Priority
moves it to the front of steering at the next supported steering boundary,
without aborting the main turn or subagents. For a follow-up-only implementation,
Priority stays in FollowUp and moves to that lane's front; it never invents
steering. Replay creates new transport receipts but preserves surviving canonical
`QueueItemId` occurrences. A later user resubmission creates a new occurrence.
Preserve exact source whitespace, duplicate captions/images, command targets,
mode and within-slot order; wire trimming does not redefine retained source.

Partial/foreign clear inventory cannot authorize replay. Recover possible exact
matching originals conservatively and preserve unmatched foreign caption
occurrences. Text-only foreign inventory cannot reconstruct foreign images.
After replay failure return only explicitly refused and never-sent work; accepted
unknown flight is neither replayed nor claimed as unsent recovery.

Stop takes over a pending initial clear without issuing another. During replay,
it waits for the known flight receipt, clears the newly rebuilt accepted queue
once, then aborts. Unknown-flight expiry sends neither another clear nor abort.
Item and Stop observers share the original item operation identity. The item
receipt is the canonical recovery batch, including never-sent work when the Stop
clear result is an error. Retained outcomes and repeated queries are
nondestructive; consumers adopt once by `(operation, full lease)`.

### Host-managed FIFO and explicit Resume

A host-managed queue supplies optional dispatch custody in addition to response
custody. Acquire its transaction hold before the first clear send and retain it
through serial replay, abort, unknown outcomes and conclusive drain. Stop takeover
must overlap holds. A hold release only permits later polling; it never dispatches
inside Drop. Missing custody cannot authorize destructive control.

The generation-local dispatch gate is denied by default. Settings readiness and
exact configuration revision must match at the bounded dispatch commitment;
settings mutation, stop, close, replacement, quarantine and retirement revoke
permission synchronously, even while polling owns the runtime mutex. An exact
Stop cannot be undone by a later readiness tick. Actual dispatch reports the
original queued receipt, consuming only that occurrence, including when its
acceptance Ack or presentation-close observation arrives later.

ACP supplies a separate known-unsent FIFO, bounded to 16 items and 8 MiB including
retained clear/replay provenance. Queued acceptance does not create transcript
history. Only an exact successful active-turn terminal can progress it; cancelled,
failed or changed-configuration turns pause it. Canonical `QueueState` carries
the pause separately from queue captions. No native steering is advertised.

Resume is an explicit exact-head item action under the original completion,
lease and absolute deadline. It uses clear, serial replay and a correlated
`ResumeQueue` Ack while retaining dispatch holds. Revalidate and rebind only
known-unsent payloads to current confirmed settings; never retry an active or
unknown prompt. A malformed success or unknown Resume outcome cannot release
custody. If Stop takes over an accepted Resume, the original clear no longer
proves removal of replayed items: a second conclusive clear is required before
returning those payloads. Release/exit proof requires both physical producer join
and semantic output drain, not process exit alone.

### 4. Validation & error matrix

| Condition | Required result |
| --- | --- |
| Foreign/stale lease or consumed duplicate identity | Typed pre-admission refusal; zero clear sends |
| UI target session differs from its retained recovery owner | Reject before Backend command admission |
| Pending original prompt/settings or incomplete inventory | Immutable cards; no item mutation admission |
| Pending accepted clear/replay and actual runtime mutex WouldBlock | Preserve original owner/receipts/deadline; do not admit a second clear |
| Held observation reaches original deadline | DeadlineExceeded still settles once; late reply cannot revive it |
| Wrong-command/foreign/duplicate/late reply | No phase advancement, replay or terminal replacement |
| Clear rejection/deadline | Retained compound error; no automatic replay |
| Refused replay | Recover refused flight and never-sent tail, once |
| Unknown accepted flight/deadline | Exclude flight from unsent recovery; no retry |
| Explicit Stop pending clear | One shared clear, then correlated abort |
| Stop after known replay | Clear new accepted inventory once, then abort |
| Abort failure | Preserve exact recovery and report error, even with Stopped |
| Exit/replacement/close/release conflict | Existing lifecycle refusal; preserve eligible unsent work |

### 5. Good / base / bad cases

Good: two equal whitespace captions with equal images retain separate IDs; Edit
returns only the chosen source and resubmission gets a fresh ID. Base: Delete
rebuilds survivors in slot order without touching the visible unsent draft.
Bad: matching captions authorize a stale identity, an unknown replay is retried,
or a Stop observer consumes the canonical item-recovery marker first.

### 6. Tests required / assertion points

Backend `backend/tests/queue_items.rs` drives real public BackendHandle admission,
issued transport IDs, snapshots/subscription, all actions, resubmission, retained
outcomes, stale/consumed/foreign inventory, clear/replay rejection, wrong/late/
duplicate receipts, actual deadline advancement, original-prompt exclusion,
exit and Stop at pending-clear/rebuild/unknown-flight/abort-failure boundaries.
Assert exact text, image multiplicity, order, immutable waiting cards, no replay
and original operation identity independently of terminal disposition.
`typed_item_held_runtime_observation_preserves_unknown_clear_and_replay_ownership`
holds the actual runtime mutex through repeated observation and Stop admission,
asserts the same Pending handle/deadline and one original clear, then releases
and verifies exact canonical recovery/abort. The companion
`typed_item_held_observation_still_expires_at_the_original_deadline` proves held
observation does not renew that deadline or authorize late replay/abort.

Pending maintenance must use the existing `CaptureAttemptError` distinction:
only `MutexWouldBlock` defers observation. `Refused(BackendError)` remains
terminal, including prepared-close Busy and poison/stale/lifecycle errors. Do not
filter every `ErrorCode::Busy` or retry refused transport sends. Admission still
uses the normal BackendError refusal; no public API is added for this repair.

UI `from_backend_stock_root_queue_actions_preserve_exact_drafts` uses real local
Backend and stock Root pointer controls. The eight-scenario
`typed_queue_canonical_recovery_survives_both_stop_receipt_orders` uses controlled
Backend completions for both receipt orders, clear error kinds and active/settled
draft slots; it is not an actual producer deadline test. Keep original extra-send
red receipts and full-suite results separate from later passing controls.
`typed_queue_rejects_another_sessions_target_before_admission` must reject a
foreign item's session before retaining a command under the current session's
draft owner; same-session stale generations still reach authoritative Backend
validation. Its integration red/repair receipts remain distinct from component
acceptance.

### 7. Wrong versus correct

Ordinary Stop recovery is also independently owned returned work. The typed
QueueControlled path keeps its operation/full-lease once-only fence and item
coalescence suppression, but appends exact returned captions and every image
occurrence to the visible Prompt if settlement already rebound it. While still
running it appends to the corresponding queue slots. Content equality and trim
equality are never duplicate-receipt proof. The shared refusal restoration
primitive retains its separate semantics. The correlated legacy clear path uses
the same independent append owner.

Legacy compatibility Stop must retain the original transaction, absolute
deadline and accepted unknown replay flight. No second clear/abort/replay may
precede that flight's acknowledgement. A known queued flight permits a new
correlated clear under the original deadline, followed by bounded abort; an
expired flight cannot authorize either. Only never-sent/refused work is restored
before an unknown outcome. Late replies settle ownership without deadline renewal.
Required controls are `ordinary_stop_after_settled_root_appends_independent_payloads_once`,
the corrected sum-of-independent-images command oracle, and
`d_stop_unknown_replay_keeps_original_deadline_through_ack_clear_abort`
(backend-owned after the UI controller stopped owning the queue deadline).

The private automatic Prompt-adoption owner must also append independently
retained Prompt images, even when equal to current or returned images. The Root
ordinary recovery oracle requires two images before abort, four after recovery
and four on idle Send. This does not change generic same-owner refusal merging.
Final executable tree `2feac61b707049afafeb60d7b2881b4f9e535c9f` has UI910/7
of917, exit101, with the seven historical foundation failures retained. Current
controller195/0, queue43/0, binding7/0, architecture12/0, workspace check and strict
UI Clippy pass. Earlier b757 UI909/8 includes a genuine Root opening admission
Busy before recovery; a later pass does not prove a causal repair of that refusal.
Native LSP confirms30 of50 Rust paths clean,17 inconclusive and1 oversized;
no errors returned does not establish all50 clean. Independent final review and
native/provider acceptance remain separate and open.

```text
Wrong: cards = legacy_host_ledger; on_stop: restore(clear); mark_recovered(operation)
Correct: cards = accepted_typed_snapshot.queue; command(ChangeQueueItem)
         remember_item_operation_before_Stop()
         flush_dirty_editor(); adopt_item_recovery_once(operation, full_lease)
```

Never substitute a retry for a causal repair or infer native/provider acceptance
from virtual/headless controls. Integration receipts live with the archived
composer task.
