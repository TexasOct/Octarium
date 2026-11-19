# Backend first-prompt admission and delivery

[Session contracts](README.md) · [Spec index](../README.md)

## 1. Scope and trigger

Apply this contract to original `Command::Prompt` completion ownership in private
`backend/prompt.rs`, startup/delivery in `sessions/service.rs`, and Backend pump
ordering. The recovered independent `check-recovered-prompt-eligibility.json`
records historical PASS for this bounded headless seam, including the two
original REWORK findings. Exact release has separate bounded independent evidence
in [workspace switching](../workspace/workspace-switch-contract.md). Those receipts do not
establish StopWork/ClearQueue, production typed desktop/L3, B3/B4/B5 or full task
acceptance; current requirements and execution evidence have separate scopes.
Preserve [saved opening/history](saved-opening-history-contract.md),
[settings](session-settings-contract.md) and
[activated preferences](../workspace/client-preference-persistence-contract.md).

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

### Native identity before first delivery

`AgentRuntimeHost::start` returns `AgentStartResult { generation, native }`.
Pi confirms native identity with a private startup `get_state`; Codex confirms
`thread/start` or `thread/resume` and captured CODEX_HOME. The directory validates
and atomically persists that identity against current membership before returning
startup success. `RuntimeService` retains the confirmed identity and gates
`flush_deferred_prompt` on it. Neither a Running status nor a settings readback
substitutes for this barrier. Failure or conflicting identity leaves the prompt
unsent and initiates a bounded stop off the event pump. The exact child/generation
and producer custody remain owned until physical stop and drain are proven; a
start error, timed-out stop or empty output is not that proof. Later readbacks
validate the native ID, never compare it with the unrelated local resource ID.

The local reserved fresh-start continuation opens only a new Pathless retained
owner for the existing reservation. Its exact nonzero membership epoch and
recorded selection survive startup; saved/confirmed source substitution and
joining an already-running generation are refused. Final confirmation rechecks
current owner, agent and epoch in the durable transaction and rejects any
competing native binding, including an identical one. Speculative process startup
may precede that confirmation, but reserved Prompt delivery may not. Cancellation
acts only on the original retained owner, without stopping a replacement or
discarding close-preparation custody.

### Current lifetime and exact retirement continuation

Typed Backend owns admitted prompt completions; the SharedApplication client
retains its separate draft custody. A healthy started runtime remains available
after quiet time, parent settlement or provider errors. These observations do
not authorize disposal. Automatic idle retirement is an injected test seam,
not the production lifetime policy.

An open, non-quarantined session may retain an unsent prompt during its own
unresolved automatic retirement when service retirement and session/workspace
preparation guards permit it. Retain the captured retirement generation, exact
payload/version and original observers. The API handle stays pending; the old
UI expectation of immediate `Stopping` is not the rule for this eligible case.
Neither late activity nor a projected Running state authorizes an early send.

Waiting at this seam starts one absolute 30-second prompt deadline. Identical
admission, changed payload within that retained owner, and successful stop
continuation do not renew it. The exact stop independently retains its original
10-second deadline under the workspace release contract.

No terminal stop result means keep waiting without sending or starting a
replacement. A retained failure terminates the original unsent observers with
that failure. Only a successful result for the captured retirement, with no
remaining attachment, permits normal input/settings eligibility, startup and
delivery to resume once. Acceptance under the actual runtime mutex/current
generation ends that intent permanently. Close, quarantine, preparation,
source/owner invalidation and foreign/uncertain outcomes retain their guards.

`NotRunning` or `Busy` alone cannot complete a retirement, detach its owner or
authorize a restart. There is no typed automatic absence-repair protocol that
synthesizes a successful stop from these statuses. A later explicit retry is a
new request; it cannot replay or revive a terminal observer. This replaces the
former controller's absence-reconciliation and off-frame recheck requirements.
Terminal refusal restores client-owned input through the current
[composer rules](session-composer-transitions-contract.md), not the former
empty-original-slot-only policy.

### Prompt ownership and guarded delivery

Backend retains each original admitted completion and its queryable outcome.
RuntimeService/host alone owns the single unsent intent version, startup
reservation and transport-issued receipts. Dropping a handle or subscription
removes observation without cancelling admitted work or replaying it.

`hold_prompt` stores an unready version. `ensure_runtime` rejects an unready
current slot with Starting before attached/start-token readiness, supervisor
access or selection capture. RenameSession and attached settings startup converge
on that guard. Backend retains RenameSession through its own successful read
fence and exact attachment; it cannot authorize a held first prompt or start
through failed reads. Attachment can progress, but prompt flush requires the
authorized matching version. Existing eligible service `defer_prompt` callers retain their behavior.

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

For session-discovered input policy, disconnected first-input admission owns
runtime connection, correlated settings/history bootstrap and eventual delivery
under the same original completion and deadline; Connect is optional, not a
prerequisite. Disconnected drafts may stage images, but staging does not authorize
sending them. Delivery validates negotiated payload support and exact serialized
content limits immediately before effect. An attached session with missing policy
still refuses image admission. An unsolicited selection alone cannot release the
bootstrap wait. Settings readiness does not substitute for native identity
persistence or authorize an uncertain mutation.

A disconnected session-discovered first input may adopt its own attachment's
history once. This handoff requires the original opening and owner, unchanged
pre-mutation history and queue fences, exact generation and settings context, and
the exact accepted bootstrap history receipt and cursor form. Before that read,
only explicitly producer-marked continuation of Load-seeded entries may advance
its captures. The producer closes that privilege permanently on its first
successful history read or accepted input; ordinary updates, new entries and
unrelated replacements cannot borrow it. The correlated bootstrap history
application consumes the input's handoff. Unsent replacements inherit the original
captures, privilege and deadline; they cannot repair a stale source.

Queued Steer/FollowUp admission captures a separate destructive history-source
epoch. Ordinary live appends and non-destructive incremental reads may precede
queued acceptance without superseding it. Full replacement, clearing, compaction
and unrestricted conversation mutation still invalidate it. Ordinary Prompt keeps
its stricter append fence. Changing an unsent intent's mode or payload inherits
both original captures; it cannot rebase stale ownership. Explicit command targets
also retain their original lease/inventory provenance through admission and
recovery, and are independently revalidated before dispatch.

### B5-37 settings failure policy completion

The original settings contract guarded local choices without explicitly deciding
Prompt behavior. B5-37 completes that policy: actual settled `Sync` or
`UnknownOutcome` refuses new and still-unsent same-owner Prompts with `Busy` and
an explicit Refresh/Retry diagnostic. Preserve the original settings provenance
and exact once-only UI draft/image/slot recovery. Only successful explicit
Refresh/Retry followed by a new RequestId may deliver; the refused observer is
terminal and cannot automatically replay. This completion is pending independent
source-bound validation and review, not a historical acceptance claim.

The original uncertain failure remains visible throughout pending or failed
explicit recovery. Only successful adoption of that explicitly armed settings
context clears it; merely beginning Refresh/Retry, or completing an unrelated
background operation, is insufficient. Attached recovery accounts for all three
matched reads; dormant recovery accounts for the matched catalog completion.

Keep existing ownership, source and generation error precedence.
Prompt admission captures a private history-authority revision, separate from
the public transcript source revision used for row/cache invalidation. Normalized
live diagnostics, unknown observations, notifications and hook observations
advance presentation sources without advancing history authority. Their raw
payload cannot authorize history mutation. A correlated empty history response
may retain only these live observations under the existing empty history,
settings, usage, cursor and stream guards. Appended entries, actual history
replacement or clearing and unrestricted conversation mutation still invalidate
the prompt with StaleRevision, except for the exact, once-only owned attachment
bootstrap handoff specified above. Readiness alone never rebases a stale prompt.
A genuine exit
can invalidate a previously captured generation before the settings guard; that
observer retains `StaleGeneration` rather than masking the owner change as Busy.
New quarantined/stopping admission keeps authoritative Stopping precedence.
Retained quarantined unsent ownership, while its actual physical stop has not
settled conclusively, keeps its original deadline without a Busy relabel or
deadline renewal; definitive ownership/source/generation invalidation still wins.
Ordinary in-flight synchronization is not failure, existing `ReadFailed` remains,
and accepted native messages/queue entries are untouched. Stop, close and
Refresh/Retry remain available. The Backend must project correlated settings
failure before resuming an unsent flush; an admission-only check is insufficient.
See [settings policy](session-settings-contract.md#b5-37-prompt-policy-completion-pending-independent-acceptance).

## 4. Validation and error matrix

| Condition | Result |
| --- | --- |
| Queue admission full/closed | QueueFull/Closed; no admitted handle |
| Empty text / absent retained open resource | InvalidInput / NotOpen before start/send |
| Matching reads pending | Pending handle/query; zero prompt start, selection capture or contention attempts; incidental rename returns Starting |
| Eligible exact automatic retirement unresolved | Pending original observers; retain payload/version/deadline; no start/send before its successful result |
| Captured retirement succeeds with no attachment | Resume normal eligibility/start/delivery once; do not renew the original deadline |
| Captured retirement fails or another generation is attached | Original terminal error / StaleGeneration; no inferred success or replay |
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
the acceptance record.
Documentation runs no Rust/Cargo checks. UI521/18, workspace fmt exit1, native,
installed SDK and actual provider execution remain unresolved or unverified.

### Current control alignment and acceptance limits

The preceding execution counts describe their historical source versions.
Current contract alignment changes requirements, not those receipts:

| Original control | Current typed requirement |
| --- | --- |
| C1/C7 timeout retry | One exact stop deadline; terminal timeout, no retry or late revival, as specified by workspace switching |
| C2/C10 close acknowledgement and workspace release | Exact owner/generation and drain evidence; retain original observers/progress; foreign acknowledgements cannot complete release |
| C3 automatic absence reconciliation | Wait for exact retirement evidence; a captured absence failure is terminal, never synthesized success |
| C4 replacement/close/preparation guards | Preserve exact owner and refusal guards throughout admission and continuation |
| C5 Busy-triggered absence recheck | Retain the original pending operation or its structured failure; Busy does not grant absence or success |
| C6 automatic recovery failure and empty-slot restoration | Terminal observer failure; client request-owned payload recovery uses composer merge semantics; later explicit retry is separate |
| C8 late activity during reserved stop | No early delivery; eligible original intent may continue once only after exact success |
| C9 periodic dialog sweep | Authoritative reply-admission expiry under the extension-reply contract |
| C11 pending-start close | Distinguish immediate unattached close from exact attached release under retained-runtime ownership |

Controls must follow the complete current lifecycle while preserving payload,
history/settings, lease/generation, stop count, publication and no-replay checks.
The Backend idle controls
`exact_boundary_scheduling_preserves_lease_until_original_stop_and_public_projections_agree`
and `late_applied_activity_cannot_reopen_admission_after_idle_reservation` still
assert immediate `Stopping` for eligible prompts. Their recorded failures remain
failures until their full chronology is migrated and verified; changing this
contract does not make them pass. Fresh reserved startup now has deterministic
pending-start/late-generation and replacement-owner controls. The real directory,
boxed/reserved wrappers and service also test hidden failed-start cleanup across
legacy and bounded polling. These controls do not constitute native desktop or
provider acceptance, and do not close unrelated lifecycle acceptance gates.

## 7. Wrong versus correct

```text
wrong: held reads -> Rename starts -> attachment flushes -> premature Delivered
correct: hold unready version -> guarded start/attach/flush -> settled inputs -> actual acceptance
wrong: unlocked retry sends -> project ready get_entries -> invalidate too late
correct: pause delivery -> project/invalidate/recheck -> authorize matching version -> retry
```
