# Backend extension replies

[Session contracts](README.md) · [Spec index](../README.md)

## 1. Scope and trigger

Apply this contract to blocking Select, Confirm, Input and Editor replies through
`Command::RespondToExtension`. Fresh independent `check-extension-expiry-order.json`
records PASS for the composed version, dedicated delivery and expiry admission
ordering seam. The approved eleven-path source expansion governs that delivery;
the subsequent repair changes only extension.rs and additive Backend/service tests.
These historical receipts do not establish production typed UI, editor drafts,
host rebinding or full B2-L3/B3/B4/B5 acceptance. See
[the accepted evidence](../../../.archive/10-04-extract-backend-capabilities/research/extension-reply-contract.md#independent-acceptance-after-expiry-order-repair).

## 2. Signatures

```rust
// octarium_api::identity; transparent Serde representation
pub struct ExtensionRequestVersion(std::num::NonZeroU64);
impl ExtensionRequestVersion {
    pub fn new(sequence: std::num::NonZeroU64) -> Self;
    pub fn get(self) -> u64;
}
Command::RespondToExtension {
    lease: RuntimeLease,
    request: String,
    version: ExtensionRequestVersion,
    answer: ExtensionAnswer,
}
SessionSnapshot { extension_request_version: Option<ExtensionRequestVersion>, /* existing fields */ }
// RuntimeService<A>, crate-private
pub(crate) fn deliver_extension_response(&mut self, lease: &RuntimeLease,
    response: ExtensionUiResponse, deadline: Option<Instant>) -> Result<(), BackendError>;
// RuntimeAdapter
fn extension_response_typed(&mut self, session_id: &SessionId,
    response: ExtensionUiResponse) -> Result<(), RuntimeCommandError>;
```

Private Backend `answer_extension` accepts lease/request/version/answer and returns
`Result<CommandResult, BackendError>`. `respond_to_extension` adds the owning
SessionKey to refusal errors. The version field is required without a default.
Zero fails Serde decoding. SessionSnapshot adds only the optional observed token;
request details and the absolute deadline remain in the domain conversation.

## 3. Ownership, admission and publication

Backend's private ExtensionState uses one checked u64 sequence per service lifetime.
Every ExtensionRequest accepted by both actual service generation routing and the
retained resource receives a new nonzero version, including identical ID/method/
payload arrivals. Stale events allocate nothing. Exhaustion first invalidates the
old owner and refuses safely, without wrapping. Close/reopen cannot reset the
counter. Clear, matched expiry, exit, replacement and ended lifecycle invalidate
eligibility. Query, SessionChanged and bootstrap share the constructor and expose
the eligible version without allocating, starting work or renewing deadlines.
The token is an observation of retained eligibility, not proof of current physical
runtime admission. Preparation may retain the same token while replies are refused.

Backend checks scope/current retained generation, pending request ID, matching
version/generation, actual session/workspace preparation and method-compatible
answer. Confirm accepts only Confirm; Select/Input/Editor accept Text; Cancel
maps to Cancelled(true) for every blocking method. Preserve text bytes, including
empty, whitespace and Unicode; do not validate Select text against option labels.

Even an already-expired matched reply enters RuntimeService admission. The service
checks retained lease, lifecycle (close/quarantine/idle-release/stop intent), start
reservation, queue/prompt ownership, try_lock/poison, actual runtime status and
generation, then the original absolute deadline while holding the runtime mutex.
Only its post-validation DeadlineExceeded authorizes matched domain expiry.
This is the current typed expiry boundary. It does not require the former
AppView periodic sweeper or expire a retained dialog merely because a snapshot
or UI clock is old. Pending dialogs keep their identity/deadline until a valid
reply expiry or another genuine lifecycle invalidation; no timer renews the
deadline. The periodic-sweep wording in the historical continuation document
does not govern this seam.
Transport error mapping has no DeadlineExceeded case; do not infer authorization
from error text. Valid expiry clears that request/deadline, adds the domain
diagnostic, invalidates the version and publishes Streaming/Running with zero sends.
Other admission refusals preserve request/deadline/version/source revision/runtime
projection and emit no false Running publication, even after the deadline.

Dedicated typed transport bypasses ordinary host.accepted and supervisor pending
registration. Existing unrelated issued receipts retain kind/context/cursor/deadline.
Success clears only the validated owner and publishes Streaming/Running before
completing the original request with Applied { revision: 0 }. Applied means local
delivery acceptance; no Pi acknowledgement is fabricated. Refusal retains retryable
ownership where still valid. An explicit later eligible retry may send once.
Duplicate answers, observer drop, retained outcome lookup and resync cannot replay
accepted sends. Pre-execution cancellation sends nothing. No environment key,
persistence schema or client draft owner changes in this seam.

### Producer-cleared request

An adapter may publish `SessionEvent::ExtensionRequestResolved { id }` when its
producer has withdrawn or finished the exact blocking request. Normal session and
runtime-generation routing applies first. Only a matching current request ID clears
the dialog and absolute deadline; Backend reconciles and retires its eligible
reply version. Foreign, stale and replacement IDs cannot clear the current owner.
Duplicate resolution is idempotent. This event carries no answer or expiry receipt,
sends no native reply and does not mean the turn settled: only WaitingForInput
returns to Streaming/Running. Adapters must use lifetime-unique local request IDs
within a generation so an old resolution cannot target a replacement.

Codex additionally matches native thread and the original JSON request ID type
before publishing this neutral event. See the
[version-matched protocol investigation](../../plans/10-29-agent-adapter/codex-startup-and-server-requests.md).

## 4. Validation and error matrix

| Condition | Result and effects |
| --- | --- |
| Wrong service/backend/workspace or retained generation | Existing scope/generation error before dialog checks |
| Missing dialog or mismatched request ID | Rejected; replacement untouched |
| Forged/stale version or owner generation | StaleRevision; no expiry of another owner |
| Actual Backend session/workspace preparation | Busy; exact pending state retained |
| Incompatible answer shape | InvalidInput; zero sends |
| Service close/quarantine/stop/idle-release intent | Stopping before expiry |
| Retained start reservation | Starting before expiry |
| Service queue or pending prompt owner | Busy before expiry |
| Runtime mutex held / poisoned | Busy / WorkerFailed before expiry |
| Actual runtime absent / replacement generation | NotRunning / StaleGeneration before expiry |
| Actual matching stopping runtime | Stopping before expiry |
| Matched deadline after all service checks | DeadlineExceeded; matched expiry diagnostic and Running publication; zero sends |
| Typed transport backpressure/disconnect/stopping/invalid command | Backpressure/NotRunning/Stopping/InvalidInput; retain pending state |
| Accepted typed send | Applied; matching dialog cleared and publication precedes completion |

Backend committed session release consumes preparation and is refused by service
Stopping; retained committed workspace preparation refuses Busy. Preserve these
actual owner-specific results. Identity, method and generation precedence remain
as implemented; expiry cannot override an earlier refusal.

## 5. Good, base and bad cases

Good: an expired current Confirm meets a real held clear_queue receipt. Reply
returns Busy, the issued receipt and complete dialog projection remain unchanged,
the subscription stays empty and the extension send counter stays zero.

Base: an expired current Confirm with valid service/runtime authority returns
DeadlineExceeded and publishes its expiry diagnostic and Streaming/Running state.

Bad: an old queued answer shares the replacement's request ID and method. Its
stale version cannot clear, expire or send for that replacement.

## 6. Required tests and accepted evidence

Use real command/query/subscription/bootstrap paths and actual service-issued
correlation for expired queue/stop controls. Compare complete snapshots, absolute
deadline, version/revision/runtime, owner/counter, bootstrap/cursor, empty events,
unchanged start/command counts and zero extension sends. Cover held clear/abort,
real ClearQueue/StopWork phases, stop/idle/close, runtime disappearance/replacement,
held/poisoned mutex and preparation/committed session/workspace release. The new
four Backend tests cover 17 combined refusals. The fifth service test covers an
expired deadline versus an attached-start reservation through a private controlled
fixture; it does not establish public startup execution.

Retain all existing valid-expiry, method/wire, same-ID replacement, scope/reopen,
generation/lock/deadline, exhaustion, retry/cancellation, observer-drop, overflow/
resync, no-replay and unrelated-receipt controls. Preserve every original body and
assertion except the sole approved current-lease fixture migration: route a real
Confirm and supply its observed version while retaining Applied/StaleGeneration
assertions. Fresh independent full Backend353/API18/Pi1 gives 372 distinct passes,
with strict API/Pi/Backend lib+tests Clippy and eleven-path read-only rustfmt.
Backend subsets are included once. The genuine new pre-fix queue/expiry red is
exit101, 0 passed/1 failed; predecessor REWORK with 367 green tests remains separate.
Detailed receipts, stable inputs and remaining limits are in the linked evidence.

## 7. Wrong versus correct

```text
wrong: matched expired deadline -> domain expiry/Running -> bypass service authority
correct: matching identity/version/shape -> authoritative service checks -> deadline
         -> service DeadlineExceeded -> matched expiry/diagnostic/Running
```

Do not expire before service admission, renew the deadline, register an ordinary
receipt, replay a send or treat arbitrary failure prose as validated expiry.

## Fire-and-forget editor observation boundary

The separate composed editor/retirement seam now has independent PASS511 with
acceptance:none. EditorTextVersion is a separate transparent NonZeroU64 identity;
EditorTextObservation contains RuntimeLease/version/exact text and appears as
SessionSnapshot.editor_text. It carries no blocking request, answer, receipt or
deadline and cannot substitute for ExtensionRequestVersion. Set_editor_text keeps
the existing tolerant empty/raw codec and is never answered as a blocking dialog.

Backend allocates only after real routing/resource Applied and genuine lifecycle/
preparation checks, holding actual active admission through sequence/latest
mutation. Active contention/poison preserves old observations; genuine retirement
invalidates once using the existing owner flag through retirement_started. Versions
span ServiceId lifetime and stay independent of dialog/opening/transcript/cursor.
Observation is nonmutating and owns no client draft or consumption state. See
[the executable editor contract](../../../.archive/10-04-extract-backend-capabilities/research/editor-text-observation-contract.md#independent-composed-editor-observation-and-retirement-acceptance)
for lifecycle, successful/failed preparation, exhaustion, hashes, genuine red and
original assertion evidence. Future editor adoption and versioned blocking reply
UI remain separate open gates; this record changes no blocking-reply authority.
