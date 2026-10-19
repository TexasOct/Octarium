# Backend first-prompt admission and delivery

## 1. Scope and trigger

Apply this contract to original `Command::Prompt` completion ownership in private
`backend/prompt.rs`, startup/delivery in `sessions/service.rs`, and Backend pump
ordering. The recovered independent `check-recovered-prompt-eligibility.json`
records PASS for this bounded headless seam, including the two original REWORK
findings. Exact release has separate bounded independent evidence in
[workspace switching](./workspace-switch-contract.md). StopWork/ClearQueue,
production typed desktop/L3, B3/B4/B5 and full task acceptance remain open.
Preserve [saved opening/history](./saved-opening-history-contract.md),
[settings](./session-settings-contract.md) and
[activated preferences](./client-preference-persistence-contract.md).

## 2. Signatures

Existing typed inputs/results remain unchanged:

```rust
Command::Prompt { session: SessionKey, text: String, mode: PromptMode }
Query::RequestOutcome { request: RequestId }
CommandResult::Delivered(DeliveryReceipt)
```

Source-backed internal methods, with receiver types shown explicitly:

```rust
LocalBackendWorker::admit_prompt(&mut self, key: SessionKey, text: String,
    mode: PromptMode, completion: CommandCompletion)
LocalBackendWorker::pending_prompt_outcome(&self, request: &RequestId)
    -> Option<RetainedOutcome>
LocalBackendWorker::check_prompt_ownership(&mut self)
LocalBackendWorker::advance_prompts(&mut self, now: Instant)
LocalBackendWorker::collect_prompt_delivery(&mut self)
LocalBackendWorker::prompt_reads_ready(&self, key: &SessionKey)
    -> Result<bool, BackendError>
RuntimeService::hold_prompt(&mut self, id: &SessionId, text: String,
    queue: bool, mode: ComposerMode)
RuntimeService::authorize_prompt(&mut self, id: &SessionId, version: u64)
RuntimeService::pause_prompt_delivery(&mut self, paused: bool)
RuntimeService::ensure_runtime(&mut self, id: &SessionId, selection: RecordedSelection)
    -> Result<ExecutionReady, ExecutionFeedback>
RuntimeService::flush_deferred_prompt(&mut self, id: &SessionId)
RuntimeService::delivered_prompt(&self, id: &SessionId) -> Option<(u64, RuntimeLease)>
RuntimeService::prompt_failure(&self, id: &SessionId) -> Option<(u64, PromptFailure)>
RuntimeService::retire_prompt(&mut self, id: &SessionId)
```

Worker methods are `pub(super)` in private modules. Hold/authorize/pause and
delivery/failure/retirement helpers are `pub(crate)` for actual internal callers.
No public Deferred result, raw Pi bridge, API edit or new event was introduced.

## 3. Ownership, readiness and completion

Backend retains each original admitted completion and its queryable outcome.
RuntimeService/host alone owns the single unsent intent version, startup
reservation and transport-issued receipts. Dropping a handle or subscription
removes observation without cancelling admitted work or replaying it.

`hold_prompt` stores an unready version. `ensure_runtime` rejects an unready
current slot with Starting before attached/start-token readiness, supervisor
access or selection capture. RenameSession and attached settings startup converge
on that guard. Attachment can progress, but flush requires the authorized matching
version. Existing eligible service `defer_prompt` callers retain their behavior.

Matching history/catalog reads spend zero startup contention attempts. After
successful inputs and explicit choices settle, capture separate provider/model/
thinking argv once, preserving them across contention and worker-token lifetime.
First admission discards another command's contended pre-read retry/selection if
no worker exists; already-owned prompt startup selection survives identical or
changed admissions. A previously started incompatible runtime cannot receive
the prompt: opening incarnation replacement rejects old ownership first.
Settled read failure requires explicit recovery and fresh admission.

Pump pauses delivery through startup ticking, lifecycle adoption, runtime routing
and correlated projection, settings deadlines, opening invalidation/adoption and
prompt ownership recheck. It resumes before eligible delivery retries. Flush also
waits behind outstanding correlated `get_entries`, including quota-retained batch
tails. A ready history batch therefore updates source ownership before an unlocked
send retry. Startup deadlines still precede lifecycle adoption.

Identical unsent prompts share a nonzero version and one send, with separate
original observers. Changed intent cancels old observers with the owning SessionKey
and retains captured startup ownership. Only actual send acceptance under the
runtime mutex/current-generation check advances `downstream_accepted`, clears the
matching host slot and completes Delivered with each original RequestId, actual
nonzero RuntimeLease and matching version. Completed is never overwritten.
Pending observer lookup survives bounded outcome pressure; terminal retention
starts in completion order, with Expired after eviction and no replay.
Client drafts retain their separate version guard; these headless receipts do
not establish a typed production UI consumer.

## 4. Validation and error matrix

| Condition | Result |
| --- | --- |
| Queue admission full/closed | QueueFull/Closed; no admitted handle |
| Empty text / absent retained open resource | InvalidInput / NotOpen before start/send |
| Matching reads pending | Pending handle/query; zero prompt start, selection capture or contention attempts; incidental rename returns Starting |
| Settled saved-history/catalog failure | ReadFailed; no send/replay; explicit recovery and fresh admission |
| Incidental worker predates ready reads | Rejected, `opening inputs were superseded`, before incompatible-generation send |
| Eligible startup or attached-send Busy/Starting | Pending bounded work; retain selection/version |
| Changed unsent intent | Old observers Cancelled, `unsent prompt superseded` |
| Advanced captured history | StaleRevision, `prompt history source advanced before acceptance` |
| Superseded catalog / opening incarnation | Rejected; retire owning unsent work |
| Replaced runtime generation | StaleGeneration before send |
| Actual close/workspace preparation or ended ownership | Rejected / NotOpen; synchronous retirement; Cancel cannot revive tokens |
| Backpressure / disconnect | Backpressure / NotRunning; terminal, no replay |
| Start failure or bounded retry exhaustion | WorkerFailed with actual cause |
| Startup/delivery expiry | DeadlineExceeded; late worker cannot deliver |
| Actual transport acceptance | DownstreamAccepted then Delivered; retained query agrees within inventory lifetime |

## 5. Good, base and bad cases

Good: Prompt then a failed RenameSession while reads are held produces no
premature start/send. Both worker orders eventually deliver once with eligible
selection, or terminate honestly on failure. Base: an attached eligible send
completes with the original API identity and actual lease. Bad: incidental
attachment flushes an unready host slot, or a ready history batch loses the race
to an unlocked retry using stale source ownership.

## 6. Executed checks and required assertions

Independent `/tmp/mpi-check/recovered-independent-702` logs and actual exits record
backend68, sessions67, Pi-history10, API14 and both existing Pi fake-process
controls (one each): 161 distinct passes, zero failed/ignored. Strict backend
lib/tests Clippy, eight-path scoped rustfmt and whitespace checks exit 0.
All 7116 repository/dependency byte/mode inputs match; this combines 300 current
crate/Cargo paths with 6816 broader cached depfile inputs, which are not an exact
compile graph. No full unfiltered backend294 suite is claimed.

Preserve prior63 backend/prior66 session bodies and assertions, original49/37/47
and sessions64 inventories, approved asynchronous fixture chronology and earlier
borrow extraction. The independent current-body comparison covers 589 original
comparisons and all added bodies. Five backend and one service repair controls
cover both read orders, failures/recovery, identical/changed intents, incidental
worker completion before pump, pre-read contention selection and unlocked ready
history. Assert actual admissions, pending handle/query, zero premature send,
eligible selection, one real start/send or typed failure, and complete unchanged
JSONL bytes. Preserve the earlier locked-history control.

The original pre-fix rename/history controls each remain exit101, 0 passed/1
failed/0 ignored/289 filtered, with actual premature send/Delivered. The interrupted
backend-1 remains 66/1 exit101; the new incidental fixture's ReadFailed expectation
was corrected to source-owned Rejected without changing prior assertions.
Original REWORK, HTTP/2 interruption/missing report, failed formatter/broad
comparisons and documentation staged-index rejection remain unchanged.
Detailed evidence and the next bounded release brief are in
[the acceptance record](../../evidence/10-04-extract-backend-capabilities/research/verified-first-prompt-and-next-release.md).
Documentation runs no Rust/Cargo checks. UI521/18, workspace fmt exit1, native,
installed SDK and actual provider execution remain unresolved or unverified.

## 7. Wrong versus correct

```text
wrong: held reads -> Rename starts -> attachment flushes -> premature Delivered
correct: hold unready version -> guarded start/attach/flush -> settled inputs -> actual acceptance
wrong: unlocked retry sends -> project ready get_entries -> invalidate too late
correct: pause delivery -> project/invalidate/recheck -> authorize matching version -> retry
```
