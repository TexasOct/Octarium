# StopWork/ClearQueue admission contract

Fresh independent PASS now accepts this bounded seam. See
[the acceptance record](./verified-stop-work-and-next-ui.md) and
[live executable contract](../../../spec/backend/queue-control-contract.md).
Pending-independent-review statements below describe the historical writer
handoff. Original failed verdicts and raw exits remain unchanged; production UI
and full-task acceptance remain open.

The current authorized lease implements the typed queue-control result and
ownership described in ../design.md, under the ordered plan in ../implement.md.
Exact-release independent PASS is the protected prerequisite. This increment
does not accept the production UI or close B2/L3/B3/B4/B5.

Backend owns each original completion, first-original operation ID, observers,
typed clear/abort phases and total deadline. RuntimeService/host owns actual Pi
IDs, pending correlation and attached-generation transport checks. Correlation
runs once after existing generation routing. Backend holds no transport receipt.
Terminal Query::RequestOutcome reads are nondestructive.

Fresh production observer/repeated-query controls exposed overlapping command and
query RequestId sequences. Supervisor approval `7aed9784-b9bc-4d4c-9e90-53699dfb5d72`
grants requests.rs for a shared
service-bound allocator and one additional constructor, wired into LocalBackend.
Preserve RequestQueue::bounded compatibility and nonblocking bounded admission.
Existing bodies remain protected; controls-2 retains actual13/4 exit101 evidence.

Wire references read: selected managed SDK 1.1.0 docs/rpc-commands.md clear_queue
and dist/modes/rpc/rpc-mode.js clear_queue/abort cases. Successful clear data has
steering/followUp arrays. Existing UI response_text_list filters strings and joins
with two newlines; projection sends abort after a matching failed clear without
restoring drafts. API lists preserve exact strings/order; all draft consumption
and persistence remain client-owned and unimplemented here.

Entry snapshot: /Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/stop-work-start-UDJNTD.
Its489 files/modes and accepted reports remain protected. Staging has89 changed
paths; text-index SHA25635d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a.
noStagedFiles=false. Preserve staged blobs; no stage/restore/commit/archive.

Original fixture approval covers only the clear/stop Applied-to-Pending/reply/
QueueControlled migration in clear_queue_stop_work_and_release_use_the_exact_lease.
Process-attached, stale-service and actual queued release/exact lease assertions
are protected. Other original bodies and assertions must remain unchanged.

Required errors: normal pre-admission refusals; compound phase results after clear
acceptance. Matching clear rejection still authorizes one revalidated abort.
Unmatched/foreign/timeout clear never does. A successful clear survives failed
abort and repeated lookup. One absolute30-second deadline bounds both phases and
all observers; no send replay, timeout renewal or late terminal replacement.

## Delivered signatures and phase ownership

```rust
CommandResult::QueueControlled(QueueControlReceipt)
QueueControlReceipt { kind: QueueControlKind, lease: RuntimeLease,
    request: RequestId, operation: RequestId,
    clear: Result<QueuedText, BackendError>,
    abort: Option<Result<(), BackendError>> }
QueuedText { steering: Vec<String>, follow_up: Vec<String> }
RequestSequence::new(service: ServiceId) -> RequestSequence
RequestQueue::bounded_with_sequence(sequence: RequestSequence,
    capacity: NonZeroUsize) -> (RequestQueue<P, T>, RequestReceiver<P, T>)
decode_cleared_queue(data: Value) -> ClearedQueue
```

RuntimeService private methods are `send_queue_phase(&mut self,
lease: &RuntimeLease, abort: bool, deadline: Instant) -> Result<(), BackendError>`,
`validate_queue_lifecycle(&self, lease: &RuntimeLease) -> Result<(), BackendError>`,
`queue_response_matches(&self, id: &SessionId, request: &str,
command: Option<&str>) -> bool`, `queue_control_pending(&self, id: &SessionId)
-> bool` and `finish_queue_control(&mut self, lease: &RuntimeLease,
deadline: Instant)`. Actual transport admission rechecks supervisor status and
generation while holding its mutex; only accepted sends create host receipts.
Host queue_control_deadline protects idle/ensure/flush and mutation sends.
Read-only settings/history sends retain their existing behavior.

Backend private methods are `admit_queue_command(&mut self, command: &Command,
completion: CommandCompletion) -> bool`, `queue_mutation_guard(&self,
command: &Command) -> Result<(), BackendError>`, `pending_queue_outcome(&self,
request: &RequestId) -> Option<RetainedOutcome>`, `advance_queue_controls(&mut self,
now: Instant)` and `project_queue_response(&mut self, id: &SessionId,
generation: u64, receipt: PendingCommand, response: RpcResponse)`. The transient
receipt argument is consumed once from the host; Backend stores no Pi ID or
duplicate transport receipt. Backend stores exact lease/open epoch, kind,
first-original operation ID, one absolute deadline, typed phases and original
observers. Termination clears only this operation's clear/abort host receipts.
Replacement cleanup matches the owning deadline and leaves other receipts alone.

Matching clear text is decoded before abort lifecycle preflight. A real runtime
replacement between exact routing and abort preflight leaves successful clear
text and StaleGeneration abort failure; no abort reaches the replacement. The
controlled test drives service/resource routing and production projection with
actual issued IDs and an actual fake-runtime replacement start. Fully late
responses after terminal lifecycle failure cannot replace retained outcomes.

## Error and compatibility details

| Condition | Terminal evidence |
| --- | --- |
| Pre-execution cancellation | Cancelled; zero clear/abort sends |
| Scope, lifecycle, capacity or initial transport refusal | Normal BackendError before accepted clear |
| Matching clear success | Exact tolerant typed lists; ClearQueue ends, StopWork attempts one abort |
| Matching clear rejection | Rejected clear; StopWork still attempts one revalidated abort |
| Unknown/foreign/wrong-command/stale-generation reply | No acknowledgement or abort authorization; original operation stays pending |
| Abort delivery or acknowledgement failure | Compound receipt retains successful clear text and distinct abort error |
| Clear deadline | DeadlineExceeded clear, abort None; no abort/replay |
| Abort deadline | Preserve clear result and DeadlineExceeded abort |
| Routed exit / actual disappearance before route | NotRunning / StaleGeneration, respectively, from existing lease/capture authority |
| Close/release intent, poisoned mutex or contention | Stopping, WorkerFailed or Busy phase error; no replay |
| Mixed queue operation / observer capacity | Busy; existing pending ownership stays |

`None` abort means abort was never issued or intended. A failed intended abort
send is `Some(Err(...))`. Terminal outer Ok only means phase evidence is complete;
clients must inspect both results. Semantic list normalization does not alter
RpcResponse raw, absent/present-null data or unknown fields. Query results and
observer clones read the same text nondestructively. No UI restore, client draft
consumption claim or backend draft persistence is implemented.

The shared RequestSequence binds immutable ServiceId to one Arc-owned Mutex<u64>.
Related queues clone that same sequence; there is no global registry or offset.
The allocator uses try_lock and checked_add; full/closed refusal does not advance
it or expose an ID. LocalBackend command/query admissions therefore interleave
under one service namespace. Old bounded callers retain their isolated signature
and behavior. API controls use real queue admissions; backend controls prove
distinct interleaved IDs and repeated original terminal RequestOutcome retention.

## Current evidence and preserved failures

Evidence is under /tmp/mpi-check/stop-work-cd65. Entry489 files/modes matched the
parent capture except the two deliberately edited planning artifacts. Original
body inventory covers backend80, sessions69, API14 and response2. Only the approved
clear/stop chronology migration differs: original4 assertion macros remain and
15 stronger pending/phase/identity/text assertions are added. Other79 backend,
all69 sessions,14 API and2 Pi response bodies are byte-identical. Complete body
inventories, phase control logs, staged/cached patches and fingerprints remain
external for review.

Pre-fix red.log is actual exit101,0 passed/2 failed: clear completed early and
abort sent while clear was held. sequence-red.log is actual exit101,0/1, exposing
independent command/query sequence chronology. controls-1.log retains compile101
for a new fixture's missing Backpressure capacity. controls-2.log retains13/4
exit101: original outcome collision, bounded lookup collision, source-owned exit
mapping and a new service fixture that reused Running instead of stop/start.
The production allocator repair plus source-backed new-fixture corrections pass
controls-3.log18/0. The later matching-clear/abort-preflight race control passes1/0.
All failed predecessors remain failed and intact.

The first final batch passed233 scoped tests and strict Clippy; pass2 passed234.
Final pass3 passes235: backend99/sessions71/API16/protocol37/history10/argv1/header1,
all0 failed/0 ignored, plus strict API/Pi/backend lib+tests Clippy. The matching-clear/
abort-preflight race control passes1/0. A real1025-terminal ClearQueue control found
global lookup eviction still left text owned by the backend completion registry:
terminal-red.log is exit101,0/1. Queue-only bounded terminal-ID eviction removes
expired queue completions, retains Expired lookup and leaves surviving client
observers untouched; terminal-green.log passes1/0. Pending queue observers and
terminal queue ownership each cap1024; metadata uses original API IDs, never
transport receipts. Prepass3 comparison against intentionally superseded pass2
source inputs fails exit1 and is retained in preservation-prepass3.log/json.
Fresh final source/dependency before/after comparison is the acceptance scope.
Independent check remains required. Prior exact-release/first-prompt/
opening/settings/preference PASS records and historical red101/REWORK/HTTP2/
missing-report/index/whitelist failures remain unchanged. UI521/18, workspace
fmt exit1, native/installed-SDK/actual Pi/provider/network/full-task gates stay open.
