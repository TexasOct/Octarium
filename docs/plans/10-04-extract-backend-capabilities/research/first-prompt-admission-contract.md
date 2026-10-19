# Assigned first-prompt admission, startup and delivery

The bounded seam and eligibility repair now have independent PASS. Follow
[the live delivery contract](../../../spec/backend/first-prompt-delivery-contract.md)
and [acceptance/next-release brief](./verified-first-prompt-and-next-release.md)
for final source semantics and frozen evidence. Pending-review/source-gap statements
below retain their historical scope. Original REWORK/failures remain unchanged;
exact release and broader task/native acceptance remain open.

## 1. Scope and authority

This increment is assigned within the existing in_progress backend-capabilities
task on refactor/backend-capabilities, HEAD 472d33565dea78274d2b98a61bf62c74c76a27cd.
Implementation continuation is already authorized. The initial documentation
recovery recorded the decision and execution contract without Rust/Cargo changes.
The implementation receipt below records the subsequent writer checks. One
source owner implements the tightly coupled
Backend/RuntimeService reservation, deferred intent and completion state, then
fresh independent read-only review assesses the frozen implementation.

Exclusive source lease under crates/minipi-backend/src:

- backend.rs, backend/session.rs, backend/opening.rs, backend/tests.rs.
- sessions/service.rs, sessions/service/tests.rs, sessions/runtime/host.rs.
- Optional new private backend/prompt.rs, registered through backend.rs, if it
  isolates this coherent concern. Keep foo.rs roots and narrow internal helpers.

No resource/settings, session_projection, Pi/domain/UI/persistence/Cargo/API,
dependency/registry, networking/Tokio/SSH or feature-move edits are assigned.
Task-artifact updates are design.md, implement.md and this contract. Existing
preferences, attached settings, dormant failure provenance and opening/history
are protected. Exact release, desktop/L3/B3/B4/B5 and full-task acceptance stay open.

## 2. Existing signatures and chosen receipt seam

Existing public/internal signatures used by this contract:

```rust
Command::Prompt { session: SessionKey, text: String, mode: PromptMode }
RequestHandle<T>::try_poll(&self) -> Result<RequestPoll<T>, BackendError>
Completion<T>::begin_execution(&self) -> Result<bool, BackendError>
Completion<T>::downstream_accepted(&self) -> Result<(), BackendError>
Completion<T>::complete(&self, result: Result<T, BackendError>) -> Result<bool, BackendError>
Query::RequestOutcome { request: RequestId }
CommandResult::Delivered(DeliveryReceipt)
RuntimeService::ensure_runtime(&mut self, id: &SessionId, selection: RecordedSelection)
    -> Result<ExecutionReady, ExecutionFeedback>
RuntimeService::defer_prompt(&mut self, id: &SessionId, text: String,
    queue: bool, mode: ComposerMode)
RuntimeService::flush_deferred_prompt(&mut self, id: &SessionId)
RuntimeService::tick_startups(&mut self, now: Instant)
```

Keep every original Command::Prompt RequestHandle pending until actual downstream
send acceptance or a typed terminal failure. Existing Completion, RetainedOutcome
and RequestOutcome provide the semantic seam. No new Deferred public result or
minipi-api source edit is assigned. DeliveryReceipt contains the original API
RequestId, actual attached RuntimeLease and matching prompt_version. Generation 0
never represents startup or unsent work. Completion already prevents overwriting
Completed; preserve that terminal rule.

Current source gaps, confirmed against the recovery source: backend/session.rs
prompt calls ensure_runtime before waiting for opening reads and returns Delivered
for Starting/attached Busy. deferred_receipt uses lease_for's generation-zero
fallback. A Busy before startup returns before deferring the intent. In service.rs,
tick_startups retries RecordedSelection::default() without opening-read guards;
attached Busy flush lacks a later-tick completion seam. Host defer reuses an
identical version and replaces a changed intent in its single slot. Backend
execute_command presently settles prompt completion immediately. These are
unimplemented gaps, not behaviors accepted by the earlier opening PASS.

## 3. Ownership and sequencing

Implementation continuation uses private backend/prompt.rs for the API observer
slot and RuntimeService for selected startup and transport acceptance. The fresh
source/index capture is /tmp/mpi-check/first-prompt-91466/baseline.tar; its index
entry hash matches the protected current staging. The supervisor approved an
asynchronous fixture migration: capture the real pending version before start,
then compare it with the receipt after acceptance. Preserve the final cleared-slot
assertion and inventory the changed chronology.

Backend retains actual original API completions and pending/terminal outcomes.
RuntimeService owns transport-issued IDs, deferred host intent, start reservation
and actual generation. Keep the Pi request ID internal. Dropping handles or
subscriptions removes observation without cancelling or replaying admitted work.

Retain the first admitted intent while matching history/catalog reads run.
Those reads consume zero supervisor-contention retries and schedule no runtime
start. At the actual eligible start, after matching reads and explicit choices,
capture effective provider/model/thinking as separate argv values. Retain that
selection across runtime-lock retries and throughout the worker start-token
lifetime; retry cannot substitute defaults or recapture a newer choice.

Check actual service-owned preparation, retained incarnation/open/close ownership,
opening/source/catalog guards and runtime generation. Prepare then Cancel cannot
revive deferred or start tokens. A settled read failure terminates the unsent
request honestly; explicit fresh recovery/new admission is required. Busy and
Starting keep unsent work within bounded retry/deadline policy. Start/delivery
failures, exhaustion and timeout settle every owning API request.

Preserve host single-slot semantics: identical unsent submissions share the same
nonzero version and one actual send, but each original admitted request retains
its own outcome. A changed unsent intent supersedes the old slot and settles its
old observers with session-scoped Cancelled. Once downstream accepts, that prompt
cannot be superseded or replayed. If current queue semantics contradict this,
ask the supervisor before changing behavior.

Only actual send acceptance advances downstream_accepted for the owning
completions, completes Delivered and clears the matching intent. Bind delivery
to its version/start token/actual generation before adopting it. RequestOutcome
must agree with handles while pending, delivered or failed. Add an event only
if an existing semantic consumer needs one, within the current API vocabulary.
A late delivery cannot clear later client edits; preserve version guards and
the client-owned draft boundary without editing UI.

## 4. Validation and error matrix

Use existing BackendError/ErrorCode with the owning SessionKey. This mapping
guides the assigned implementation; it is not a new executed receipt.

| Condition | Required outcome |
| --- | --- |
| Service queue rejects admission | Existing QueueFull/Closed; no admitted handle or fabricated receipt |
| Empty prompt or absent retained resource | InvalidInput/NotOpen before start/send |
| Matching opening reads pending | Handle/retained outcome pending; zero start and zero contention retries |
| Settled history/catalog read failure | ReadFailed terminal; fresh explicit recovery and new admission required |
| Busy/Starting before acceptance | Keep unsent version and captured selection; pending within bounded policy |
| Identical unsent submission | Same nonzero version, one actual send, separate original request outcomes |
| Changed unsent submission | Old observers terminal session-scoped Cancelled; replacement gets new version |
| Actual preparation or changed incarnation/close ownership | Refuse/terminate unsent work with existing lifecycle Rejected/NotOpen; retire tokens synchronously |
| Advanced source/catalog guard invalidates captured work | Typed stale/refusal outcome; no adoption under obsolete guards |
| Backpressure/disconnect | Backpressure/NotRunning terminal for unsent delivery; no automatic replay |
| Start failure or retry exhaustion | WorkerFailed terminal with actual cause; no false Delivered |
| Startup/delivery deadline | DeadlineExceeded terminal; retired late start never delivers |
| Stale/replaced generation at delivery | StaleGeneration or matching lifecycle refusal; no replacement-generation send |
| Actual downstream send accepted | DownstreamAccepted then terminal Delivered with real lease and original RequestId |
| Already Completed | Never overwrite or replay; retain terminal query outcome |

Existing cancellation-before-execution and too-late/uncertain cancellation rules
remain intact. Supersession of unsent slot observers is explicit backend terminal
completion, not a change to public cancellation semantics. Freeze any additional
error detail/branch mapping against actual source and tests before handoff.

## 5. Good, base and bad cases

Good: two identical API prompts remain pending behind held catalog/history work,
share one intent version, start once with the final eligible selection and each
receive Delivered naming their own RequestId and the same real runtime lease.
Base: a ready attached send accepts immediately and completes its original handle.
Bad: return Delivered with generation 0, spend retries while opening reads run,
replace captured argv with defaults, or leave an old observer pending after the
single-slot intent changes.

## 6. Execution and required controls

Before source edits, capture/fingerprint actual compiled inputs and assertion
inventories outside the checkout, including concurrent composition. Recovery
snapshot first-prompt-start-xfidz52m has 482 files and zero capture drift. Its
capture.json stagedPaths=473 counts all entries; index-update.json reports 89
staged modified paths. Protect current tree 78baaab5cd580eafb6e87735ae9596d34a3042fd
and text-entry SHA-256 35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a.
noStagedFiles=false; never stage/unstage/restore the old 56-path tree.

Preserve backend49 controls and original37/47 identities/assertions, sessions64
and old resource tests. Honest async fixture migrations may add pumping/held jobs
while retaining original identities and assertions. Inventory each changed body,
assertion and justification; no weakened/skipped checks or fabricated generations.

Production-path controls must cover saved/new sessions and exact header/path/argv;
both history/catalog orders; load failure and repaired explicit recovery; late
explicit choice; held supervisor lock with selection-preserving retries/exhaustion;
duplicate/changed submissions; attached-send Busy followed by drain; backpressure,
disconnect, start failure/timeout; stale start, close/reopen and actual prepare/cancel;
handle/observer removal and retained query outcomes. Assert one actual start/send,
no automatic rename/setters/replay, unchanged full JSONL bytes, actual nonzero
generation/version and guards against clearing later edits. Use configured
WorkerSpawner, existing adapter, actual Backend admissions and pump. Direct
private-field assignments alone do not establish production behavior.

Read-only references under crates/minipi-ui/src/ui/sessions/controller are
runtime.rs, commands.rs, tests/opening.rs and tests/deferred.rs. Preserve reference
contracts dormant_tabs_select_independently_and_first_prompt_captures_parameters_once,
first_prompt_is_delivered_once_without_automatic_rename and
deferred_delivery_does_not_clear_later_unsubmitted_edits. Reading them is not newly
executed UI acceptance.

Run complete backend::tests, sessions::, Pi history:: groups and existing API
service_semantics tests if applicable. Run strict backend lib/tests Clippy,
scoped edition-2024 rustfmt/skip_children and diff whitespace. Use direct serial
Cargo --locked --offline -j1, sensitive tests --test-threads=1,
CARGO_TARGET_DIR=/tmp/mpi-check/target and stable TMPDIR/TMP/TEMP. Check only relevant
checkout/target ownership and preserve other worktree owners. Save complete logs,
actual exits/counts, failures and before/after hashes; drift invalidates affected
evidence. No Cargo command runs in this documentation recovery.

## 7. Wrong versus correct and acceptance boundary

```text
wrong: admit -> return generation-zero Delivered -> attach -> send later
correct: admit -> retain pending handle -> eligible captured start -> actual send -> Delivered
```

The previous documentation child ended with automatic rejection
`Staged index changed after launch.` Preserve its original report/metadata and
the original REWORK/red/capacity/HTTP2 receipts. Intermediate equality checks do
not replace final host acceptance. The genuine opening PASS remains tied to its
308 frozen inputs; 39 later concurrent source/resource changes and later staging
do not gain acceptance from those old checks. New composed inputs require fresh
verification and independent review. Exact release, desktop/L3/B3/B4/B5,
UI521/18, workspace fmt exit1, native/installed-SDK and actual provider execution
remain open.

## 8. Implementation writer receipt

The implementation keeps original Prompt completions in private backend/prompt.rs.
The runtime host remains the single unsent intent/version owner. RuntimeService
retains captured startup selection across supervisor contention and worker-token
lifetime, records the actual accepted generation lease, and retains private typed
prompt failures by version. Backend advances DownstreamAccepted and terminal
Delivered only after that actual acceptance. Matching observers receive their own
RequestId and the same real lease/version. Changed unsent submissions settle old
observers with session-scoped Cancelled. Pending observers remain queryable even
when the bounded terminal-outcome inventory evicts their earlier pending record.
Terminal outcomes re-enter that bounded inventory in completion order; the pressure
control also verifies honest Expired after terminal eviction, without replay.

Reads hold intent with no startup or contention retry. Settled read failure requires
explicit Retry/Refresh and new prompt admission. Late explicit choices are allowed
while the prompt still waits for history; captured starts preserve their selection.
Prepare/Cancel retires unsent work synchronously. A late retired start is stopped
without removing a reopened retained identity. Attached Busy delivery is retried;
backpressure/disconnect, stale generation/source/catalog, worker failure, bounded
exhaustion and deadline expiry terminate the original request without replay.

Fresh writer evidence is /tmp/mpi-check/first-prompt-91466. Direct serial frozen
checks passed: backend63, sessions66, Pi-history10 and API-service-semantics14,
zero failed/ignored, plus strict backend lib/tests Clippy. Existing fake-process
argv and header controls each passed one test. Scoped rustfmt and whitespace pass.
The 474 repository input hashes match throughout these checks; the broader 6816
existing depfile-source inventory also matches. These are separate inventories.
The protected 473-entry index and cached patch match launch; noStagedFiles=false.
The source/index snapshot includes tracked and nonignored untracked repository
inputs and does not replace the preserved 482-file historical recovery snapshot.

All original backend49 identities remain: 48 bodies are byte-identical. The one
approved asynchronous fixture migration captures the real pending version, checks
Pending/nonzero before acceptance, then compares the delivered version and retains
the final cleared-slot assertion. open_and_attach now settles the real worker
before polling Delivered. The original37/195 and original47/329 inventories retain
all identities; the prior dormant borrow extraction remains historical, and this
increment changes only the approved deferred-fixture chronology. All original64
session bodies remain byte-identical. Fourteen backend and two service controls
were added. Full bodies/assertions and hashes are in assertion-inventory.json.

Preserve backend-2/backend-5 compile failures, backend-3's 57/3 failure, backend-4's
59/1 failure, backend-delivery's 62/1 retention-order failure and unsuccessful
formatter attempts. The final completion-order repair passes the complete scoped
checks on fresh stable fingerprints. Automatic formatting was
confirmed during implementation; frozen checks identify the later stable bytes.
A multi-file apply_patch applied service changes before a later prompt hunk failed;
the paired typed projection was completed against reread source. No whole-patch
replay or historical index restore occurred. Independent read-only review remains
the next gate. These writer receipts close no full-task or native acceptance gate.
The later delivery comparison detected one protected UI transcript-test change
outside the compiled headless scope. Preserve it and the failed broad comparison
in delivery-drift.json; leased source, actual dependency inputs and index still
match. The checked scope does not become whole-checkout/UI acceptance.

## 9. Independent REWORK and assigned eligibility repair

The original check-first-prompt-delivery.json returns REWORK despite its green
scoped checks. RenameSession's ensure_runtime can capture incomplete selection and
attach/flush the shared host slot before matching opening reads settle. Its failed
Starting result needs no retry to trigger that effect. The source-traced bypass
must now have executed actual-command red evidence. The original correlated-history
control holds the runtime lock through projection; retain it and add unlocked order.

Fresh live baseline and exact index/cached patch are captured under
/tmp/mpi-check/prompt-eligibility-f9b5. Protected index hash remains 35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a;
noStagedFiles=false. The original reports remain unchanged. Source lease is the
eight paths in section 1, including private prompt.rs; artifact lease remains
design.md, implement.md and this contract. All other owners remain protected.

Service-owned version eligibility must block incomplete startup selection and
every attachment/flush path. Backend must project ready correlated history and
invalidate stale ownership before authorizing delivery retries. A prompt admitted
while dormant retains its read requirement even if another command already started
a runtime. Failed reads require explicit recovery and fresh admission. Existing
bounded terminal retention, coalescing/supersession, lifecycle and settings contracts
remain intact. Add held-read Rename controls for both orders, failures, actual
worker completion before pump, and unlocked correlated-history ordering. Record
red and green receipts and final fingerprints; independent acceptance stays open.

### Successor writer receipt after HTTP/2 failure

The f9b5 workflow and d5a90 writer ended with Upstream HTTP/2 stream failed;
the required repaired-first-prompt-eligibility.md was absent. Preserve their
metadata/events/output and prompt-http2-partial-pzFn0r recovery copy. The successor
resumed actual partial source without replaying or restoring it. Its fresh baseline,
final receipts and inventories are /tmp/mpi-check/prompt-after-http2-702.

The executed pre-fix rename/history controls each exit 101 with 0 passed/1 failed.
Both actually sent once and completed Delivered prematurely. The first repair
backend attempt remains exit 101, 66 passed/1 failed: the newly added incidental-
runtime fixture expected ReadFailed, while source ownership replacement produces
session-scoped Rejected before read-failure mapping. Only its two new expectations
were corrected to that exact existing ownership outcome. No prior assertion changed.
The successor also preserves its initial formatting exit1 and applies the formatter's
cosmetic changes only to the new retry control, before final fingerprints/checks.

RuntimeService holds an unready version independently of the API observer slot.
ensure_runtime returns Starting before capturing selection for such a version;
attach/flush cannot send it. Backend authorizes the matching version after reads
and input ownership settle. A first admission discards another command's contended
pre-read selection/retry when no worker exists; already-owned prompt startup selection
survives duplicates/replacements. A previously started incompatible runtime produces
Rejected for retired opening ownership, with no prompt send. Failed reads produce
ReadFailed and require explicit recovery/new admission. Existing eligible service
defer_prompt callers retain their behavior; Backend uses the private hold/authorize
seam. No public API or raw protocol seam was added.

Pump pauses prompt delivery through lifecycle attachment, runtime event projection,
opening invalidation/adoption and ownership recheck, then resumes eligible delivery.
An outstanding correlated get_entries receipt also blocks flush, including quota-
retained batches. The unlocked ready-history control now settles StaleRevision
before sending. Original bounded terminal retention, single-slot versions and actual
transport-issued receipts remain intact.

Final direct serial checks pass backend68/sessions67/history10/API14, both existing
Pi fake-process controls (one each), strict backend lib/tests Clippy and eight-path
rustfmt/whitespace. All 474 repository inputs and 6816 existing broader depfile-
source inputs match across verification. Five backend and one service controls are
added; all prior63 backend and prior66 session bodies/assertions remain unchanged.
The original49/37/47 and sessions64 inventories retain the approved historical
migrations. Protected index/cached patch remain unchanged, noStagedFiles=false.
Independent first-prompt acceptance and all broader/native gates remain open.
The later handoff comparison detected protected UI-module spec and UI Markdown
source changes after the successful frozen comparison. Both are preserved;
handoff-drift.json records exact hashes. Leased/headless source, existing broader
dependency inputs and staged blobs still match. These receipts accept neither
the changed UI nor the whole composed checkout.
