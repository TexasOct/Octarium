# B5 UI capability extraction

## Authorization and entry

The user accepts B1–B4 based on long-term use and explicitly authorizes B5:
"B1、B2、B3、B4目前我们的长期使用下已经完善且无异常，现在开始完成B5".
Preserve that behavior during structural extraction. This continues the existing
task; the broader sixteen-package and multi-Agent proposal remains planning.

Entry HEAD is `e9843457cb025c9e89810c84e4d2248dd95dac5a`, with 194 dirty
status entries. The complete captured input, raw index, staged entries, patches
and 903 external lock records are under
`/Users/texas/Workspace/.minipi-ui-recovery/b5-ui-capabilities-74z5ai13`.
The snapshot contains 900 files. Verification uses the private COW target
`/tmp/minipi-b5-target-74z5ai13` and stable `/tmp` temporary directories.
Original automated failures retain their original receipts and are compared with
the extracted tests; user acceptance does not turn those command exits green.

## Source-backed boundary

The source analysis is retained at
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/8f4c90aa-0aec-467f-b776-2e4d33255818/b5/boundary-map.md`.
Its findings, rather than old pending-production notes, determine this lease:

- Shared `minipi-ui` owns theme, reused components and syntax adapters. It has
  no application, Backend or Pi owner and no dependency on a feature crate.
- `minipi-sessions-ui` owns retained session views/controller/presentation,
  unsubmitted drafts, subscriptions and feature-local tests. Production execution
  uses `BackendHandle`/`WorkspaceKey`. Retained presentation compatibility state
  is active code and must be replaced carefully, not discarded as dead code.
- `minipi-files-ui` owns the tree/editor/panels, pure editor policy and client
  draft interface. File requests use the typed Backend contract; concrete
  `WorkspaceService`, `FileIoExecutor` and disk draft storage stay behind adapters.
- `minipi-workspace-ui` owns `AppView` and all its inherent impls, workspace/dock,
  shell/settings and existing terminal/subagent composition. AppView-owned session
  sidebar/catalog/command coordination stays here. Features expose narrow public
  handles and never import workspace or desktop.
- Desktop chooses the concrete local Backend and storage/lifetime implementations.
  Existing metadata activation and shutdown logic should be adapted, preserving
  its actual owners and deadlines. Do not replace it with a generic callback bag.
- Panel payload encoding is a neutral shared UI codec. Full dock layout conversion
  stays with workspace. Preserve persisted JSON exactly.

Production startup already uses `SessionController::from_backend`, but the
controller still compiles legacy Pi execution and uses backend `SessionResource`
for retained presentation. Files still calls concrete services. Those are genuine
B5 adapter requirements. Do not achieve dependency compliance by reexporting
concrete Backend/Pi modules through an API facade.

## Serial source ownership and gates

One source writer and one Cargo owner use this checkout at a time. Each stage
publishes a durable changed-path/hash/test-move/check handoff before its successor.
All source edits use `apply_patch`; mechanical directory moves may use filesystem
move operations with byte preservation checks.

| Stage | Exclusive owner and permitted source | Required handoff/gate |
| --- | --- | --- |
| Foundation relocation | Foundation writer: current UI roots/application tree, shared UI facade, new workspace-ui crate, desktop entry and local manifests/lock registrations | Mechanically relocate the intact application first so shared UI does not depend back on a feature; retain current session/file implementations temporarily inside workspace-ui. Compile workspace/all targets, preserve tests/assertions/resources and external lock/index. This is a staging milestone, not B5 acceptance. |
| Sessions extraction | Sessions writer: session UI tree, its AppView coordination split, narrow domain/API presentation values and narrowly required backend compatibility changes, shared panel codec, local registrations | Substantive sessions-ui with a service-only production boundary and private internals; preserve real typed opening/settings/queue/extension/editor/close/provenance behavior, fixtures and all original assertions. Production graph excludes Backend/Pi/workspace/desktop. |
| Files extraction | Files writer: file UI tree, typed Files client, injected client draft interface and implementation adapters, narrow domain/API file values and necessary Backend adapter parity fixes, local registrations | Substantive files-ui without concrete production Backend/Pi/host imports; verify external-file opening parity, conflicts/recreate/overwrite, revision fences, durable draft retirement and retained entities. |
| Workspace/desktop integration | Integration writer: workspace/shell composition, concrete desktop startup/storage/lifetime adapters, feature handles, architecture guards and live ownership specs | Final dependency graph below, unchanged binary launch, real facade-only composition, preserved dock JSON and original close/storage behavior. Run owner suites, complete workspace checks/strict Clippy/formatting and Node checks as applicable. |
| Independent review | Read-only checker on final delivered delta and actual receipts | Review graph, preserved assertions/resources, API paths and original/fresh failures against frozen source; return concrete findings. Repairs return to their exclusive owner before final acceptance. |

Moving the host first is necessary for independently buildable checkpoints:
`minipi-ui` cannot both provide shared components to a feature and import that
feature to retain `AppView`. Semantic workspace integration stays last.

### Foundation sequencing clarification

The foundation keeps the entire syntax implementation, bundled resources and
tests temporarily in workspace-ui alongside Files/settings. Their existing
owner-local `cfg(test)` parser reply gates cannot cross a dependency boundary.
The supervisor approved deferring shared syntax extraction to the Files stage;
do not add production inspection APIs or hidden test-support features to expose
those gates. The Files writer must establish a meaningful scheduling/observation
seam or retain pure parser controls with shared syntax and editor/AppView controls
with their actual owner. Final shared syntax ownership remains the target.

Shared UI owns theme and reused components now. Its component tests use a neutral
local Kit/theme initializer. The native typography harness and canonical stream
fixture remain shared; the relocated panel test references that single fixture.
The desktop entry changes from `minipi_ui::app::open_app` to
`minipi_workspace_ui::app::open_app` to break the shared/application cycle, while
the binary remains `minipi-ui`. Workspace still compiles Backend/Pi and intact
Sessions/Files implementations as explicit staging debt. No B5 acceptance follows
from this foundation stage. Actual gate receipts and move inventories belong in
the entry recovery directory's `foundation-checkpoint` handoff.

```text
desktop -> workspace-ui, sessions-ui, files-ui, shared-ui, backend
workspace-ui -> sessions-ui, files-ui, shared-ui, api, domain, i18n
sessions-ui/files-ui -> shared-ui, api, domain, i18n
shared-ui -> domain, i18n, GPUI
backend -> api, domain, pi
api -> domain, serde
```

## Preservation and verification

Keep `foo.rs` plus `foo/`, private implementation modules and selected public
facades; no duplicate source trees, empty forwarding crates, production `include!`,
dependency patches/upgrades or hidden features recovering consumer `cfg(test)`.
Move controller/panel/performance tests and fixtures to their actual owners;
cross-feature AppView/Dock assertions remain integration tests. Handle shared
syntax test reply gates explicitly. Inventory every original test identity and
assertion at its new owner. Baseline UI library receipts belong beside the entry
snapshot; do not mutate source until that baseline finishes.

Use serial Cargo with `--locked --offline -j1`, tests with `--test-threads=1`,
and the private target above. Save full logs and actual exits outside checkout.
Final verification includes workspace all-target check, owner tests, architecture
guards, strict Clippy, read-only formatting, external lock equality, acyclic graph,
headless normal/build/dev graph exclusion of GPUI and raw/staged index equality.
The existing main-thread typography harness may be run according to its existing
contract; it does not authorize launching the application or OS interaction.
Do not stage, commit, push, switch branches, archive tasks or edit real user stores.

### Sessions prerequisite: shared panel codec

The bounded Sessions continuation extracts the domain payload-to-GPUI leaf codec
to `minipi_ui::panel::encode_panel_state`. Sessions and Files panel consumers now
import that shared facade directly. Workspace retains recursive Dock/layout
conversion and a selected reexport for its own Terminal/Subagents consumers.
The codec uses domain names and `encode_panel_payload`, preserving the existing
wire representation without a concrete Backend dependency in shared UI.

This is a prerequisite component, not Sessions extraction or AC-B5 completion.
The production controller/resource remain in workspace-ui with their existing
Backend/Pi compatibility. Exact inputs, original assertion preservation, new
all-kind byte-equivalence control, gates and the next Sessions boundary are
recorded externally under the entry recovery directory's `sessions-codec`.

### Sessions prerequisite: retained client presentation

The next bounded component implements private `resource::client::ClientPresentation`
in workspace Sessions. It owns actual API snapshots and independent domain drafts,
activation, mode and disclosure, borrowing the existing transcript reader without
a reducer or transport. Genuine public Backend fixtures exercise buffer ownership,
sparse provenance/cache behavior, editor/version/lease fences and initial readiness.

This component is intentionally unactivated pending the atomic typed resource and
controller migration. Current production resource/controller behavior is unchanged.
The supervisor approved exactly two item-local `cfg_attr(not(test), expect(dead_code))`
annotations on the new private struct and impl; remove both during activation.
No whole Sessions/B5 acceptance follows. The entry recovery directory's
`sessions-presentation-1` contains actual gates, preserved failed fixtures and
the remaining activation/test-ownership map. Its current foundation identity
inventory includes 204 controller and 380 panel tests; historical 119/309 receipts
are older subsets, not the full current ownership obligation.

### Sessions activation in progress

The authorized combined migration has started in production source. The retained
UI resource now owns the existing `ClientPresentation` directly; concrete Backend
resource storage/Deref and both temporary reachability annotations are removed.
Observation intake delegates its fences and draft hydration to that implementation.
Transcript construction/synchronization now borrows typed reads and handles initial
absence explicitly. Model/thinking controls, model lists and the settings sink use
actual API choices/snapshots; settings intent dispatch uses the typed command path.

A narrow producer value, `SettingsSnapshot.recorded_model`, retains Backend's
resolved virtual-marker display identity independently of its original recorded
selection. This avoids copying SDK routing policy into UI. Shared immutable domain
predicates let both reducer and observer reads use the existing idle/retained-work
rules without reconstructing mutable conversation state.

This is a temporarily compiler-incomplete migration, explicitly authorized for
retained continuation. Remaining legacy controller mutations and unconverted
optional snapshot consumers must be migrated with their real test setup/authority
owners. Do not treat earlier prerequisite checks as activated UI acceptance or
restore the old Backend storage to hide those diagnostics. Current source hashes,
compiler errors, passing focused producer/domain gates and exact continuation
ownership belong in the entry recovery directory's `sessions-activation-1` handoff.
Whole Sessions/B5 remains open.

The next retained activation continuation removes the UI settings response decoder,
settings/inspection timeout ownership, inspection transport discovery and offline
history/settings workers. Retained opening now creates the resource/panel and uses
the real Backend opening command. The production controller still has legacy
runtime/host, command, queue, reducer and lifecycle paths to remove; old test
fixtures have not yet been migrated to the mandatory typed opening path.

Activity, extension, notice and subagent surfaces now read the optional observation
without fabricating an initial conversation. Shared lease-aware selection display
is a read-only `SettingsSnapshot::displayed` method consumed by settings controls
and workspace persistence. Local command-admission errors appear on the retained
panel, without injecting diagnostics or changing observed settings/transcript.

Preparation visibility requires the actual typed preparation contract: Backend's
session-close captures live in `state.session_closes`, and prepare does not set the
legacy resource `workspace_switch_prepared` flag. Publishing that old flag would
misreport preparation. Keep its remaining consumers unresolved until the genuine
command/publication/presentation transition is implemented and tested.

This continuation remains compiler-incomplete. Its source-bound check receipts,
test results, assertion/identity preservation and exact next-writer checkpoint
belong in `sessions-activation-continuation-1` under the existing recovery root.

The second retained activation continuation implements preparation visibility
from canonical capture ownership. `SessionSnapshot::transition_prepared` is
derived by the same helper as the lease preparation witness: a Session close
capture or nonterminal workspace release capture. Query and publication share
that derivation. Actual prepare/cancel/commit/terminal transitions publish it;
failed prepare publication cannot strand an unreturned capture. UI guards read
the observation through `SessionResource::transition_prepared`, not the obsolete
resource flag. Six canonical Backend tests cover actual captures, cancellation,
lease changes, asynchronous commit and observer-publication failures.

The UI legacy runtime/history projector and its event-drain execution are removed.
Draining always adopts Backend observations. Stop, extension responses and dialog
expiry no longer fall back to UI transport/reducer execution; Backend validates
the actual extension identity/version and deadline. UI code no longer supplies
its clock to extension-response dispatch. Original controller fixtures still
require explicit migration to the canonical owners, including the changed
extension call signature; preserving bodies is not working fixture acceptance.

At this retained boundary the source-bound all-target check still fails with
36 errors across commands, lifecycle, queue, runtime and workspace restoration,
with no compiler warnings. API29 and strict API/Backend library+test Clippy pass.
The latest full Backend run is 623 passed/1 failed of624, not a pass: an unchanged
host cancellation fixture failed during attachment with settings Busy before any
preparation. Two earlier varying startup failures and this identity passed when
checked individually without source changes; their causes remain unresolved.
The genuine cancellation snapshot fixture now expects only the new capture bit
to clear after the actual cancel receipt, keeping its original complete-snapshot
assertion intact. All failures and source-bound receipts are retained. Earlier
Backend618 acceptance resolved coverage only at its predecessor source boundary.

This remains an authorized compiler-incomplete continuation, not Sessions/B5
acceptance. Exact inputs, test/assertion preservation, failure identities and the
next writer's work belong in `sessions-activation-continuation-2` under the same
recovery root. Generic runtime/host ownership, original fixture migration, real
restoration integration, activation gates and the eventual Sessions facade remain
open. No baseline was rerun and no legacy controller was restored.

The third retained continuation removes public close/cancel/confirm fallbacks
to UI lifecycle mutation, and removes the UI queue transaction storage,
clear/rebuild response decoder, replay scheduling and deadlines. Queue actions
and Stop use real Backend requests/receipts. Returned queue text/images retain
the same merging and draft-slot behavior through typed payloads. The two original
pure inventory tests moved, with unchanged bodies/assertions, to canonical
Backend matcher tests; a thin test return-value adapter calls that production
predicate rather than retaining a second validation algorithm. The matcher now
shares borrowed payload iteration without changing its comparison or cloning
queued payloads in production.

A new canonical controlled-runtime startup test supplies a tight causal loop.
The captured forced-contention red completes the original start, holds the real
runtime mutex through attachment adoption, and observes the same generation1 /
Starting / settings-context3 / Busy / no-pending symptom with zero commands sent,
before any preparation. Changing only guard timing makes the free control pass.
The final two-ordering control preserves actual Busy behavior under contention
and verifies get_state, levels and history exactly once plus genuine confirmed
lease after serialized initialization. Original shared host fixtures/assertions,
timeouts, commands and production Busy/deadline policy remain unchanged. This
establishes a reachable scheduling cause, not the specific mutex holder in the
historical failed threaded runs; that attribution and shared-fixture repair
remain open. No temporary production instrumentation or fabricated RPC was added.

The justified current full Backend gate passes627/0:624 retained Backend cases,
two relocated UI inventory cases and one new coordination control. Strict Backend
library/test Clippy and eight-path scoped rustfmt pass. Earlier621/3 and623/1
failures, the forced red and focused successes remain separate receipts. API29
and strict API acceptance from continuation2 retain their unchanged relevant
source scope and were not rerun. Normal and final all-target UI checks still fail
with29 diagnostics across commands2/lifecycle10/runtime13/workspace restoration4,
zero compiler warnings; UI test compilation has not been reached.

This is still an authorized compiler-incomplete checkpoint. Exact535-input
source freeze, nine changed paths, every original assertion, the two canonical
test relocations, failed/green causal inputs and current gate receipts belong in
`sessions-activation-continuation-3` under the same recovery root. Generic runtime/
host ownership, real restoration initialization, original fixture migration and
activation gates remain open. Whole Sessions facade/crate and B5 are not complete.

The fourth retained continuation adds real typed dormant initialization. The API
initialized-opening command accepts cached name and optional local model/thinking
input; Backend validates the same scoped identity and explicit source as normal
opening, then seeds its actual resource before catalog/history workers start.
Missing model display metadata and unknown thinking values remain local choices;
capacity and runtime confirmation are never invented. History still owns its
recorded name/selection, a name-only restore still permits recorded/SDK default
selection, and repeat opening cannot replace an existing current choice or epoch.
First prompt execution captures the initialized selection through RuntimeService.

The workspace's actual session, tab, delayed-discovery and subagent restoration
callers now submit that input through the same production typed controller. The
input remains retained until an actual successful opening receipt. Draft text
stays client-owned; restoration no longer calls UI resource name/settings mutators.
Seven canonical Backend controls cover held catalog/history orderings, missing
model metadata, name-only precedence, existing current choices, source/scope
refusals, real workspace prepare/cancel and first prompt capture with no opening
RPC. All seven pass, as does fresh API29 coverage. A test-only incorrect result
variant was caught during compilation, corrected to the real `Prepared` result,
and its failed source-bound receipt is preserved.

Normal production compilation now reaches UI with25 errors rather than29:
commands2, lifecycle10 and runtime13, zero compiler warnings. The four restoration
diagnostics are resolved. This is not coherent Sessions activation: generic
controller/runtime/host ownership and legacy workspace teardown remain, and UI
test compilation and original fixture activation are still open. Source/test
preservation is separate from semantic acceptance. Exact continuation evidence
belongs in `sessions-activation-continuation-4` under the existing recovery root;
historical startup attribution and earlier failed gates remain unchanged.

At this source boundary the justified full Backend run passes634/0 with zero
ignored cases:627 retained cases plus the seven new initialization controls.
Fresh strict API/Backend library-and-test Clippy passes. The final workspace
all-target check retains the same25 UI production errors, so UI test compilation
has not been reached. Neither this headless coverage nor preserved original test
bodies establish working UI fixture migration or completed B5 extraction.

The fifth retained continuation removes the actual generic Sessions controller,
RuntimeSupervisor/SessionRuntime/SessionRuntimeHost storage, runtime/root storage,
worker/channel ownership and remaining UI command/start/stop/poll execution.
The obsolete UI runtime adapter file is removed; existing canonical RuntimeService
and its adapter remain the actual execution owners. Prompt/image/Stop/extension
dispatch uses typed Backend requests unconditionally; drain retains only bounded
real observation/receipt intake. Close intents and draft/image/queue restoration
keep their existing Backend paths. UI feedback becomes a narrow presentation
field rather than an execution host. No legacy cfg(test) controller was added.

The original start-reservation assertion now runs against RuntimeService's real
host, with replacement refusal and zero duplicate worker/start controls. The old
rename-version debug assertion is explicitly adapted to the original real Backend
rename RequestId after later accepted work; its refusal remains terminal and
cannot overwrite the newer name. These two canonical controls pass. The mapping
retains original/new expressions and their limits: this does not establish that
the old UI coalescing fixtures have migrated or that UI test setup compiles.

The retained controller's normal compilation now exposes the historical
workspace/switch.rs synchronous teardown callers, which still require genuine
asynchronous prepare/cancel/approve/validate/commit/progress receipt integration.
There is no synchronous success adapter or observed-state release authority.
Ordinary retained workspace selection remains separate. The removed catalog
detach helper already did nothing for a bound Backend controller; actual catalog
scope/service guards remain. Existing constructor call sites still supply the
now-unused session-root argument; removing that argument with fixture migration
is explicit staging debt, not retained runtime/root storage.

This remains a compiler-incomplete checkpoint, not coherent activation. Original
UI/controller/panel/performance setup must use the same real production typed
controller and canonical authority owners before acceptance. Preserve all prior
initialized-opening, preparation, optional settings/transcript and causal receipts;
unchanged headless production/API checks retain only their actual relevant scope.

The sixth retained continuation begins the historical explicit teardown adapter
replacement. Workspace UI now owns the original scoped Backend preparation
request and its genuine capture; session decisions derive from captured openings
and retained observations, including retained extension work. Missing initial
observations remain pending. Cancellation keeps an unfinished prepare until its
actual token arrives, then keeps its original Cancel request until Applied;
dropping a handle or clearing presentation cannot cancel Backend authority.
Ordinary navigation still delegates directly to retained selection. The existing
registry-removal teardown pipeline remains separate, with its terminal physical
release/retirement semantics unchanged.

The controller's unused session-root parameter is removed from every current
from_backend caller, including typed UI fixture setup. Root policy stays with
the Backend/workspace owners. This does not complete fixture migration: historical
approval/validation/commit/progress callers still need actual typed requests,
and native-close cancellation sequencing and the remaining original fixtures need
their composed controls. Exact source-bound failed compilation receipts and
constructor-only assertion/body mappings belong in
`sessions-activation-continuation-6` under the same recovery root. This is a
compiler-incomplete retained checkpoint, not Sessions activation or B5 acceptance.

The seventh continuation replaces the remaining synchronous switch approval,
validation, commitment and progress calls with original scoped Backend requests.
Two distinct validation handles bracket outgoing snapshot scheduling. Saved drafts
and the scheduled outgoing snapshot stay retained while validation is pending;
the next poll resumes the next phase. Original approval/query handles settle
before cancellation. Release requires the original terminal Commit receipt plus
exact released-lease progress, with execution deadlines still Backend-owned.
The UI fences its captured controller identity, blocks new selection during this
explicit operation, and resumes native close after actual switch cancellation.
The old test teardown mount helper now uses the same real typed constructor.

Normal production library compilation now passes. Actual test-consumer compilation
has been attempted and stops at15 initial legacy fixture/import/generic errors;
no original fixture is excluded. A strict library-only Clippy probe exposes seven
unused-import/dead-code groups in the staged Sessions surface, retaining its
actual failure. No new UI behavioral control has executed. These receipts do not
establish composed cancellation/native-close correctness or original fixture
activation. Exact source/test/assertion mapping, failed commands and remaining
work are retained under `sessions-activation-continuation-7` in the recovery root.
Sessions facade/crate and whole B5 remain open.

The eighth continuation starts actual original fixture migration with the existing
split-stream AppView/Dock case. It now obtains the concrete controller through
actual AppServices/Backend owner acquisition, registers the same four session
identities before activation, starts execution through typed Prompt and feeds the
unchanged normalized stream payloads through an injected RuntimeAdapter. It waits
for actual optional observations, retaining its original mount/focus/text/render
count/entity assertions. Direct UI resource attachment/reduction and OpeningJobs
are removed from this case. It shares the existing physical fixture-owner join.
This migrated case is not yet compiled or executed: actual global test resolution
now fails at13 initial errors rather than15, with further debt still masked.

Two strict library findings are resolved at real owners: the unused UI resource
reexport is removed (the old authority fixture names its real Backend value), and
redundant TypedObservation key/cursor copies are removed. ClientPresentation still
owns and enforces all original identity/cursor fences; the unchanged revision1
refusal assertion now reads that actual owner directly. Its exact expression
adaptation and the stream assertions are mapped in continuation8 recovery evidence.
Normal library compilation passes, while strict library-only Clippy retains five
dead-code groups. No runtime behavior, full fixture migration or B5 acceptance is
claimed; all source-bound failed gates and preservation limits remain retained.

The ninth continuation migrates the shared Probe's actual storage/composition:
the concrete production controller now binds a real LocalBackend and worker,
with a private fixture-local runtime transport adapter. UI fixture events enter
that runtime rather than a removed controller queue, and real Backend pumping is
explicit. The obsolete generic controller/runtime trait and deleted WorkerJob
import are gone. Old queued-job helpers are not aliased to pump counts. Their
authority consumers remain compiler debt; no-prompt attachment must preserve
its original command-count invariant at a canonical authority fixture, rather
than send an extra typed Prompt. Actual compilation now exposes1404 concrete
fixture/API errors: previously masked debt plus unresolved consumers of the
removed queued-job helpers. This is not successful fixture activation; the
expanded count does not establish how many diagnostics are new staging debt.

The parent identified that continuation8's visible-effect waits did not preserve
the two exact per-event Applied assertions. A corrective canonical resource
routing case now executes both original assertions with the same four identities,
generation1 and exact AgentStart/MessageStart/Text delta sequence. The focused
headless control passes1/0, and fresh strict Backend library/test Clippy passes.
UI waits remain UI coverage, not a disposition acknowledgement. Predecessor maps
are immutable; corrective exact expression/setup/execution evidence belongs in
sessions-activation-continuation-9. Normal production inputs and previous strict
UI five-group failure remain unchanged; no full Backend or baseline replay or
UI execution acceptance is claimed. All584 mapped original bodies remain at their
current owners awaiting complete fixture migration. Sessions/B5 remains open.

The tenth continuation ports three actual original queued-worker/startup cases
out of the uncompiled UI controller fixture into the existing canonical runtime
fixture: wake installation while locked, empty poll completion/rearm and startup
timeout/late-generation retirement. The original names, payloads, session-1,
30-second expiry, exact queued-worker counts, refusal/reservation/no-seed rules
and all assertion meanings are mapped to actual execution owners. The no-prompt
case submits no Prompt. Its former presentation runtime-state enum assertions
now check the actual starting/no-generation and typed failed/unattached facts;
these are explicit semantic adaptations, not unchanged expression claims or
new UI rendering coverage. Original UI definitions are removed because their
mapped canonical definitions really compile and execute, with no exclusions.

All three actual matched tests pass; fresh strict Backend library/test Clippy
passes. Global UI test compilation remains failed with concrete remaining setup
debt. Other mixed UI/authority cases, shared attach helper, the three AppView
OpeningJobs families and activation gates remain open. Preserve prior routing
correction and reports unchanged; exact case/expression/fixture maps and final
source-bound failed and passing receipts are in continuation10 recovery evidence.

Continuation11's source trace corrects the prior claim that execution facts alone
preserve the old unbound resource-state assertions. The historical controller
explicitly wrote Starting/Crashed and diagnostics; RuntimeService does not own
that separate projection. A genuine composed Backend query shows Dormant during
no-prompt startup and timeout, while attached generation1 remains Starting before
readiness. The attempted literal original Running projection fails (Starting !=
Running); its source-bound1-pass/1-fail receipt is preserved. Current distinct
canonical-behavior controls pass2/0 without claiming that old Running/Crashed
contracts pass. The supervisor directs unchanged production and refers the narrow
legacy enum/diagnostic contract choice to the user; no supersession or product
change is approved. Those exact expectations stay OPEN, with original remaining
UI definitions/assertions and all predecessor reports untouched. Execution-only
startup/token/late-stop facts continue to pass, but do not close projection proof.

Independent work moves the original lifecycle completion quota case to real
registered canonical stop producers and queued workers, preserving all5 assertions,
unopened-N identities, generation1/codeNone and quota2+2 ordering. Its actual
successor passes before the old definition is removed. A separate stale-deadline
matching-attachment authority-half control also passes; the original full UI case
remains because its Running projection contract is unresolved. Fresh Backend
strict library/test Clippy passes; global UI fixture compilation remains failed.
Exact source/case/assertion maps and unresolved projection evidence are retained
under continuation11. No legacy writes, new start API, extra Prompt or AgentStart
is used to make the disputed expectations pass; activation/B5 remains open.

Continuation12 moves four independent original polling/wake cases to the real
canonical scheduling/resource owners: one retry per slow drain, nonempty poll
wake/work reporting, generation-filtered diagnostic delivery after an empty poll,
and early-frame enqueue/rearm. All original assertion sites are mapped and the
four native successors pass before removal of old definitions. The race fixture
holds the actual empty result with its original registered producer/epoch, then
redelivers it after enqueue/early-frame notifications, replacing the old discarded
worker/manual tuple. Real service routing and the canonical resource reducer
produce diagnostic assertions; no UI projection clone or product seam is added.
Fresh strict Backend library/test Clippy passes. UI fixture compilation still
fails; the deterministic clock-budget and deferred lifecycle composition cases
remain, along with other shared fixture consumers and activation gates. The
specific legacy projection choice is still pending with no user approval:
timeout/matching resource-state proof stays OPEN; no enum/diagnostic supersession
or production projection change. Exact maps/receipts are under continuation12.

Continuation13 ports three complete original projection/history cases through
the composed Backend: full then incremental history/title/model/thinking replay,
noncursor full-history failure without replay, and information/activity/status/
widget delivery. Exact original payloads/assertions remain, with real issued
transport receipts, production decoder/correlation and actual Backend resource
projection. Canonical startup's required effective-state reply precedes its
real issued history read; no Prompt or extra history is introduced. All three
exact native successors pass before old definitions are removed, and strict
Backend library/test Clippy passes; UI fixture compilation remains failed.

A separate actual composed metadata/quarantine preservation probe is red: Saved
and None title updates work, but after direct canonical quarantine a later title
is still accepted. Its first held-empty-poll setup failure and corrected3-pass/
1-fail receipt remain source-bound. The supervisor directs retaining the full
original definition/assertions OPEN plus an explicitly named active red probe,
without adding Crashed, weakening quarantine or changing production. Parent is
auditing actual preconditions/guards; this is distinct from the unanswered legacy
enum/diagnostic choice and is not yet a new user decision gate. The three complete
ports are separate from that unresolved case. Exact evidence is in continuation13;
both unresolved obligations and activation/B5 remain open.

The parent subsequently authorized the exact canonical quarantine fence as B5
preservation: original UI and current service/host docs require matching captured
generation non-Exited events rejected; the canonical omission predates B5 entry.
RuntimeService now checks quarantine after its existing Exited branch, without
projection/stop/exit rewrite. The complete original metadata successor now passes
all4 expectations in the actual composed four-case history group. Canonical
inactive presentation is explicit; Backend opens do not prove typed UI selection,
entity observation or paint propagation, whose activation proof remains open.
The prior active red probe/failed inputs/logs/report remain immutable provenance;
its same expectations now belong the genuine original successor. A direct owner
control covers quarantined data, stale exit, exact exit and repeated exit. Fresh
production-dependent gates are required; old Backend634/whole UI-normal exact
reuse is invalidated. The separate legacy enum/diagnostic choice remains OPEN.
Successor evidence is under continuation13/quarantine-preservation-successor.

Continuation14 starts from that nested successor and the parent's interface-first
priority. The selected in-crate `SessionsHandle` now serves real AppView/workspace
open, retained-summary and panel-action consumers, retaining the same private
controller, resources, entities and weak callback ownership. Catalog/dock AppView
coordination moved from Sessions into workspace modules by byte-preserving rename
before scoped interface edits. Prompt/image/extension/queue/settings/Stop binding
now belongs to the feature; no execution worker, reducer or raw controller getter
was added. Existing remaining workspace controller access is not yet migrated:
this is a substantive facade prerequisite, not a public/crate extraction claim.
Shared typed UI fixture ownership and the real Sessions crate remain next work.

Final normal UI library check passes; UI test compilation remains1335 errors and
strict UI library Clippy remains5 groups. All584 inherited logical identities and
12,441 original assertion sites remain accounted for. No legacy supersession or
projection change was made. The resolved quarantine guard/Exited separation and
owner controls are now documented in the existing Pi lifecycle spec; no upstream
template tree exists here. No unchanged Backend653 replay was needed. Recovery
handoff, exact relocation/consumer maps, source-bound failed/successful receipts
and protected-state checks are in `sessions-activation-continuation-14` under the
existing B5 recovery root. Activation and B5 remain BLOCKED/incomplete.

Continuation15 closes outside-feature controller construction and retention:
`SessionsHandle::from_backend` takes the actual API handle/workspace/wake, while
selected/resident workspace state, native/product close captures, removal and
switch captures retain only the opaque feature handle. The controller module
and type are now private to Sessions; `from_retained` is gone. Selected read
guards retain compound RefCell/Busy chronology without exposing the controller;
typed weak handles and opaque equality identity preserve existing callback and
capture ownership. Normal production workspace, shell, discovery/restoration,
locale and subagent consumers compile through this boundary. Two existing typed
queue Root cases now share real Backend-backed handle construction and production
panel bindings; their complete original expectations remain OPEN/unexecuted.

Final normal UI library compilation passes. Strict UI retains2 resource/composer
groups after real None-opening, Stop and restored-draft consumers resolved the
other3 groups. UI test compilation is now1516 diagnostics, including newly exposed
outside-feature private-controller/old fixture consumers; this is explicit
compiler-incomplete staging, not a waiver or a no-regression acceptance claim.
All584 logical identities and12,441 assertion sites remain accounted:12,440 exact,
one explicit selected-handle call adaptation with unchanged queue target/result
expectation. The2 adapted Root setups are not counted as executed ports. Actual
Sessions crate ownership still needs presentation/shared UI/Pi-codec dependencies
and remaining fixtures to move coherently; no empty forwarding crate was added.
Detailed15 consumer/fixture/assertion/source maps and actual failed/successful
receipts are preserved under the existing recovery root. The legacy enum/
diagnostic choice and all unexecuted activation/release/UI obligations stay OPEN.

Continuation16 physically extracts the real `minipi-sessions-ui` implementation:
the opaque handle, private retained controller/client presentation, panel,
transcript/composer/rendering, local tests, counters and performance fixture now
belong to that crate. Workspace consumes selected root exports and retains
AppView/Dock/catalog/navigation/file routing plus four complete mixed integration
cases. Selection interception and the stable settings action/shortcut belong to
shared UI; feature-local fixtures retain the same theme, shortcut and selection
initialization without importing AppView. Neutral close/composer values move to
domain with Backend compatibility reexports. Typed Backend request factories
call the unchanged Pi allocator/validator, removing production feature Pi/Backend
edges. No decoder or execution owner was copied into UI.

The126 initial byte/full-mode moves and two exact mixed-case section relocations
are retained under `sessions-activation-continuation-16`, along with original15
before/history, source-bound gates and per-owning-target diagnostics. The new
normal-library public feature composition control supplements original cases;
it does not replace the unexecuted two queue Root setups, AppView/Dock bodies,
private-fixture obligations or unresolved unbound projection choice. Those and
whole Sessions/B5 activation remain OPEN; consult the actual16 final handoff for
gate scopes rather than treating a narrowed target as the old1516-error target.
