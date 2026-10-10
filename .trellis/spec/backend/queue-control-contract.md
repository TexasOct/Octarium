# Backend queue control

## Scope and trigger

The bounded StopWork/ClearQueue and shared request-sequence seam has independent
PASS. This contract covers typed retained outcomes and headless execution only.
Production controller/composer restoration, L3/B3/B4/B5 and full-task acceptance
remain open. See [the evidence and next lease](../../tasks/10-04-extract-backend-capabilities/research/verified-stop-work-and-next-ui.md).

## Signatures

```rust
CommandResult::QueueControlled(QueueControlReceipt)
QueueControlReceipt {
    kind: QueueControlKind, lease: RuntimeLease,
    request: RequestId, operation: RequestId,
    clear: Result<QueuedText, BackendError>,
    abort: Option<Result<(), BackendError>>,
}
QueuedText { steering: Vec<String>, follow_up: Vec<String> }
RequestSequence::new(service: ServiceId) -> RequestSequence
RequestQueue::bounded_with_sequence(sequence: RequestSequence,
    capacity: NonZeroUsize) -> (RequestQueue<P, T>, RequestReceiver<P, T>)
decode_cleared_queue(data: Value) -> ClearedQueue
```

Private Backend methods are `admit_queue_command`, `queue_mutation_guard`,
`pending_queue_outcome`, `advance_queue_controls` and `project_queue_response`.
Private RuntimeService methods are `send_queue_phase`, `validate_queue_lifecycle`,
`queue_response_matches`, `queue_control_pending` and `finish_queue_control`.
Their executable definitions live in backend/queue_control.rs and sessions/service.rs.

## Request, response and ownership contracts

Backend retains each original completion, exact lease/open epoch, kind, first
original operation RequestId, observers, typed phases and one absolute 30-second
deadline. Same-kind pending callers may coalesce with distinct original request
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
| Initial scope/lifecycle/capacity/transport refusal | Normal BackendError before accepted clear |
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
