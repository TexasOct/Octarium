# Backend services and UI capabilities

## Current B5 continuation

The [complete crate decomposition plan](./research/b5-complete-crate-decomposition-plan.md) records the current nine-package implementation and refined seventeen-package UI target. The [fine-grained UI plan](./research/b5-fine-grained-ui-plan.md) defines sole AppView ownership in Application UI, independent Shell/Settings/Workspace/Terminal/Subagents/Text responsibilities, private Sessions/Files module decomposition and a concrete editing map. Files version/encoding parity, syntax scheduling/test ownership and actual desktop adapters remain prerequisites. This refines the unimplemented eleven-package proposal while preserving accepted B1–B4 behavior; stages describe remaining work, not acceptance.

The user accepts B1–B4 after long-term product use and directs implementation of B5. Preserve that accepted behavior while applying the existing [feature handles and dependency direction](#feature-handles-and-dependency-direction). Current production startup calls `SessionController::from_backend`; older descriptions of a missing production bind are historical. This continuation changes capability ownership and interfaces, not agent execution policy or persisted formats. It does not activate the parent's broader logic/multi-Agent proposal.

## Workspace selection retains backend agents

The user requires running agents to survive ordinary workspace selection.
The new [retention design](./research/workspace-agent-retention-design.md) is the
approved B2/B3 target for implementation. It replaces the
older plan to release sessions or replace the single host on every selection.
Existing exact-release and host-binding receipts remain bounded evidence for
explicit teardown/replacement; they are not cross-workspace retention evidence.

An application-lifetime backend owner retains scoped workspace hosts/workers
and one shared registry authority. UI selection changes only the foreground
projection, with client-owned view state retained per workspace. Production
panels must consume typed Backend state and commands before that selection route
is activated. UI subscriptions may disappear without stopping backend work.
Explicit close/removal and application shutdown retain exact teardown; shutdown
must enumerate hidden workspaces as well as the selected one.

Ordinary selection directly keeps tasks alive, without a confirmation or a
keepalive toggle. Explicit teardown decisions use the existing dialog component,
replacing the session confirmation strip between workspace header and dock.
Section 3 of the retention design defines scoped callback identity, cancellation,
admission and programmatic dismissal; AC-B3-K6/K7 cover the dialog interactions.

The seven-section design covers proposed interfaces, a single registry/client
writer, hidden extension/editor/queue results, rapid selection and failure rules,
bounded acquisition, dialogs, no-frame acceptance and the serial migration. Its
product scope is application-lifetime local retention. Daemon/remote survival
and a new background dashboard remain outside scope. The user approved
implementation and added workspace loading on 2026-10-12. Section 3 defines the
readiness boundary; AC-B3-K8 covers all-session initial loading. Component scope
and source ownership are recorded in
[the implementation scope](./research/workspace-retention-implementation.md).
No PASS or checkbox advance follows from implementation approval.

## Independently checked composed editor observation and retirement

Fresh mapped check-recovered-editor-text-retirement.json parses with exactly
verdict/summary/findings/evidence, PASS/findings[] and acceptance:none. Independent
Backend431/API20/Pi protocol37/domain_projection23 establish511 distinct passes;
strict Clippy, nine-path read-only formatting and preservation pass. Follow
[the composed executable record](./research/editor-text-observation-contract.md#independent-composed-editor-observation-and-retirement-acceptance)
for signatures, exact text/codec, identities, global counter/exhaustion, lifecycle,
preparation, projection, current hashes and original assertion/index evidence.

Actual admission is held through version/latest mutation and checks both retiring
and retired. The sole RuntimeService retirement_started accessor reads its existing
retiring owner. Active contention/poison preserves exact old text and spends no
sequence; real retirement invalidates once even with unavailable admission. Actual
runtime intake and original completions/cleanup continue without replay. No draft
owner or client-consumption acknowledgement enters the API observation.

Older pending statements below are superseded only within this composition.
Predecessor507/REWORK, genuine frozen-production0/4 exit101, writer4/0 and final511,
temporary format-diagnosis1, original HTTP2/exit1/rejected/missing LAST, successful
disk validation, recovered runtime delivery and fresh independent PASS remain
separate stages. Future considered identity/dirty Prompt/edit stamps stay plans.
Task checkboxes, full typed UI/editor/composer/close/switch, B2-L3/B3/B4/B5,
native/SDK/provider/remote and whole task stay open, including UI521/18 and fmt1.

## Independently checked composed context capacity and host fixtures

Stored check-composed-context-window-fixtures.json has PASS/findings[] and explicit
acceptance:none for the four delivered capacity paths and single host test path.
Fresh independent Backend417/API19 yields436 distinct tests once; strict scoped
Clippy, five-path read-only formatting and tracked/cached whitespace pass. Follow
[the composed executable record](./research/context-window-projection-contract.md#independent-composed-capacity-and-fixture-acceptance)
for exact source/log hashes, origin-only Option<u64>/as_u64 unknown-zero policy,
shared Session/Settings/event/bootstrap constructors and controlled workers.
Exactly three original test bodies migrate;69 of72 bodies and all441 assertions
remain protected. Genuine release/producer claims/physical join,750ms stop and
300ms validation deadlines retain authority. This is a test sequencing repair.
It establishes neither a production host defect nor a production repair.

Earlier frozen/pending statements below are superseded only for this composition.
Original final Backend413/1 and412/2 remain failed; initial414/0 predates the final
assertion. Successful checked delivery05ec5b18 remains distinct from original
HTTP2/exit1/rejected/missing report. Research establishes reachability with unknown
historical lock holder. No task checkbox closes; typed UI/editor/composer/close,
B2-L3/B3/B4/B5/native/SDK/provider/remote remain open, with UI521/18 and fmt1 failed.

## Frozen context-window projection increment

The approved four-path lease adds `context_window: Option<u64>` to ModelOption
and SelectedModel. A private `model_context_window` reads only the originating
AvailableModel metadata through `Value::as_u64`. Both existing model constructors
copy this value; shared Session/Settings query, publication and atomic bootstrap
constructors carry it without another owner. ConversationSnapshot.context_tokens
remains the retained usage value. Selected capacity is independent of catalog
membership or capacity. Some(0) and u64::MAX remain known values; other JSON types
and out-of-range numbers remain unknown. Recorded selection has no SelectedModel.

The detailed planning contract is
[context-window projection](./research/context-window-projection-contract.md).
This records authorized implementation scope, with no acceptance claim. Typed UI,
editor text, composer, close/switch, B3/B4/B5 and native/SDK/provider/remote gates
remain open. Existing settings, opening, prompt, extension, queue and release
authority, original tests and historical failures remain protected.

## Independently checked typed observer and discovery

Fresh stored check-current-typed-observer-discovery.json is PASS with findings[].
The bounded sixteen-path seam now binds observation to the actual host, routes
discovery into the existing catalog consumer, preserves raw session-root policy
and retains only unsubmitted exact-stop registration under its original deadline.
Follow [the executable record](./research/typed-observer-discovery-contract.md)
for signatures, errors, owners, frame rules, current hashes and separate failures.
Fresh frozen-source gates establish559 distinct passes and twelve exit0 receipts.
Later live presentation deltas remain outside that acceptance. The plans below
are superseded only within this seam; full typed UI, composer, close/switch,
B3/B4/B5/native/SDK/provider/remote and whole-task gates remain open.

## Frozen headless desktop host binding

The supervisor approved the callable single-slot host lifecycle and its eight
enumerated Rust paths before implementation. Follow
[the host binding contract](./research/workspace-host-binding-contract.md) for
opaque identities, original release completions, atomic retirement admission,
checked shared epochs, background target revalidation and retained failures.
This is a headless prerequisite. Production legacy/UI sessions, native close,
typed controller integration and full B2-L3/B3/B4/B5 remain open.

## Accepted extension seam after expiry repair

Fresh parsed `check-extension-expiry-order.json` records PASS with no findings
for the composed nonzero version, dedicated typed reply and expiry ordering seam.
The authoritative eleven-path expansion and sole current-lease fixture migration
remain accepted within this bounded scope. Already-expired replies now undergo
actual service admission before domain expiry or publication; all earlier guard
refusals preserve the exact pending projection and send nothing. The executable
[extension contract](../../docs/spec/sessions/extension-reply-contract.md) and
[evidence record](./research/extension-reply-contract.md#independent-acceptance-after-expiry-order-repair)
record signatures, precedence, original assertions and fresh independent 372
distinct passes. The earlier proposal and repair plan below retain their historical
scope; their pending acceptance statements are superseded only for this seam.
Predecessor REWORK with367 green tests and the new pre-fix red remain separate.
Host rebinding, typed UI/editor drafts, B2-L3/B3/B4/B5 and full task remain open.

## Extension expiry admission repair after independent REWORK

The predecessor extension checker returned genuine REWORK despite green367
writer tests. answer_extension expires an already-expired matching dialog before
RuntimeService admission, bypassing lifecycle, service queue/prompt ownership,
try_lock, poison and actual status/generation. Remove only that shortcut. The
existing service DeadlineExceeded branch follows all authoritative checks and
is the sole expiry authorization; adapter error mapping cannot produce it.
Valid matched expiry keeps the existing diagnostic, version invalidation and
Running publication. Every authority refusal preserves the exact pending dialog,
deadline, version, source revision and projection, with zero sends/publication.

The repair source lease is extension.rs and additive backend/tests.rs controls,
with service/tests.rs available only for additive controls. Approved version/API
signatures remain unchanged; production service.rs needs no edit. Tests first
exercise real held service-issued queue ownership through the public reply/query/
subscription path, then actual ClearQueue/StopWork, stop/idle/close/release intent,
preparation, runtime loss/replacement and mutex contention/poison. A combined
queue/expired regression must run red before the production edit. Preserve every
current test body/assertion and all historical verdicts. Fresh independent PASS
is required before separate acceptance documentation; broader task gates remain.

## Extension reply identity proposal

The current API cannot distinguish an old queued answer from a same-ID/method
replacement in the same runtime generation. The supervisor requires an explicit
nonzero Backend-owned dialog version. The exact additive DTOs, authority,
observation/admission rules and proposed six-path Rust lease expansion are in
[the extension contract](./research/extension-reply-contract.md). Rust edits wait
for that exact expansion to be frozen. This records a proposal, with no delivered
extension behavior or broader task acceptance.

## Independently accepted ownership and snapshot prerequisite

Fresh parsed check-recovered-ownership.json records PASS for the bounded
structural assertion repair and retained snapshot projection: full Backend337/0
plus API17/0,354 distinct tests, strict Clippy and scoped formatting exit0.
The original snapshot REWORK/334/1, neutral335/0 and failed writer/workflow
remain separate historical results. See
[the verified record](./research/verified-ownership-and-snapshot-prerequisite.md)
for signatures, owners, exact assertion migration, hashes and current gate limits.
This supersedes pending-independent-review language below only for this seam.
B2-L3/B3/B4/B5, host rebinding, extension replies and typed UI remain open.

## Authorized test-only ownership assertion repair

Only persistence/tests/split.rs under octarium-backend/src is leased for this repair:
replace the leakage block in plan_generation_splits_appearance_layout_and_registry_by_owner,
add a test-private structural JSON validator and positive/negative controls. Keep
the original identity and exact owner/value/equality assertions, all other original
tests and every production byte. The validator inspects field keys recursively,
including registry records, while exempting only dynamic project/workspace identity
keys at their document-root maps. String values remain valid registry metadata.
Original appearance/themePreset/activeWorkspace/snapshot/navigator families remain
forbidden, alongside layout/dock/draft/order fields. Actual plan_generation output
must pass even when canonical identity/metadata contain all forbidden words.

The predecessor snapshot checker retains its actual REWORK and full334/1 exit101;
its separately authorized neutral-TMPDIR335/0 diagnostic remains separate. This
repair does not replay delivered snapshot implementation or rewrite that verdict.
Fresh independent machine-readable PASS is required before any acceptance docs
stage. See [the assertion contract](./research/ownership-assertion-contract.md).

## Authorized snapshot completeness prerequisite

The snapshot increment is authorized within this in_progress task before B2-L3.
Its exclusive source lease covers octarium-api/src/snapshots.rs, narrowly required
lib.rs exports and additive service_semantics tests; octarium-backend/src/backend.rs,
backend/session.rs and backend/opening.rs only for projection/query/publication,
and additive backend/tests.rs controls. Other owners and original test bodies
remain protected. No selection, receipt, timeout or extension authority moves.

SessionSnapshot gains the retained resource summary and optional OpeningSnapshot
with incarnation, history_loading, history_error and source_revision. SettingsSnapshot
gains API-owned operation progress, catalog_loading/catalog_loaded/catalog_error
and local_explicit. Selection keeps model identity and thinking compatibility and
gains optional SelectedModel metadata (identity, name, reasoning) copied directly
from the selected AvailableModel. Recorded selection has no selected metadata.
The same constructors feed queries and hub publication. Catalog admission and
opening transition changes publish even when transcript revision stays unchanged.
See [the projection contract](./research/snapshot-projection-contract.md).

Existing accepted preferences/settings/opening/prompt/release/queue prerequisites
remain protected. Production typed UI, workspace rebinding, extension replies,
B3/B4/B5, historical UI521/18 and workspace fmt1 remain separate open gates.

## Authorized StopWork/ClearQueue increment

The assigned queue-control lease supersedes the deferred StopWork statements
below only for this increment. The public terminal result is
`QueueControlled(QueueControlReceipt)`. The receipt carries `kind`, the exact
`RuntimeLease`, each observer's original `request: RequestId`, the first admitted
original `operation: RequestId`, `clear: Result<QueuedText, BackendError>` and
`abort: Option<Result<(), BackendError>>`. `QueuedText` retains ordered
`steering: Vec<String>` and `follow_up: Vec<String>` without trimming. A compound
result does not imply phase success. No Pi ID, invented API ID or generation-zero
lease crosses the API boundary. None abort means abort was never issued or
intended; kind and clear failure explain that branch.

Backend retains original completions and semantic phases in private
`backend/queue_control.rs`. RuntimeService/host alone retains transport-issued
pending receipts. Initial clear admission sets one absolute 30-second deadline;
duplicates and the abort phase reuse it. ClearQueue completes only at matching
clear acknowledgement/error/deadline. StopWork sends one abort after a matching
clear success or explicit rejection, following lease/lifecycle revalidation.
Unknown, unmatched, foreign, stale or timed-out clear cannot authorize abort.
Abort admission alone leaves original observers pending. Clear text survives
abort delivery/acknowledgement/deadline failure and observer loss. Late/duplicate
responses cannot revive results or replay effects. Neither operation releases Pi.

Same-kind pending observers share operation identity, with distinct request IDs.
Mixed kinds return Busy. Pending observers are bounded by OUTCOME_CAPACITY;
terminal receipts use existing retained outcomes and nondestructive queries.
A queue-only bounded terminal original-ID order also removes expired queue
completions from the backend registry. Lookup remains Expired; surviving client
handles keep their result. Other completion registries keep their existing policy.
Cancellation after actual admission is TooLate. Queue ownership blocks competing
session mutations, preparation/release and startup, and protects idle release.
Admission rejects existing prompt/settings/close/workspace/start ownership.
Service sends recheck actual supervisor generation under its mutex. Lifecycle
loss ends the operation with a scoped phase error before an abort can touch a
replacement. Accepted release source and semantics remain protected.

Pi decodes tolerant returned lists with existing Serde codec helpers. Missing,
null, nonobject and wrong-type fields produce empty semantic lists; arrays retain
only string elements, including empty/whitespace/Unicode bytes. RpcResponse raw
and absent/present-null distinctions remain unchanged. The source-read UI joins
strings with two newlines and sends abort after matching failed clear; future UI
consumption restores lists once per operation/lease into client-owned drafts.
Repeated backend lookup makes no composer-consumed claim.

Pre-admission scope/lifecycle/capacity/send refusals return normal BackendError.
After accepted clear, all terminal paths preserve the compound phase result.
Explicit phase rejection maps to Rejected; silence/expiry to DeadlineExceeded;
replacement or actual disappearance before exit routing to StaleGeneration;
routed exit to NotRunning; poisoned supervisor to
WorkerFailed; contention to Busy; transport refusal retains its mapped error.

Source lease: API commands/lib/approved requests.rs and additive service_semantics tests; Pi response
decoder/protocol export; backend.rs, backend/session.rs, session_projection.rs,
queue_control.rs, tests.rs, sessions/service.rs, service/tests.rs and runtime/host.rs.
No release/prompt/opening/resource/settings/domain/UI/persistence/Cargo edits.
The sole authorized original-test migration is the clear/stop portion of
`clear_queue_stop_work_and_release_use_the_exact_lease`: replace immediate Applied
with Pending, real correlated replies and strong typed identity/phase/text
assertions. Its attached/stale-service/queued-release/exact-lease assertions stay.
All other original80 backend/69 sessions/14 API bodies remain unchanged.

Supervisor approval `7aed9784-b9bc-4d4c-9e90-53699dfb5d72` grants the narrow
additional `octarium-api/src/requests.rs` lease
after production repeated-outcome controls exposed command/query RequestId
collisions. Previously both queues started independent sequences under one ServiceId;
execute_query could overwrite the original command outcome. The delivered service-bound
shared sequence and additional bounded-queue constructor repair that collision. Existing
`RequestQueue::bounded` keeps its signature and isolated behavior. LocalBackend
uses one shared sequence for both queues. No offsets, global registry, invented
IDs or altered existing receipts. Add distinct interleaved actual admission and
repeated original queue-result controls; preserve every original test body.

Implementer evidence now passes235 scoped tests: backend99, sessions71, API16,
Pi protocol37, history10, argv1 and header1, with strict API/Pi/backend lib+tests
Clippy. Matching clear text is decoded before abort lifecycle preflight; a real
replacement between exact routing and preflight produces StaleGeneration abort
evidence without discarding clear text or sending to the replacement. Pending
observer and terminal queue completion ownership each cap1024. Signatures,
phase/errors, actual red/green controls and preservation records are detailed in
`research/stop-work-admission-contract.md` and `/tmp/mpi-check/stop-work-cd65`.
The approved original fixture keeps its4 assertion macros and adds15 phase/text/
identity assertions; all other original bodies stay byte-identical. Exact staged
entries and cached patch remain preserved; the existing index is nonempty.
This is implementer evidence. Independent review, typed production UI adoption,
B3/B4/B5 and full-task/native/installed-SDK/provider gates stay open.

## Current bounded release verification

Exact release now has a genuine independent read-only PASS: 175 fresh scoped
tests and strict checks, complete attached/dormant preflight, RuntimeService-only
generation/drain/deadline evidence, original completion ownership and retained
postcommit progress/failures/capacity. The executable signatures and error matrix
are in [workspace switching](../../docs/spec/workspace/workspace-switch-contract.md).
[The verified record](./research/verified-exact-release-and-next-stop.md) separates
fresh independent receipts from writer/recovery history and retains both report
rejections, whitelist diagnostics, red/intermediate/manifest limits and protected
UI drift. Older pending-release statements below describe prerequisite scopes;
this bounded PASS supersedes their release-review status only.

StopWork/ClearQueue acknowledgement/returned-text transfer and production typed
UI are proposed subsequent increments with separate source/API leases. Full
B2/L3/B3/B4/B5, UI521/18, workspace fmt exit1 and native/SDK/provider gates remain
open. This documentation update changes no source, tests, dependencies or index.

## Authorized exact-release ownership increment

The current release lease covers backend.rs, backend/session.rs,
backend/tests.rs, optional private backend/release.rs, sessions/service.rs,
sessions/service/tests.rs and sessions/runtime/host.rs under the backend src tree.
Backend retains original command completions and preparation/progress records.
RuntimeService retains generation-specific terminal evidence and owns one stop
operation with one absolute deadline. Scheduling, disappearance and NotRunning
cannot produce Released. Exact natural exit observed after committed effects may
satisfy the captured generation; an exit before commit invalidates preparation.
Late or foreign outcomes cannot release a replacement or overwrite a failure.

Preparation captures every retained session's incarnation, transcript source
revision, opening lifecycle and runtime/start ownership, including dormant tabs.
Approve, Validate and Commit share a complete predicate. Commit preflights the
whole captured membership before effects or consuming cancellability. Workspace
approval is retained separately from lease-vector equality. Valid committed work
survives observer cancellation and retains pending/released/failure progress under
the original token. Dormant captures close in the same commit. Failures after
effects retain outgoing authority and report PartialTeardown; no rollback is
claimed. Retention must remain bounded without evicting in-flight ownership or
failed outgoing authority. Only successful terminal workspace preparations may
be evicted for admission capacity; otherwise new preparations fail with Busy.

An exact positive Stopped/Forced outcome also requires removal of the runtime
reservation. Pi may report a reaped child while its I/O remains undrained; that
matching but incomplete outcome is UnknownOutcome, not Released. NotRunning
alone remains insufficient. A worker may finish its physical stop after the
absolute deadline; its late result cannot replace the retained timeout failure.

StopWork and ClearQueue acknowledgement/returned-text transfer are deferred.
Their behavior and existing API enums/DTOs remain outside this increment.
Opening, prompt, projection, resource/settings, UI, Pi, domain, persistence,
Cargo, lockfile, locales and vendor paths are protected.

The supervisor approved three fixture chronology migrations after source review:
clear_queue_stop_work_and_release_use_the_exact_lease,
session_close_prepare_cancel_and_commit_are_staged and
workspace_release_is_a_two_phase_capture. Each adds Pending after admission,
executes the actual queued stop worker and pumps before its original successful
Released/Applied assertions. All identities and substantive assertions, including
exact lease/generation, stale-service, preparation/cancellation, approval/progress,
reuse NotFound and terminal Cancel NotFound, are preserved. No other original
fixture change is authorized. Complete before/after body/assertion inventories
must record these exceptions explicitly.

## Baseline and change boundary

Current continuation is authorized on `refactor/backend-capabilities`, HEAD
`472d335`, with accepted preference changes and concurrent UI work preserved.
The task is already in progress. The baseline and rollout approval prose below
record the original plan; they do not require a new branch or task activation.
The current scoped contract is
[Activated client preferences](../../docs/spec/workspace/client-preference-persistence-contract.md).
L1 API surface and L2 host/bootstrap are delivered; semantic session work remains.
L3 production typed session client and full B2/B3/B4 acceptance remain open.
See the serial continuation in `implement.md` before assigning another writer.

The attached-settings backend increment now has independent acceptance: real
runtime draining/correlation, effective-selection confirmation, retained history
receipts, typed failures and final synchronized publication. The delivered helper
signatures, failure/lease matrix and evidence are in
[the session settings contract](../../docs/spec/sessions/session-settings-contract.md#verified-local-backend-attached-settings-projection)
and [the recovery record](./research/recovered-attached-settings-contract.md).
Dormant local selection/defaults and preserved uncertain-outcome refusal/recovery
are now independently accepted as a separate prerequisite. The exact source,
hashes, preserved REWORK and next saved-opening/history execution brief are in
[the dormant acceptance record](./research/verified-dormant-selection-and-next-opening.md).
Only dormant-local-selection is closed by that PASS; full B2-L/L3/B3/B4/B5
remain open. Saved opening/history now has independent PASS after repairing the
actual service workspace-preparation guard. Delivered signatures, independent
tokens/completion ownership, cursor/errors, preserved REWORK/failures and hashes
are in [the opening/history contract](../../docs/spec/sessions/saved-opening-history-contract.md)
and [the acceptance/next-prompt record](./research/verified-opening-history-and-next-prompt.md).
Only that bounded gate is closed. First-prompt argv/deferred admission/delivery
is the assigned next increment under the existing in_progress authority. The
integration owner chose to retain each original Command::Prompt RequestHandle
until actual downstream acceptance or typed terminal failure, using existing
Completion/RetainedOutcome/Query::RequestOutcome. No Deferred public result or
octarium-api source changes are assigned. DeliveryReceipt requires an actual
attached RuntimeLease and original API RequestId; never overwrite Completed.
The assigned contract and exclusive source lease are in
[first-prompt admission](./research/first-prompt-admission-contract.md).
The implementation uses a private prompt observer slot, guarded opening inputs,
service-retained startup selection and versioned internal delivery outcomes. Each
observer completes only after the service records actual transport acceptance.
Writer checks pass on frozen inputs (backend63/sessions66/Pi-history10/API14 and
strict scoped checks). The contract records exact inventories, preserved failures
and the pending independent review; these receipts accept no broader gate.
Independent first-prompt review returned REWORK: RenameSession can start and flush
an intent held behind opening reads, and the correlated-history control misses
unlocked projection ordering. The authorized repair uses service-owned versioned
eligibility before any start/attach/flush, plus a Backend projection barrier before
delivery retries. It preserves outside-state rename behavior and original receipts.
Actual-command red controls precede the production repair; fresh final-byte checks
and independent recheck follow. This remains in_progress work.
The repair now has executed pre-fix reds and successor writer checks after the
HTTP/2 interruption: backend68/sessions67/history10/API14, both Pi fake-process
controls and strict scoped checks pass on frozen source. Versioned authorization
blocks incidental startup/attachment delivery; projection precedes retries. Original
63/66 bodies remain unchanged. Independent recheck is still required.
Fresh independent `check-recovered-prompt-eligibility.json` now records PASS for
the bounded first-prompt seam and both eligibility/order REWORK findings.
The source-backed [delivery contract](../../docs/spec/sessions/first-prompt-delivery-contract.md)
and [acceptance/next-release brief](./research/verified-first-prompt-and-next-release.md)
record actual signatures, errors, 161 scoped passes, frozen inputs and retained
failures. This supersedes pending-recheck statements above only within that scope.
Exact release and production desktop/L3/B3/B4/B5/full task remain open.
The following recovery-stage description is historical:
One source owner implements the coupled Backend/RuntimeService seam, followed
by fresh independent read-only review. This recovery stage records that decision
without Rust/Cargo changes. Exact release follows separately; its current
scheduling and committed-progress behavior is unaccepted. The historical
saved-opening source brief remains in the dormant record for provenance.

The previous documentation run's final automatic acceptance was rejected with
`Staged index changed after launch.` Its original report and rejection remain
unchanged. Current staging has 89 modified paths among 473 total index entries,
tree `78baaab5cd580eafb6e87735ae9596d34a3042fd`, and text-entry SHA-256
`35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a`.
The earlier 56-path observations are historical. Preserve the actual current
blobs and the 482-file first-prompt-start-xfidz52m recovery snapshot; neither
historical PASS nor intermediate index comparisons accept the later composition.

The original plan used `main` at `8c659c5`, as described in
[the source review](./research/main-8c659c5-boundary-review.md).
`SessionRuntimeHost`, session state and `RuntimeSupervisor` are already headless;
GPUI still schedules their start/poll/stop work and close/switch acknowledgements.
Move that authority into one local service owner, then migrate UI consumers and
their crates. Preserve the already accepted Serde behavior and module layout.

`octarium-api` is delivered with domain/Serde and standard-library dependencies only.
It must not depend on backend, Pi, GPUI or a network adapter. `LocalBackend`
implements its contract; desktop owns the service lifetime. UI controllers own
retained view entities and client presentation, not process drivers or mutable
authoritative backend state.

```text
crates/
├── octarium-api/
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── backend.rs
│       ├── commands.rs
│       ├── queries.rs
│       ├── events.rs
│       ├── snapshots.rs
│       ├── capabilities.rs
│       └── error.rs
├── octarium-backend/
│   └── src/
│       ├── backend.rs
│       ├── sessions.rs
│       ├── sessions/
│       ├── files.rs
│       ├── files/
│       ├── workspaces.rs
│       ├── workspaces/
│       ├── persistence.rs
│       └── persistence/
├── octarium-sessions-ui/
├── octarium-files-ui/
├── octarium-workspace-ui/
└── octarium-ui/                      # only actual shared components/theme
```

The retired parent target tree was deleted with the old remote task. The current
remote architecture is in
[11-10 design](../../docs/plans/11-10-quic-direct-remote/design.md). It expands the
feature modules and desktop shell. All four added members own their
manifests and tests. Preserve `foo.rs` module entries and the root desktop target.

## Service requests, subscriptions and receipts

The service contract uses these responsibilities; B0 compiles and tests their
concrete payloads before any consumer migrates:

- `Backend` is a shared, transport-independent handle. It exposes identity,
  capabilities, typed command/query submission, snapshot-plus-subscription and
  cancellation. The caller never acquires the supervisor mutex.
- Submission is nonblocking and returns a `RequestHandle` only after admission
  to the bounded service queue. Full/closed queues return structured errors;
  they are not accepted operations. Handles support nonblocking result polling
  and bounded waiting off GPUI. No public Pi request envelope is exposed.
- Backend owns request correlation, runtime generations, start reservations,
  deadlines, accepted-command receipts, deferred prompts and terminal outcomes.
  Dropping a request handle does not replay or cancel an admitted mutation.
- Cancellation before execution reports cancellation without effects. Once an
  operation has been accepted downstream, cancellation reports too-late or
  uncertain outcome as appropriate. Stopping execution is a separate explicit
  operation; generic cancellation cannot claim to undo a prompt or disk write.
- Snapshot/subscription bootstrap occurs at one service revision so updates
  cannot disappear between the initial snapshot and listener registration.
  Subscription events carry stable resource identity and an ordered cursor.
- Subscription buffers are bounded. Overflow marks the subscriber as requiring
  a fresh snapshot rather than silently presenting stale state. Request outcomes
  remain separately correlated; stream overflow cannot erase stop acknowledgements.
- Subscription drop unregisters observation. It does not become a product tab
  close or stop the last process. Wake callbacks run outside service locks and
  only schedule the GPUI adapter; they cannot mutate entities from workers.

Use the current standard-library channels and worker seams. Do not introduce
Tokio or a wire protocol to solve this local ownership problem. Reuse domain
models and the accepted Pi decoding inside backend; relocate neutral public
payloads only where the API dependency direction requires it, with compatible
facade re-exports. UI consumes service/domain values, not `RpcResponse`,
`RuntimeSupervisor` or raw Pi discriminator tables.

## State and local lifetime

Backend owns authoritative conversations/settings, resource generations,
reservations, queues, draining and contained file/workspace operations. Extract
client presentation and unsubmitted drafts from the current combined retained
resource. UI maintains a retained projection, with selections, disclosure and
scroll anchors preserved; it is not a second authority for backend mutations.

Keep local behavior explicit:

- Opening saved history and changing dormant model/thinking selection do not
  start Pi. First prompt captures the selected argv and is sent once.
- Product close still asks Stop and Close or Cancel for active work. Idle
  release follows the existing grace predicate. View disappearance alone does
  not execute either decision.
- Ordinary workspace selection captures client state, acquires or reuses the
  target's retained backend scope and changes the foreground view. It does not
  prepare sessions, close dirty editors or replace the outgoing runtime owner.
- Explicit workspace/project removal and native close prepare affected owners,
  collect decisions, revalidate tokens/generations/revisions and capture client
  state before teardown. Native close includes every retained workspace. Stop
  failure after commit remains partial teardown; it is not rollback.
- Backend retains ownership until the exact generation stop/drain receipt is
  observed. Desktop shutdown uses the existing bounded finalization policy;
  missing workers, failed schedules and timeouts cannot become success.
- Persisted identity is independent of an endpoint or process address. Create
  the local `BackendId` once and retain it in backend state. Public resource
  references include `(BackendId, WorkspaceId, SessionId/FileId)`; each service
  lifetime also scopes request/subscription revisions so stale results fail.

## Client/backend metadata split

The old `UiStateV3` reader remains an explicit migration input reader. New
client/backend documents have separate schema versions and filenames; a v1
backend document does not re-enable retired v1 GUI metadata.

| Existing data | New owner |
| --- | --- |
| appearance, theme preset, locale | Client state v4 |
| active workspace selection | Client backend-scoped reference; valid None remains unselected |
| project/workspace ordering | Backend-scoped client navigation preferences |
| project/workspace definitions and contained roots | Backend state v1 |
| dock, navigator and expanded-directory snapshots | Backend-scoped client snapshots, preserving neutral dock payloads |
| unsubmitted file/composer drafts and presentation | Client feature state; existing draft input retained |
| Pi JSONL/history | Pi-owned input; backend reads it and never rewrites it |

Migration writes a new generation containing client and backend documents,
syncs both and their directory, then atomically publishes an activation manifest.
Before that publication the valid original v3 document remains the selected
input. Crash/failure before publication must not adopt a half-migrated state.
After publication validate the pair, schema versions and backend identity before
hydration. Preserve unavailable selected workspaces; do not fall back to cwd.

Keep the original v3 bytes and `drafts-v1` data readable for rollback. New writes
go to the new owners, not back to the old document. An older binary sees the
original snapshot; synchronizing later changes back to v3 is outside B4's
rollback-input requirement. Draft migration copies validated data into a
backend-scoped client namespace and retains the original; do not rename or
delete the rollback input during activation. Repeat startup is idempotent.

Preserve bounded reads, validation, quarantine, write-disable-on-quarantine-
failure and 300 ms coalescing. Backend registry mutations must durably complete
before client preferences rely on them. Flush both relevant owners during close
within one total deadline; partial persistence is reported, never hidden.

## Feature handles and dependency direction

Freeze narrow session/file handles before B3. Handles accept a backend service
handle, workspace identity and client persistence adapters, expose panel
open/focus and staged close coordination, and publish feature events. Keep their
entities, view models, dialogs and subscriptions inside their owning crate.
Client draft/presentation persistence adapters belong to the feature/client
boundary, not the server API. Desktop supplies their storage implementations.

Workspace UI composes these handles and owns dock/navigation/switch views.
Session/file features never import workspace or desktop. Shared `octarium-ui`
owns reused components and themes; it must not depend back on a feature. Desktop
composes all features and chooses `LocalBackend`.

```text
desktop -> workspace-ui, sessions-ui, files-ui, shared-ui, backend
workspace-ui -> sessions-ui, files-ui, shared-ui, api, domain, i18n
sessions-ui/files-ui -> shared-ui, api, domain, i18n
backend -> api, domain, pi
api -> domain, serde
shared-ui -> domain, i18n, GPUI
pi/i18n -> domain
```

Retain restricted visibility inside each moved tree. Add selected public
facades instead of exposing nested implementation modules. Move tests, catalogs
and fixture registrations with their owners; do not recover dependency
`cfg(test)` items using a hidden production feature.

## Rollout and rollback

The original approval/start gate is complete. API and host/bootstrap delivery
precede the remaining typed session lifetime and metadata handoff.
Move session/file UI only after the integrated adapter passes, and move
workspace/shell last. Keep one writer for shared registration and one Cargo
owner per target. Component parallelism is an execution option, not authority
to launch workers before activation.

Capture source, lock resolution and isolated data before implementation. Only
the integration owner updates local Cargo package records; external versions,
checksums and registry GPUI remain unchanged. Rollback restores task-owned
source and selects the preserved input; it does not revive processes already
stopped or undo an explicitly completed disk write.

Automated acceptance uses Rust/GPUI TestPlatform windows under the current
quality contract. Native launch/interactions remain separately unverified unless
explicitly exercised; the archived predecessor is not relabeled as fully accepted.
# Independent queue-control acceptance

Fresh independent PASS now accepts only bounded StopWork/ClearQueue and the
approved shared service-bound request sequence. Follow
[the executable contract](../../docs/spec/sessions/queue-control-contract.md) and
[the evidence/next UI lease](./research/verified-stop-work-and-next-ui.md).
235 independent scoped tests and strict checks pass with preserved bodies,
headless bytes/modes and exact staging. Historical pending-review statements
below are superseded only for this seam; their failures remain unchanged.
Production typed UI/composer, L3/B3/B4/B5 and full-task acceptance remain open.

## Workspace host binding owner proof refinements

The headless binding continuation follows
[the delivered contract](./research/workspace-host-binding-contract.md). Actual
composition checks the loaded registry records against adopted input; target
validation also pins the full backend document and revision. Durable registry
drift therefore refuses stale candidate publication, including unrelated records.

Retirement fences periodic work while admitting required wake/receipt cleanup.
Producer guards cover actual sending and wake callbacks, then relinquish their
runtime Arc before physical completion. Both owners are observed for running
jobs before a missing submission, unwinding or inconsistent accounting becomes
WorkerFailed. Successful submission remains pending until the real receiver
claims it. Original requests and semantic results retain their actual outcomes.

Validation workers retain completion clocks and sticky cleanup failures. Close
and cancellation join them under the original deadline. Eligible recovery may
target the former workspace or None through a fresh composition and checked
revision; ordinary preparation still refuses a same-target no-op. The actual
client SessionClientPersistence Arc and data stay in host ownership throughout.

The bounded fixture preflight helper explicitly cancels and creates a fresh
transition only after an original Preparing/Approving Err(Busy) with no release
effects. Production failure states remain immutable; commit and stop are never
retried by this helper. Native integration and full task acceptance remain open.

The subsequent supervisor correction in the binding contract supersedes that
fixture-only Preparing/Approving limit. Validate/Commit Busy may use the same
bounded cancellation path only with genuine zero-effect owner proof. Commit
error codes alone never establish that proof. The host retains one actual
validation attempt and its terminal admission/result; the fixture allows three
distinct transactions under one deadline after actual cancellation and cleanup.

## Bounded host REWORK repair

The independent host verdict remains REWORK despite 407 passing tests. The
approved repair retains each composed candidate in one private cleanup slot
before outgoing Prepare admission. A refusal preserves the original error and
source authority. Actual retirement and join use the original two-second cleanup
deadline; pending or sticky failure prevents another candidate. Shutdown observes
this owner under its existing deadline, including when outgoing retirement refuses.

Owned validation checks its original deadline while unfinished. The first
retirement failure survives repeated polls, cancellation, explicit joining and
late completion. Actual result submission cannot authorize publication before
physical thread completion and join. Recovery refuses retained validation failure.
Failed cancellation cannot re-enter admission on later Failed polls; the separate
positive failed-Commit proof still permits its original cancellation path.

The two approved recovery fixture helpers surface unexpected terminal states
immediately. They validate the exact failed token, original release/progress,
successful outgoing join, target and absence of sticky cleanup error before
waiting for genuinely owned cleanup. Recovery admission occurs once after join.
The bounded Commit-Busy fixture policy grants no generic recovery retry.

The only new test owner seams are the approved cfg(test) validation hook and
LocalBackend admission helper with FnOnce(Self), sharing the actual Arc<Inner>.
Neither exists in production builds or supplies fabricated outcomes. Independent
PASS and separate acceptance documentation remain required.

## Independently accepted headless host after HTTP/2 recovery

Fresh parsed `check-http2-recovered-host-lifecycle.json` records PASS with no
findings for the complete ten-path headless host seam and all three predecessor
REWORK repairs. Backend401/API18/Pi1 are 420 distinct independent passes; strict
checks and preservation passed. The callable contract is in
[workspace switching](../../docs/spec/workspace/workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass),
with [receipts and chronology](./research/workspace-host-binding-contract.md#independent-http2-recovery-acceptance).
Earlier pending-host-review prose is superseded only within this bounded seam.
Predecessor407/REWORK, interrupted HTTP/2/missing delivery and every raw failure
retain their separate verdicts and inputs. No task-wide checkbox closes.

Candidates remain owned before fallible Prepare admission; actual healthy join
gates replacement. Validation checks its original deadline while unfinished and
retains failure/JoinHandle through late cleanup. Explicit recovery requires
original exact teardown/outgoing join and healthy completed cleanup, keeps one
flat predecessor and never replays release or revives a retired lease. Session
draft Arc/data and persistence references remain host-owned through publication.

Next assign concrete typed controller/subscription, composer and shell/close/switch
leases in that order, preserving BackendHandle/WorkspaceKey/service epoch, atomic
bootstrap and overflow resync without replay, retained entities/drafts, versioned
extension replies and once-per-operation clear-text restoration. The existing
[UI proposal](./research/verified-stop-work-and-next-ui.md#proposed-next-serial-increments)
remains a plan. Legacy SessionController<RuntimeSupervisor>, UI521/18, workspace
fmt1, native/SDK/provider/remote and B2-L3/B3/B4/B5/full-task gates stay open.

## Frozen typed observer/discovery component

The approved observer/discovery authority freezes a private TypedSessionClient
and these controller adapters: bind_typed_client(BackendHandle, WorkspaceKey,
Option<Wake>) -> Result<(), BackendError>, typed_client_scope() ->
Option<(&WorkspaceKey, &ServiceId)>, detach_typed_client(),
discover_typed_catalog(generation: u64) -> Result<(), BackendError> and
poll_typed_catalog() -> Option<TypedCatalogOutcome>. The outcome carries the
captured workspace, service, generation, original RequestId and typed records
or original error. One discovery handle and one unconsumed outcome bound state.

Construction checks identity without I/O. Atomic snapshot_subscribe establishes
observation; Busy retains pending bootstrap/resync. Valid global cursors advance
before resource filtering. Overflow replaces snapshot/subscription together and
preserves the original discovery. Closed ends observation only. Intake shares
the existing event quota/budget and reserves one discovery completion poll.
No snapshot/event is reduced into legacy resources or drafts. Runtime, opening,
settings, composer, extension, close and switch ownership remain unchanged.

The component lease is controller.rs, controller/runtime.rs, private new
controller/typed_client.rs, append-only controller/tests.rs and private new
controller/tests/typed_client.rs. Shell/app registration and the existing real
catalog consumer belong to the subsequent integration owner. Component checks
alone establish no production adoption or whole-task acceptance.

## Frozen host root policy and catalog integration

The integration owner retains the captured raw session_root_override in the
startup result and passes it to additive configured host openers. Some(path)
means the exact legacy session directory; None derives a default independently
for each scoped target. The host keeps this private process policy through None,
candidate preparation, cancellation, recovery and publication. It is never
persisted or reconstructed from a resolved workspace default.

The five additional Backend paths are app/backend_host.rs, binding.rs, their
tests and app/services.rs. Existing tests remain append-only except the approved
single policy field in stepped_fixture's actual host literal. The four UI paths
are shell/persistence.rs, shell/background.rs and additive app startup/background
controls. Catalog intake and publication check the actual host binding, handle,
selected workset and generation. Component source stays read-only. Acceptance
requires fresh composed gates and independent review; full typed UI stays open.

## Exact stop registration while producer accounting is contended

A fresh composed Backend run exposed an original host validation test failing
before validation: an exact stop's producer registration WouldBlock became a
sticky release failure although no stop worker had been submitted. The original
403/1 failure and the separate 1/0 diagnostic remain external evidence.

The additional two-path lease is sessions/service.rs and append-only
sessions/service/tests.rs. An exact stop retains an explicit unsubmitted state
under its original operation and deadline. Bounded lifecycle intake registers it
once when accounting permits. Submitted effects are never rescheduled; poison,
exhaustion, actual runtime failures and expiry stay terminal. Pending semantic
ownership remains distinct from physical producer accounting and prevents
retirement readiness. Existing release machinery and all original tests remain
protected. The composed Rust lease now contains sixteen paths.

## Frozen test-only host fixture sequencing repair

The approved host-fixture scope leases only binding/tests.rs, with three original
body migrations: rework_initial_and_recovery_validation_keep_timeout_proof_after_late_join,
rework_validation_result_sent_before_thread_completion_cannot_publish_or_erase_timeout,
and actual_host_partial_release_failure_keeps_outgoing_owner_and_original_progress.
Append controlled helpers using the existing queued workers and acknowledged
Stepper; complete actual poll/start jobs before release capture and drain exact
stop results and physical producer obligations before retirement. Candidates use
isolated fake runtime/offline factories. Shared helpers and the four capacity
projection paths remain unchanged. Real validation threads, filesystem failure,
750ms stop and300ms validation deadlines retain their existing behavior.

Retain Backend413/1 and412/2 as failed gates. The initial414/0 precedes the final
context assertion; API19/0 and strict/format exit0 are separate. Recovered checked
delivery05ec5b18 differs from failed HTTP/2 writer/workflow delivery. Source research
establishes reachable poll/capture contention, without identifying the historical
lock holder or proving a production defect. Held-real-poll refusal and real stop
TimedOut versus queued expiry controls precede fresh final checks. This plan makes
no acceptance claim; independent review and all broader product gates remain open.

## Frozen editor-text observation increment

The parent assigns seven Rust paths: API identity.rs, snapshots.rs and additive
service_semantics.rs; Backend backend.rs, backend/session.rs, additive
backend/tests.rs and a new private backend/editor_text.rs. The only original
test migration adds editor_text: None to the existing API SessionSnapshot literal.
All other original bodies/assertions and unrelated source remain protected.

Backend retains one checked service-lifetime sequence and one latest observation
per retained session. EditorTextVersion wraps NonZeroU64 with transparent Serde;
EditorTextObservation carries the genuine RuntimeLease, version and exact text.
SessionSnapshot.editor_text is optional and is not a persistence or wire message.
None means absent/invalidated; Some(empty) records an accepted clear. Opening
incarnation, dialog versions, transcript revision and EventCursor remain separate.

Capture occurs only after actual RuntimeService routing and resource Applied,
with current scope/generation, lifecycle and actual preparation guards. The
existing extension_lifecycle_open predicate remains the service authority.
Successful preparation clears observations synchronously; failed capture keeps
them despite temporary preparation records and opening publications. Cancellation
never resurrects text. Lifecycle reconciliation retires exits, detachments,
replacement generations, close/removal and retirement before publication.
Unrelated events, queries and subscriptions retain the latest observation.

Identical accepted text receives a fresh version. u64::MAX is valid; exhaustion
never wraps and clears only an eligible arrival's affected old observation once.
Foreign/stale/refused events allocate nothing. Shared query/event/bootstrap
projection clones retained observations without work, completion or deadline
effects; normal RequestId admission remains intact. The first attachment-pump
event survives the later opening-token transition. Legacy reducer/composer stay
unchanged. Future client considered identities, dirty Prompt protection and checked
edit stamps are documentation only. See the additive research contract.

This plan claims no acceptance. Independent review, typed UI/editor/composer,
close/switch, B2-L3/B3/B4/B5, native/SDK/provider/remote and whole task remain open.

## Exact-stop fixture expansion for editor observation validation

The approved scope adds binding/tests.rs as an eighth Rust path, only for
actual_host_commit_waits_for_original_exact_stop_and_retains_lease_progress_without_replay.
The latest full Backend gate remains failed426/1 with an original Releasing Busy
refusal. The earlier426/1 new-settings fixture failure and its focused ordering
repair remain separate. Neither failure identifies a historical mutex holder.

Reuse unchanged controlled helpers and physically return actual queued start/poll
work before capture. Run registered exact-stop jobs in an owned thread, prove
ControlledRuntime::stop entry and original Pending completion while its channel
is held, then drop the actual sender, join and claim the service result. Inline
unwind coordination disposes the sender and joins before propagating assertion
panic. Original assertions, loops, source/target, lease/progress, requests and
two-second deadlines remain protected. Existing held-poll and stop-expiry
controls and all production/shared helper bodies remain byte-identical.

Fresh focused controls, one final full Backend gate, strict lib+tests Clippy,
eight-path read-only formatting and preservation checks must use composed final
inputs. Earlier successful gates retain their earlier input mapping. Independent
review still precedes acceptance documentation; this expansion grants no PASS.

## Frozen editor retirement repair

The retained independent checker returned REWORK with acceptance:none despite
507 passing predecessor tests. Admission WouldBlock or poison currently permits
editor allocation. Require known active admission, checking retiring and retired,
and hold its actual guard through sequence/latest mutation. Read the existing
RuntimeService retiring fact through the sole retirement_started accessor.
Reconciliation preserves valid active observations under unavailable admission;
actual runtime/admission retirement and existing lifecycle invalidation clear once.
Only editor_text.rs, append-only backend/tests.rs and that service accessor may
change. Protected host bodies, original assertions and shared helpers stay intact.
Execute genuine queued-event retirement/contention/poison controls against frozen
predecessor production before correction, then fresh full gates and preservation.
This repair has no independent acceptance yet; broader task gates remain open.

## Borrowed production transcript read prerequisite

Presentation will consume a private immutable TranscriptRead borrowing domain
timeline, streaming, phase and provenance fields. Both the UI resource facade
and genuine API SessionSnapshot supply this input without reducer reconstruction
or conversation cloning. The two production projector callers use update_read;
a test-only legacy entry preserves every original presentation test body.
The seven-path Rust lease and external approved scope govern this increment.
Renderer keys, completion correspondence, pairing, counters and caches retain
their existing algorithms. Controller, opening, draft, settings and runtime
authority remain with their current owners.

Public Backend controls use isolated fake adapters and the existing threaded
WorkerSpawner because queued construction is private to Backend tests. Channels
establish entry/release under finite deadlines; unwind cleanup releases gates.
Public request completion establishes semantic results only. Physical join and
retirement of internally detached producers remain UNVERIFIED.
The preserved panel baseline is exit101:252 passed,4 failed,330 filtered.
Only the four named settings failures in the external scope have a comparison
exception. Full panel, settings, UI and task acceptance remain open.

## Copy diagnostic and painted-tab continuation

The external approved Copy/tab scope governs this stage. Observe one exact
original Copy-target interaction through temporary test-only callback, selection
and pointer-stage logs in markdown.rs and its single html_literals test. Keep
the original point, down/draw/up/draw sequence and every assertion. Preserve
instrumented inputs and raw outcome externally, then remove only these hunks
and compare both paths with actual entry bytes/modes. No Copy repair is assigned.

Append one genuine two-panel painted-tab control to typed_read.rs using
WorkspaceDock::new/area and stock Root. The approved fourth path, app.rs, adds
only the individually cfg(test) test_with_services forwarding constructor.
Explicit isolated AppServices keep the retained AppView off default stores.
Real tab input and bounded active/mounted reconciliation establish switching;
wheel, disclosure and keyboard selection establish retained reader state.
Original reader helpers and four test bodies remain byte-identical.

Acceptance remains open. Prior full panel255/5 FAILED, four settings exceptions,
independent Copy outcome and historical protected-spec drift stay separate from
fresh entry stability. Current layout/table prose discrepancies are retained
without source repair. Detached internal fixture-worker join stays UNVERIFIED.

## Independently accepted borrowed transcript read compatibility

The actual four-key `check-committed-transcript-reader.json` records PASS with
findings[] at HEAD `9b1f70b88fdaddb653b6356a3318198740feecfc`. Independent panel309,
controller119 and architecture12 establish440 distinct passes; UI all-target check
and strict UI lib/tests Clippy exit0. The
[accepted reader record](./research/transcript-read-contract.md#independent-committed-reader-acceptance)
retains report/log hashes, frozen-input accounting, original-test preservation,
corrections and separate historical failures. The
[executable UI contract](../gpui-widget-kit/ui-module-guidelines-retired.md#accepted-borrowed-transcript-reader)
defines the borrowed fields, signatures, validation limits and five controls.

This acceptance supersedes pending/REWORK language above only for current read
compatibility. Both production callers still use retained legacy resources;
public Backend snapshot tests establish compatible observation without activating
typed owning resources, opening, settings or controllers. Projection retains
cached payloads, provenance, sparse/completion/display keys and source bytes.
Existing owners retain entities, disclosure, focus, navigation, scroll and drafts.
Stock Root clears text selection on real tab mouse-down. Exact source Copy passes
after genuine reselection; pre-tab selection survival is not established.

Task status and AC checkboxes remain open, as do typed owning controller/resource/
composer/close/switch, B2-L3/B3/B4/B5, concurrent layout/theme/Markdown acceptance,
native/SDK/provider/remote and whole-task acceptance. Internally detached fixture
physical join/retirement remains UNVERIFIED. No next source lease is granted.

## Frozen runtime dependency composition lease

The parent-approved runtime-dependencies-composition scope grants eleven Rust
paths and three planning records. RuntimeDependencies captures a lazy adapter
factory and offline reader. A private boxed adapter forwards every RuntimeAdapter
method. Host composition retains identity allocation, validated roots and its
threaded worker spawner; initial, prepared candidate and recovery composition
clone the captured dependencies and raw session-root override. An unselected
host invokes neither factory nor reader.

AppServices retains the policy, AppView stores it before asynchronous startup,
and the startup handler opens the Host against the result's actual metadata
store. Existing release proof, cleanup, deadlines, client draft Arc, preference
target and rollback inputs remain owned by their current components. New tests
belong only to the three dedicated modules. The sole existing fixture change is
the lazy default field in stepped_fixture; reverse removal must recover its
original 124 lines exactly. This record makes no acceptance claim.

The required full Rust UI library gate may execute the unchanged isolated
fake_pi_for_commands fixture under the parent authority at
/Users/texas/Workspace/.octarium-ui-recovery/continue-backend-e5sgnuun/runtime-dependencies-composition-python-fixture-adjudication.md.
That exception covers its existing tempfile callers only. Python acceptance
drivers, direct Python execution and other Python fixtures remain outside scope.

## Accepted bounded runtime dependency composition

The independent four-field checker report is PASS with findings[], SHA-256
`2db8c24e270422813e90e6fa3c8146d8499b9d730ef4c2349756b4c72a2960bb`.
The [accepted composition contract](../../docs/spec/architecture/runtime-dependency-composition-contract.md)
records lazy captured policy, private seven-method forwarding, genuine
initial/candidate/recovery host composition, and actual asynchronous startup
adoption using the result metadata store and SavedUiState dependencies.
Host identity, validation, release, cleanup, deadlines, and client stores retain
their existing owners. This acceptance is limited to that increment; historical
failures remain above. Detached physical-worker joining, typed owning/controller/
composer/close/switch integration, B2-L/L3/B3/B4/B5, native/SDK/provider/remote,
and whole-task gates remain open. No broader checkbox is closed.

## Frozen settled-idle seam

The approved runtime-settled-idle-approved-scope.md leases three existing Rust
owners, three additive Rust modules and three planning records. Preserve the
original pump order/count and every original test/helper body. Capture only an
actual service Delivered/resource Applied quiet AgentSettled. Reuse host.idle_since;
fresh settlement resets it, active semantic work clears it, and attachment or
quiet maintenance never arms it. Preparation freezes scheduling without reviving
retired opening/prompt authority. Real monotonic time remains production policy.

At pump end, execute the existing run_once before settled maintenance. Hold the
actual active admission mutex through final semantic reconciliation, exact lease/
status preflight, capacity check, reservation and existing stop scheduling. Current
batch tails and contention defer; semantic work invalidates settlement. Preserve
the existing real 750ms deadline, worker recheck, result/drain/retirement owners,
resource/history identities and projection constructors. A scheduling observation
does not establish release. Private test time affects observation/maintenance only.

The external writer capture retains 6479 originals/full modes, complete test/helper
files and assertion locations, dirty patch and raw/text/NUL/cached index. Dedicated
fixtures use public Backend and Host construction with RuntimeDependencies, real
commands, issued receipts and controlled jobs/channels. A genuine five-second Host
behavioral red precedes production edits. Periodic expiry, original fixture migration,
UI/native/SDK/provider/remote and broader task acceptance remain outside this seam.

The retained resource projects a real new attachment as Starting. It enters Idle
on AgentSettled. The public attachment control follows that source contract and
checks its retained generation across quiet ticks, observer reads and rejected
foreign/stale settlements. A separate service-owner control makes the existing
set_active_work(false) call and checks settled-only eligibility before and after
grace without supplying any settled event or timestamp. It does not claim a
publicly projected Idle attachment.

## Settled-idle coverage repair

The parent consumed predecessor REWORK for SI-1 and SI-2. The repair adds a real
held get_entries control across the original settings and receipt deadlines,
plus separate adapter NotRunning and Stopping controls at the unchanged due
instant. Existing production behavior and all predecessor controls stay intact.

The approved individually cfg(test) test_pending_command accessor borrows the
actual retained PendingCommand. Only the new SI-1 control consumes this read
interface. It neither correlates the receipt nor changes its context or deadline,
and it does not exist in production builds. Removing this accessor must recover
the complete predecessor service.rs bytes. The additive adapter defaults remain
unchanged; status overrides affect the actual adapter seam under the runtime mutex.
