# Workspace switching and retained resources

[Workspace contracts](README.md) · [Spec index](../README.md)

> Navigation status: the pending selection revision below is a historical
> checkpoint. Current ordinary selection retains workspace owners; follow
> [current B3 disposition](../../plans/current-status.md#后端当前完成到哪里),
> [App resident selection](../../../crates/ui-app/src/app/navigation.rs) and
> [Desktop retained selection](../../../apps/octarium-desktop/src/app/startup/navigation.rs).
> The exact-release and host-binding sections retain their bounded scope;
> ordinary selection and explicit close/rebind are separate routes. The original
> proposal and verification wording below is preserved, not a fresh test result.

## Pending selection policy revision

The user now requires running agents to survive ordinary workspace selection.
The proposed [backend retention design](../../../.archive/10-04-extract-backend-capabilities/research/workspace-agent-retention-design.md)
defines application-owned workspace slots and a foreground-only selection route.
It is design-only pending implementation review. Ordinary selection must not be
migrated to the delivered release/rebind protocol described below.

Sections 1 through 7 record the current legacy stop-before-mount implementation.
Their session/file teardown ordering remains the basis for explicit close and
project removal, but is superseded as the target for ordinary selection by the
linked design. Backend exact-release and headless host-binding PASS records retain
their original bounded scope and provenance; neither establishes agent retention
across workspace selection. Keep these distinctions when implementing or reviewing
the next typed production controller and switch route.

Bounded backend StopWork/ClearQueue now has independent PASS under
[queue control](../sessions/queue-control-contract.md). Its typed returned-text retention
does not accept production composer restoration or workspace/close UI routing.
Older StopWork-pending descriptions retain their historical scope and are
superseded only by that bounded contract.

## 1. Scope

Use this contract when changing workspace selection, file/session close coordination, saved dock restoration, or session catalog discovery. Native-window close and product tab close remain separate flows.

## 2. Interfaces

- `FilesSurface::{begin_close_batch, next_batch_close, batch_close_approved, close_batch_cancelled, cancel_close_batch, validate_close_batch, commit_close_batch}` coordinate retained file resources.
- `SessionController::{prepare_workspace_switch, approve_workspace_switch, cancel_workspace_switch, validate_workspace_switch, commit_workspace_switch, workspace_release_progress}` use a switch token and captured runtime generation.
- `WorkspaceDock::load(DockSnapshot, window, cx)` converts neutral saved data inside UI and translates the validated center tree to GPUI `DockLayout` using retained entities and payload-preserving placeholders. [Workspace Dock Snapshot](workspace-dock-snapshot-contract.md) defines the wire and conversion contract.
- `WorkspaceDock::has_saved_slot(&WorkspaceTabKey)` distinguishes asynchronous placeholder replacement from a new user-opened tab.
- `BackgroundEvent::Sessions(workspace_id, catalog_generation, result)` identifies the discovery request that produced a catalog result.

## 3. Contracts

Prepare sessions before file decisions so idle cleanup cannot stop a captured runtime while the user is deciding. Preparation cannot remove a file buffer, stop a runtime, or change the selected workspace. File Discard records approval without discarding the retained editor. Save uses the existing background write/conflict/recreate path and retains the editor until commit. A save explicitly requested by the user may already have changed disk; cancellation does not undo that write.

File approvals record the editor revision. Every `InputEvent::Change`, including edit followed by undo, invalidates an earlier revision. Automatic clean and saved approvals require a clean resource; explicit Discard may approve a dirty resource, but never an in-flight write. Query and commit validation must use the same predicate.

Session approvals capture identity, switch token, and runtime generation. New prompt submission and extension responses are rejected while prepared. Revalidate every captured session before any commit. A naturally exited or otherwise changed generation requires cancellation and fresh preparation; do not reinterpret it as a successful stop.

Capture the outgoing dock and Files preferences before resource release. Commit is non-cancellable. Keep the outgoing workspace selected until files have torn down and all exact session stops are acknowledged. A process-stop failure can occur after another resource has been released; keep the outgoing controller and report partial teardown rather than claiming rollback or mounting the target.

Load saved dock geometry before reopening descriptors. Asynchronous file/session arrival replaces its saved placeholder using the current live layout, so it does not duplicate a tab or undo a user drag. Filling a saved slot must not select every arriving tab and overwrite the saved active index. Unknown or unavailable leaves retain their original serialized payload.

Catalog discovery populates session rows; it must not reopen a session merely because ownership persists after tab closure. Check both workspace ID and catalog generation before accepting discovery results.

## 4. Validation and errors

| Condition | Required result |
| --- | --- |
| Later file or session decision is Cancel | Same outgoing resources remain mounted; no switch-triggered stop or discard has occurred |
| Edit after approval | File approval fails; no resources are removed by batch preflight |
| Save fails or conflicts | Keep editor and pending decision; do not start session teardown |
| Session generation changes | Reject approval/commit and require fresh preparation |
| Persistence scheduling fails before commit | Keep selected workspace and resources |
| Stop fails after commit starts | Report partial teardown and retain outgoing controller |
| Old A catalog result arrives after A → B → A | Reject its old generation |
| Unknown saved panel | Preserve its source payload rather than erase it on save |

## 5. Examples

Good: approve file A's Discard, then cancel the session decision; A still has its original retained editor and unsaved text.

Base: a clean workspace with no sessions commits without close prompts.

Bad: call ordinary session `request_close` during preparation. An idle runtime may stop immediately, making a later Cancel unable to preserve the old workset.

## 6. Verification

Run the full workspace formatter, locked/offline all-target check/tests and strict Clippy commands in [Directory Structure](../architecture/directory-structure.md). Root commands without `--workspace` select only the default desktop member.

Regression coverage includes file batch Discard/Cancel, save completion retention, edit invalidation, session preflight and exact acknowledgements, later-session cancellation after file approvals, outgoing snapshot capture, target preferences, recursive placeholder replacement, and stale catalog rejection. Native window interaction and unavailable-panel Retry/Remove require separate visual/product checks; passing unit tests does not establish those behaviors.

## 7. Wrong and correct sequence

Wrong: close file A, stop session B, ask about C, then try to undo earlier teardown if C is cancelled.

Correct: prepare all owners, collect decisions while retaining resources, validate every approval, capture the snapshot, commit, wait for exact release acknowledgements, then select and mount the target.

## Backend opening guard during actual preparation

The bounded backend saved-opening/history repair is independently accepted.
`LocalBackendWorker::prepare_workspace_release(&mut self, workspace: WorkspaceKey)
-> Result<CommandResult, BackendError>` inserts service-owned workspace_releases,
then calls invalidate_workspace_opening synchronously within command execution.
Opening discovery, catalog admission and adoption consult that actual state.
`cancel_workspace_release(&mut self, token: PreparationToken)
-> Result<CommandResult, BackendError>` removes the barrier without restoring old
discovery/opening/catalog validity. Prepare then Cancel before another pump still
rejects held pre-transition outcomes. New work during preparation returns Busy;
already-admitted opening/history/catalog work settles with retained Rejected
outcomes. Existing history and explicit choices survive; fresh Open/Refresh/Retry
provides recovery after cancellation.

The two production-path controls use actual Backend commands, held workers in
both orders, retained request lookup, query/events and unchanged JSONL bytes.
See [saved opening/history](../sessions/saved-opening-history-contract.md) for signatures,
error matrix, assertion inventory and independent backend49/sessions64/history10
receipts. Testing only resource.prepare_workspace_switch misses the service
preparation path. The opening PASS alone does not establish release semantics.
The separate bounded release PASS below establishes committed progress and exact
terminal stop/drain ownership. Clear acknowledgement before abort remains open.

## Backend exact release: independently checked bounded contract

### 1. Scope / Trigger

This contract covers `ReleaseSession`, session-close preparation/cancellation/
commitment, workspace-release preparation/approval/validation/cancellation/
commitment and `WorkspaceReleaseProgress`. The independent review passed 175
scoped tests and strict checks on recorded headless inputs. StopWork/ClearQueue,
production typed UI, native checks and full-task acceptance remain separate.
See [the verified release record](../../../.archive/10-04-extract-backend-capabilities/research/verified-exact-release-and-next-stop.md)
for receipts, preserved failures, assertion inventory and continuation proposals.

### 2. Signatures

The existing `Command`/`Query` variants and public DTOs remain unchanged. The
private coordinator requires the original admitted completion:

```rust
// LocalBackendWorker<A>
pub(super) fn capture_release_session(
    &self, key: &SessionKey,
) -> Result<SessionCapture, BackendError>;
pub(super) fn validate_release_capture(
    &self, capture: &SessionCapture,
) -> Result<(), BackendError>;
pub(super) fn validate_release_token(
    &self, token: &PreparationToken,
) -> Result<(), BackendError>;
pub(super) fn validate_workspace_capture(&self, sequence: u64)
    -> Result<(), BackendError>;
pub(super) fn admit_release_command(
    &mut self, command: &Command, completion: CommandCompletion,
) -> bool;
pub(super) fn advance_releases(&mut self, now: Instant);

// RuntimeService<A>
pub(crate) fn release_capture(&self, id: &SessionId)
    -> Result<ReleaseCapture, BackendError>;
pub(crate) fn release_result(&self, id: &SessionId, generation: u64)
    -> Option<Result<(), BackendError>>;
pub(crate) fn release_capacity(&self, additional: usize)
    -> Result<(), BackendError>;
pub(crate) fn stop_generation_until(
    &mut self, id: SessionId, generation: u64, deadline: Instant,
);
pub(crate) fn tick_releases(&mut self, now: Instant);
pub fn stop_generation(&mut self, id: SessionId, generation: u64);
```

These declarations document method signatures, not a new public API. The
synchronous private release/commit dispatch arms return `InvalidInput` when
called without original admission ownership.

### 3. Contracts

Backend owns each original `CommandCompletion`, distinct `RequestId`, pending
lookup through `Query::RequestOutcome`, and retained terminal result. Duplicate
pending session releases/attached close commits share one stop operation but
retain their observers. Workspace duplicate commits share retained progress or
terminal outcome. Observer drop cannot cancel effects or erase results;
request cancellation after commitment returns `TooLate`.

RuntimeService alone owns generation correlation and terminal drain evidence.
One stop operation retains one absolute deadline using the 10-second
`STOP_TIMEOUT`. Workspace leases share the commitment deadline. Duplicates do
not renew it; the worker receives only the remaining time. Pump ticks settle
silent workers. Deadline failure is terminal even if physical stop finishes
later. There is no timeout retry or late-result revival.

Matching `Stopped`/`Forced` also requires removal of the runtime reservation.
Child reaping alone can precede I/O drain. A positive outcome with a remaining
reservation is `UnknownOutcome`. `NotRunning` alone is a failure, never inferred
success. Exact routed natural exit after commitment can settle the captured
generation; exit before commitment invalidates preparation. A foreign or late
outcome cannot release a replacement or replace retained failure.

Preparation captures all retained sessions, including dormant sessions: opening
incarnation, full summary, transcript source revision, close phase, settings
context, runtime reservation/status, generation, pending start and retiring start
ownership. Approval, validation and commitment use the same complete membership
and capture predicate. Close/reopen, new membership, source/revision/context
change, start or natural exit invalidates obsolete preparation as appropriate.
Prepare never stops or removes resources. Cancel preserves retained authority
but does not revive invalidated opening/prompt tokens.

#### Authenticated connection custody for session close

A daemon connection owns its uncommitted session-close preparations through a
host-local `SessionCloseOwner`; the wire token is not sufficient authority for
another connection to finish them. All three prepare variants and both finish
commands use this custody. Foreign connections, including replacements after
reconnect, cannot commit or cancel a live preparation belonging to that owner.
Unscoped local Backend callers retain their previous close semantics but cannot
bypass a connection-owned token.

Connection EOF revokes custody. The service refuses queued/capture-waiting close
commands and removes that owner's uncommitted preparation fences independently
of command-queue space, UI retries or successful receipt delivery. Cancellation
preserves the retained session/runtime and other connections' preparations; it
does not revive already invalidated prompt/opening tokens. A fresh connection
must explicitly prepare again; old tokens do not affect the fresh preparation.

Revocation and close execution admission are serialized. If revocation wins,
the original close is refused before execution. If commit has entered execution,
its original completion and exact release continue across EOF without replay or
a renewed stop deadline. Disconnection is never user approval to close. Releasing
workspace observation (`workspace.release`) alone does not revoke connection
custody, and workspace-release preparation semantics are unchanged.

The bounded evidence for this addition is `service::tests::close_ownership` and
the daemon's `backend_events::close_ownership` production-socket fixture tests;
these are not NSH/native/provider acceptance.

Workspace commitment requires retained approval and complete capture/capacity
preflight before any stop/removal or loss of cancellability. Invalid preflight
keeps the preparation cancellable. Valid commitment is non-cancellable, closes
dormant captures, and retains progress under the original token while attached
leases wait for terminal outcomes. `ReleasePreparation.leases` stays the existing
attached `Vec<RuntimeLease>`; dormant captures remain private authority.

Repeated production progress queries retain pending/released/session-scoped
failures through terminal completion. Successful events agree with progress.
Partial teardown retains outgoing authority and reports `PartialTeardown`; it
cannot claim rollback. Preparation pressure evicts only successful terminal
workspace preparations. Failed/in-flight authority remains retained, and unsafe
admission returns `Busy`. Session completion records may evict terminal records;
pending ownership is protected. Runtime stop records are bounded at 1024 and
cannot evict a pending stop or a terminal record still owning its generation.
No new environment keys or persistence format are introduced.

### 4. Validation & Error Matrix

| Condition | Result |
| --- | --- |
| Workspace commitment without retained approval | `Rejected`, no effects; preparation remains cancellable |
| Changed incarnation, membership, summary/source revision or context | `StaleRevision` before consumption/effects |
| Changed runtime/start/reservation capture | `StaleGeneration` or the authority's typed failure |
| Preparation runtime lock contention / poison | `Busy` / `WorkerFailed` |
| Stop worker finds replacement generation | `StaleGeneration`; replacement untouched |
| Disappearance without exact terminal evidence | `NotRunning`; no release success |
| Foreign/absent/undrained positive outcome | `UnknownOutcome` |
| Silent worker, expiry, matching `TimedOut` or late acknowledgement | `DeadlineExceeded`; no renewed deadline |
| Failure after workspace effects begin | `PartialTeardown`, retained per-session failure/progress |
| No safely evictable capacity | `Busy`; retained ownership survives |

Committed workspace cancellation returns `Rejected` while pending and `NotFound`
once terminal. Those command errors differ from request-handle `TooLate`.

### 5. Good/Base/Bad Cases

Good: hold the matching stop worker; original admission and duplicate observers
remain pending. Run the real worker and pump; matching terminal drain settles
each original request and agrees with progress/events.

Base: approve a dormant-only workspace, revalidate its capture, then commit; the
same commitment actually closes dormant resources without fabricating leases.

Bad: treat equal public lease vectors as complete approval, infer release from
`NotRunning`, renew an expired deadline, or evict failed outgoing authority to
admit another preparation.

### 6. Tests Required

Use actual Backend commands/queries and deterministic queued workers. Assert
held completion/duplicate RequestIds, observer drop and lookup, exact drain and
replacement protection, silence/deadline/poison/foreign results, natural exit
before/after commitment, dormant reopen/revision/start invalidation, mixed
workspace all-before-effects preflight, approval and cancellation, repeated
progress/event agreement, partial teardown and failed-authority capacity.

The independent receipts cover backend80, sessions69, API14, Pi-history10 and
two isolated Pi controls, with zero failed/ignored tests. Original backend68
identities/569 assertions survive, with 65 unchanged bodies and exactly three
approved chronology migrations. All sessions67 bodies/519 assertions remain
unchanged. No UI/native or full-task acceptance follows from these checks.

### 7. Wrong vs Correct

Wrong: complete `Released` after scheduling stop, consume approval before full
preflight, or synthesize `Stopped` when status becomes `NotRunning`.

Correct: retain the admitted completion, validate every attached/dormant capture
and capacity before commitment, and settle from RuntimeService's exact terminal
evidence or retained typed failure under the original deadline.

## Headless workspace host binding after independent repair PASS

The subsequent bounded observer/discovery PASS also accepts raw session-root
configuration continuity and unsubmitted exact-stop scheduling. Public configured
openers preserve Some(path) as the exact directory and None as a per-target default
through no-workspace hosts, preparation, cancellation, publication and recovery.
AppServices/startup forward the raw captured policy without environment rereads.
Only producer-allocation WouldBlock before dispatch leaves an exact stop pending
for bounded registration under its original owner/deadline. Submitted work never
replays; expiry before registration and after status prevents late effects.
Pending semantic obligations continue to block retirement readiness. Follow
[the callable contract and evidence](../../../.archive/10-04-extract-backend-capabilities/research/typed-observer-discovery-contract.md).
Existing release authority remains retained; production close/switch and broader
task/native acceptance remain open.

### 1. Scope and trigger

Use this section for the desktop-owned `LocalBackendHost` slot and its private
`app/backend_host/binding.rs` coordinator. The fresh read-only checker records
PASS with no findings after all three predecessor host REWORK repairs. Its
Backend401/API18/Pi1 gates cover 420 distinct tests. This accepts the bounded
headless host lifecycle; production controller, composer, close/switch routing
and full B2-L3/B3/B4/B5 remain open. Complete receipts, hashes and separate failed
runs are in [the host record](../../../.archive/10-04-extract-backend-capabilities/research/workspace-host-binding-contract.md#independent-http2-recovery-acceptance).

### 2. Callable signatures

The `octarium-host` crate exports `LocalBackendHost`, `HostError`,
`HostBinding`, `HostTransition`, `HostRebindPhase` and `HostRebindPoll`.

```rust
LocalBackendHost::binding(&self) -> HostBinding
LocalBackendHost::prepare_rebind(&mut self, expected: &HostBinding,
    target: Option<WorkspaceKey>) -> Result<HostTransition, HostError>
LocalBackendHost::poll_rebind(&mut self, token: &HostTransition)
    -> Result<HostRebindPoll, HostError>
LocalBackendHost::approve_rebind(&mut self, token: &HostTransition)
    -> Result<(), HostError>
LocalBackendHost::cancel_rebind(&mut self, token: &HostTransition)
    -> Result<(), HostError>
LocalBackendHost::commit_rebind(&mut self, token: &HostTransition,
    retirement_timeout: Duration) -> Result<(), HostError>
LocalBackendHost::recover_rebind(&mut self, failed: &HostTransition,
    target: Option<WorkspaceKey>, retirement_timeout: Duration)
    -> Result<HostTransition, HostError>
LocalBackendHost::shutdown(&mut self, timeout: Duration) -> Result<(), HostError>
```

Binding and transition identities have private fields and no caller constructor.
`HostBinding::{backend, workspace, service, revision}` and
`HostTransition::{source, sequence}` expose read-only identity. Owner, revision
and transition sequence use checked nonzero issuance without reuse. Service IDs
come from the same checked allocator as the legacy public allocator. Its cached
fallible clock/process prefix rejects pre-epoch time, width overflow and zero
composition before spending a sequence; cross-process separation is probabilistic.

### 3. Ownership, phases and publication

Call prepare and recovery from a background/headless caller: they reread the
adopted activation/pair, registry and contained target root before composition.
Poll performs nonblocking observations, with no filesystem work or blocking join.
Prepared/Approved carry `Option<ReleasePreparation>` for explicit approval of
the actual captured set. Poll variants are Preparing, Prepared, Approving,
Approved, Validating, Releasing with optional actual progress, Retiring, Rebound,
Cancelled and Failed with original phase/detail/optional progress. Internal
Publishing and Cancelling both appear as Retiring; Failed preserves their phase.

Retain original Prepare, Approve, Validate, Commit and Cancel request handles.
After original Validate succeeds, owned background validation rechecks source
and target facts immediately before actual Commit admission. Only original
Commit terminal Applied plus final progress with the exact released lease vector,
no pending leases and no failures authorizes outgoing retirement. Full Backend
capture/preflight and RuntimeService exact stop/drain remain the release authority.
Stopping scheduling, an empty projection or a worker exit proves no release.

Commit error codes, including Busy, cannot prove zero effects. An admitted failed
Commit may own at most one separate same-source ValidateWorkspaceRelease proof
query, with exact service, token and lease-vector matching. Pending retains that
handle; admission/result failure is cached. Applied, PartialTeardown and
post-release failures cannot enter that proof branch. Only a positive owner result
can restore cancellability, and the real Cancel still rejects a later competing
commitment. Original failure/progress/results stay retained. The test fixture's
three-transaction Busy policy grants no production retry or generic recovery loop.

Every composed candidate enters the single private `candidate_cleanup` slot
before fallible outgoing Prepare admission. Refusal returns the actual error,
admits no outgoing release request and returns no successful transition. Issued
transition sequences may remain consumed. Cleanup starts actual retirement under
one two-second absolute deadline and retains its worker until genuine join.
Pending or sticky failed cleanup prevents another composition. Healthy join
permits a later explicit Prepare; late join cannot erase failure. Shutdown owns
this cleanup under its existing deadline, including a shorter shutdown deadline.

Retirement atomically fences admission and completion registration. Commands and
new subscriptions refuse Closed; retained RequestOutcome uses the original
service-bound sequence and bounded outcome policy. Existing subscriptions drain
their final events and observe the actual EventHub closure. Runtime and opening
owners separately track physical execution, successful submission and unclaimed
results. Only the actual receiver claims a producer result; invalidation or an
unowned message cannot discharge it. Both physical owners must drain before
either sticky producer failure propagates. Retirement fences new periodic/idle
work while preserving required accepted cleanup and original semantic outcomes.

Outgoing retirement starts the original absolute deadline. Initial publication
validation reuses it; recovery establishes a deadline only for newly owned work.
`poll_validation` checks expiry while the worker is unfinished, recording the
first retirement failure without dropping Validation/JoinHandle. A sent result
does not prove thread completion. Repeated expired polls, cancellation and late
join preserve failure and cannot publish or authorize recovery. Completion clock,
panic and missing-result errors also remain sticky. Failed cancellation cannot
re-admit Cancel after its original Applied result and validation timeout.

Publication requires final owned background validation of the adopted pair,
complete backend registry/revision and target root identity after successful
outgoing join. Session drafts belong to the client shell through
`octarium_api::SessionDraftPersistence`, not to a workspace host or its rebind
candidates; `LocalBackendConfig` has no client draft field. Scoped file draft
references change only when publication succeeds. Preference paths/generation
and rollback input bytes remain preserved.

Recovery requires the exact current retained Failed token, unchanged retired
source/provenance, actual original Applied/exact progress, successful outgoing
join and healthy completed candidate/validation cleanup. None-source requires
the genuine no-service/no-worker case. Recovery refuses sticky failure even
after late cleanup. It sends no release replay, composes a fresh service and
transition, then performs final validation before a checked publication revision.
Former-source and None targets are allowed when currently valid; neither revives
a retired lease or uses cwd. Retention is the current transition plus one flat
predecessor failure, readable without advancing the successor. Predecessor
mutation refuses; another recovery evicts the oldest predecessor.

### 4. Validation and error matrix

| Condition | Observable behavior |
| --- | --- |
| Stale/foreign/closed source or transition | HostError before further admission |
| Ordinary Prepare has the currently bound target | Refuse `target is already bound` |
| Full/contended outgoing Prepare queue | Actual QueueFull/Busy mapped through HostError; candidate remains owned, no release request |
| Candidate cleanup pending | Refuse replacement; continue genuine nonblocking cleanup |
| Candidate timeout/panic, including after late join | Sticky refusal; no replacement or recovery success |
| Approve outside Prepared / Commit outside Approved | Phase refusal; no duplicate request |
| Changed original capture or source/target facts | Retained Failed; no stale target publication |
| Original release partial/error/pending | Retain outgoing authority/progress; no recovery eligibility |
| Unfinished publication/recovery validation reaches original deadline | Immediate immutable Failed, retained worker/proof/binding |
| Validation result arrives before thread completion | Remain pending until physical completion/join or record original timeout |
| Late completion after recorded validation timeout | Join cleanup; preserve failure and recovery refusal |
| Exact healthy teardown/cleanup then explicit recovery | Fresh token/service/revision, no release replay |
| None to None recovery | Fresh token/revision and real validation; no scoped service/runtime or cwd |

`HostError::Backend(String)` preserves mapped admission or host detail;
`HostError::Migration(MigrationError)` and `Workspace(String)` preserve their
actual failures. No new environment keys, persistence schema or API DTO is added.

### 5. Good, base and bad cases

Good: genuine outgoing QueueFull retains a held private candidate. Repeated
Prepare cannot create another. After actual healthy join, an explicit fresh
Prepare composes a new service.

Base: an unselected source approves without a release preparation, validates
the pair and target, and publishes only after actual validation join.

Bad: infer cleanup from retirement scheduling, publication from result send,
zero effects from Busy, or recover by repeatedly retrying an arbitrary error.

### 6. Required controls and checked evidence

The later composed context-capacity and host-fixture check is PASS/findings[] with
acceptance:none after independent Backend417/API19 and strict/five-path checks.
It migrates only the initial/recovery timeout, result-before-completion and partial
release original bodies to appended controlled helpers.69 of72 original bodies
stay byte-identical and all441 assertion expressions remain in order. Queued
poll/start jobs return before capture; original release requests, exact stop,
receiver claims and physical retirement authorize publication validation. Each
candidate uses an isolated fake offline/runtime factory. Actual filesystem
invalidation, session names, both recovery branches,750ms stop/300ms validation,
late join and immutable failure/recovery refusal assertions remain intact.

Entered actual held polls assert Validate/Commit Busy with zero effects, retained
failure/proof after real join and no retry. Actual TimedOut enters stop once;
queued exact-stop expiry enters zero times and late execution cannot revive it.
Shared ControlledRuntime/Stepper/inject/observe/prepare/cancel helpers remain
unchanged. These are test sequencing controls, with no production host repair.
Historical lock holder and zero-stop nested reason remain unknown. Original
Backend413/1 and412/2 and earlier HTTP2/rejected/missing report stay failed;
initial414/0 predates the final context assertion. See
[the composed contract and chronology](../../../.archive/10-04-extract-backend-capabilities/research/context-window-projection-contract.md#independent-composed-capacity-and-fixture-acceptance)
for exact hashes/receipts. Production close/switch/UI/native and task stay open.

Preserve actual full/Busy admission controls, healthy and sticky candidate cleanup,
shutdown ownership, held initial and recovery publication validation after genuine
release/join, repeated expiry, late cleanup, result-before-completion, validation
panic and cancellation failure retention. The same recovery helper/guard must
reject an ineligible target without extra candidates, queries, release or successor
mutation. Every wait surfaces unexpected terminal/error results immediately;
cleanup waiting requires exact eligible failure/provenance and actual pending
owned work without sticky error under one unchanged fixture deadline.

The only added cfg(test) owner seams are the private validation hook before real
pair/root reads and `LocalBackend::test_with_admission_held(&self,
held: impl FnOnce(Self)) -> Result<(), BackendError>`. The latter try-locks the
real mutex and supplies the same Arc<Inner> owner once under the real guard.
Fixtures install that owner before host observation and restore the original on
acquisition refusal. Neither seam fabricates results or alters production builds.

Fresh independent gates passed Backend401/API18/Pi1, strict API/Pi/Backend
lib+tests Clippy, ten-path read-only rustfmt and whitespace diagnostics. Original
379 bodies/2,408 assertions, 35 predecessor additions and four interrupted
controls remain protected; nine further tests are additive. Full Backend counts
these controls once. The 503-path inventories establish stable recorded inputs
and modes, with nine unchanged dependency inputs; they are not exact compile graphs.

### 7. Wrong versus correct

```text
wrong: compose -> fallible Prepare? -> Drop unfinished candidate -> another compose
correct: compose -> host-owned cleanup slot -> fallible Prepare -> actual retirement/join
wrong: validation result sent -> publish, or unfinished -> ignore expired deadline
correct: observe original deadline -> retain first failure and worker -> genuine late join
wrong: recovery error -> retry until success
correct: prove eligible original failure and healthy pending cleanup -> join -> recover once
```

## Accepted captured runtime composition policy

The [composition contract](../architecture/runtime-dependency-composition-contract.md#3-contracts)
requires genuine initial/candidate/recovery `factory: None` paths to clone
captured dependencies and raw session-root policy. Host allocates fresh service
identities, resolves each target root, and uses its existing threaded spawner.
None invokes neither boundary and substitutes no cwd. Exact release, fences,
draining, physical outgoing/candidate join proofs, retained cleanup failures,
validation and immutable deadlines remain host responsibilities. Client session
draft Arc and stores remain intact. This bounded PASS does not close detached
physical-worker joining, typed owning switch integration or whole-task gates.
