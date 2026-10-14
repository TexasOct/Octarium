# Backend extraction execution plan

## Approved execution: workspace retention, dialogs and loading

The user approved implementation and added workspace loading on 2026-10-12.
Follow the updated PRD,
[retention design](./research/workspace-agent-retention-design.md) and
[component ownership plan](./research/workspace-retention-implementation.md).
Existing task status and historical approvals stay recorded; no delivered
retention behavior or accepted gate is claimed before validation.
Older next-switch/rebind instructions below apply only to explicit teardown.

1. Capture current dirty source, original tests/assertions, dependency inputs and
   exact staged index. Preserve concurrent panel/Markdown work and all previous
   scoped PASS/failure receipts. Freeze actual signatures and a bounded source
   lease for each stage; use trellis-before-dev before Rust edits.
2. Add the application backend owner and scoped host acquisition without ordinary
   host replacement. Extract a single registry authority/writer and shared
   saved-session execution reservations; reuse the adopted generation, raw root
   policy and RuntimeDependencies, and retain worker/cleanup ownership. Validate
   two live scopes, no-UI pumping, shared-root duplicate startup refusal,
   capacity/refusal, registry changes and physical shutdown/join at the public
   backend seam.
3. Complete production typed session ownership: snapshot reduction, opening,
   settings, prompt/queue and versioned extension/editor observations. Keep
   original completions and client drafts. Remove production runtime driving from
   controllers only when those consumers work. Activate ownership at startup;
   never run legacy and backend agents for the same session concurrently.
4. Retain client file/editor/session views per WorkspaceKey. Replace ordinary
   selection with acquire/capture/bootstrap/publish, including None, latest-intent
   fencing, dirty-editor retention, late scoped writes and activated client
   persistence. Keep project removal on its explicit teardown route. Exercise
   actual workspace navigation with Rust/GPUI TestPlatform, including direct
   selection with active tasks and no confirmation. Absence of a visible banner
   alone cannot establish absence of stop/release effects.
   Add the workspace loading placeholder backed by scoped restoration/catalog
   and initial session-history readiness. Keep the header/navigation available,
   settle failures visibly, and ignore old-workspace completions. Ready retained
   workspaces and continued agent streaming must not re-enter loading.
5. Integrate explicit session close and all-workspace application shutdown.
   Enumerate hidden agents/dirty editors, collect decisions and use original exact
   release/stop/drain owners under one absolute finalization deadline. Keep failed
   slots and report partial teardown; prove actual worker completion and joining.
   Replace render_session_close_decision and its center-column insertion with
   existing dialog routing. Reuse the project-removal alert and route any remaining
   teardown Retry/Cancel decision through a dialog. Freeze the private decision
   adapter and scoped identities before edits; follow section 3 of the retention
   design for Cancel/Escape, on_close after OK, programmatic dismissal, duplicate
   admission and stale callbacks. Verify actual Root pointer/key/focus behavior
   and keep pending teardown separate from successful release.
6. Run acceptance cases AC-B2-K1..K3 and AC-B3-K1..K8 on frozen final inputs.
   Inventory any original selection test that expects stopping before migration;
   retain the original exact-stop assertions as explicit teardown controls.
   Review independently against all eleven cases before recording acceptance.

Planned serial verification commands for these stages, not executed by this
documentation revision:

```bash
cargo test -p minipi-backend --lib --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-api --test service_semantics --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui --lib --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui --test ui_architecture --locked --offline -j1 -- --test-threads=1
cargo check -p minipi-api -p minipi-backend -p minipi-ui --all-targets --locked --offline -j1
cargo clippy -p minipi-api -p minipi-pi -p minipi-backend -p minipi-ui --lib --tests --locked --offline -j1 -- -D warnings
cargo tree -p minipi-backend -e normal,build --locked --offline
```

Use one Cargo owner with an isolated target and stable temporary roots. Validate
formatting on leased paths and inspect whitespace without formatting concurrent
files. Freeze logs/exits/source fingerprints and count cases once. Existing
failures are historical evidence, not exemptions for new retention controls.
Full-task/feature-crate/native/provider/remote acceptance remains separate.

## Recorded composed editor observation and retirement acceptance

The actual fresh four-field checker parses PASS/findings[] with acceptance:none
after independent full Backend431/API20/Pi protocol37/domain_projection23, strict
API/Pi/Backend lib+tests Clippy, nine-path read-only formatting and tracked/cached
whitespace/preservation gates. Count511 distinct tests once; retirement4 overlaps
Backend431. The ordered retirement repair controls below have receipts within
their bounded scope. Follow
[the executable evidence record](./research/editor-text-observation-contract.md#independent-composed-editor-observation-and-retirement-acceptance)
for genuine red, owner/guard lifetime, active contention/poison preservation,
actual-retirement invalidation and exact source/assertion/index identities.

This PASS-only docs stage updates exactly ten existing documents/manifests using
trellis-update-spec. Node/read-only Git validate manifests, links/anchors,
whitespace, current bytes/modes,154 accepted entry inputs and the unchanged exact
raw/text/NUL/cached index. New receipts belong under
`snapshot-completeness-start-jNz3hC/editor-retirement-http2-recovery/docs` outside
checkout. The complete LAST
report has exactly ten supported keys, actual nonempty evidence and
noStagedFiles=false; injected preserveStagedIndex rejects. No Cargo, formatter,
source/test/dependency/mode/index writes, staging or archive occurs.

Preserve predecessor507/REWORK, red0/4 exit101, green4/0, writer511, format-diagnosis1,
original HTTP2/exit1/rejected/missing LAST/no checker or docs, disk validation,
recovered runtime acceptance and fresh independent511 as separate stages. Existing
outside-lease presentation remains unaccepted and preserved without attribution.
Future client considered identities, dirty Prompt protection and edit stamps are
plans. No full-task checkbox closes; UI/editor/composer/close/switch, B2-L3/B3/B4/B5,
native/SDK/provider/remote stay open, with UI521/18 and workspace fmt1 retained.

## Recorded composed capacity and host fixture acceptance

The stored four-key checker parses PASS/findings[] with acceptance:none after
fresh independent full Backend417/API19, strict API/Backend lib+tests Clippy,
five-path read-only rustfmt and scoped tracked/cached whitespace. Count436 tests
once; focused controls overlap. The six frozen host fixture steps below have
writer and independent receipts only within their approved scope. Follow
[the composed record](./research/context-window-projection-contract.md#independent-composed-capacity-and-fixture-acceptance)
for controls, three permitted body migrations, all441 assertions, hashes and
separate scaffold/red/full failure/recovered-delivery chronology. The four capacity
paths stay byte/mode identical through fixture work. No production repair follows.

This docs-only stage updates ten existing documents/manifests after stored PASS.
Node validates links/anchors/JSONL, bounded current source/modes/dependencies,
raw/text/NUL index/cached bytes, whitespace and supported report own keys with
preserveStagedIndex rejection. Durable recording-* receipts belong under
snapshot-completeness-start-PMOgWk/host-fixture-evidence/docs. No Cargo, source/test/
dependency/mode/index writes or formatter runs occur. Preserve unrelated UI prose
and bytes without actor attribution.89 staged paths/473 entries remain nonempty:
noStagedFiles=false. Prior Backend413/1 and412/2, HTTP2/exit1/rejected/missing report,
UI521/18 and workspace fmt1 retain their failures. B2-L3/B3/B4/B5, typed UI/editor/
composer/close, native/SDK/provider/remote and whole-task gates stay open.

## Frozen context-window projection execution

1. Read current contracts and source; capture original four-path bytes/modes,
   protected test prefixes, headless inputs/dependencies and exact index outside
   checkout. Inspect source/target ownership before running Cargo.
2. Persist this plan and the additive research contract before Rust edits. Add
   only two fields, one conversion helper and mappings in the two constructors.
   Migrate exactly the original API SelectedModel fixture with None; append tests.
3. Exercise integer-only conversion, origin/catalog distinctions, explicit local
   refresh, actual correlated confirmation, retained usage, public query/event/
   bootstrap/overflow agreement and unchanged work/completion/deadline ownership.
4. Run full Backend lib and API service_semantics, strict API/Backend lib+tests
   Clippy serially with locked/offline/j1 and single-threaded tests. Run four-path
   read-only rustfmt edition2024/skip_children and scoped whitespace checks.
   Retain complete logs, actual exits and distinct nonzero test-name counts.
5. Capture final inputs/modes/index and prefix preservation. Validate exactly the
   ten report keys and reject preserveStagedIndex in a negative control. Deliver
   writer evidence immediately; independent product review remains separate.

Use target /tmp/mpi-check/target and the approved context-window-projection-tmp
root. All durable evidence belongs in context-window-evidence/{writer,check,docs}
under snapshot-completeness-start-g5dmAY. Preserve concurrent outside-lease bytes;
protected headless drift pauses affected gates. No staging, restoration, commit,
archive or acceptance documentation follows from writer checks alone.

## Recorded typed observer/discovery acceptance

Parsed fresh four-field check-current-typed-observer-discovery.json records
PASS/findings[] after frozen composed checks: Backend410/controller119/background12/
startup6/architecture12,559 distinct passes, strict Backend/UI Clippy, UI all-target
check, sixteen-path read-only format and whitespace gates, all exit0.
[The executable evidence record](./research/typed-observer-discovery-contract.md)
retains original failures, missing raw history, exact source/index/mode protection
and the immutable reviewer-input limit. Observer/discovery, raw root policy and
unsubmitted stop scheduling are accepted only in that scope. Docs validate local
links/anchors/manifests, source/modes/index, whitespace and ten-key reports with
Node, storing durable receipts under recovery-evidence/docs; no Cargo rerun.
All task-wide checkboxes stay unchanged. Assign concrete subsequent typed panel/
resource/command/opening/settings, DTO, composer/extension and close/switch leases
before implementation. Native/SDK/provider/remote/B3/B4/B5 remain open.

## Frozen host binding execution

1. Preserve live bytes/modes/index/cached evidence and original test bodies.
   Record the supervisor freeze in the additive host binding contract.
2. Add and execute real shutdown timeout/second-call and panic reds before repair.
3. Implement the actual host state machine and narrow Backend admission/retirement
   owner seam; preserve original release handles and explicit approval.
4. Add real production-path workspace/None, cancellation, validation, exact drain,
   partial failure, retired admission, shared epoch and persistence controls.
5. Run the required serial fresh gates, retain raw logs/exits and verify protected
   source/tests/index. Deliver the supported ten-key writer report. Independent
   PASS and acceptance documentation remain separate stages.

## Recorded extension acceptance after REWORK repair

Fresh explicit independent PASS accepts the composed extension version/delivery
seam and service-before-expiry repair. Full Backend353/API18/Pi1 are372 distinct
passes; full Backend already includes extension/service/split subsets. Strict
API/Pi/Backend lib+tests Clippy and eleven-path read-only formatting pass. The
predecessor remains REWORK despite367 green tests. The new real queue/expiry red
and subsequent final green have separate receipts. Follow
[the executable contract](../../spec/backend/extension-reply-contract.md) and
[the accepted evidence](./research/extension-reply-contract.md#independent-acceptance-after-expiry-order-repair).

The numbered extension plans below are completed only within that bounded seam;
their proposal/pending-check language is historical. This docs-only stage reads
retained evidence and validates manifests, links, whitespace, current source/modes
and exact launch index with Node. It reruns no Cargo and changes no source/tests.
Original369 bodies/2366 assertions and the original357/2240 comparison, including
the sole approved current-lease fixture exception, remain preserved. No task-wide
checkbox closes. Host rebinding and typed controller/editor integration need
concrete source leases and their own gates; B2-L3/B3/B4/B5 remain open.

## Authorized extension expiry repair ordering

1. Read live source/contracts and the approved version expansion; capture current
   bytes/modes, original test bodies/assertions, dependencies and exact index.
2. Append combined expired-dialog guard controls using actual service/Backend
   ownership. Run a new service-issued queue/expiry control against unchanged
   production extension.rs; retain full pre-fix bytes, log and actual exit.
3. Remove the pre-service expiry shortcut only. Keep the existing service-validated
   DeadlineExceeded expiry branch and all current identity/error precedence.
4. Format temporary copies and apply patches. Run fresh full Backend/API/Pi
   serialization, strict API/Pi/Backend lib+tests Clippy and composed11-path
   read-only rustfmt/whitespace serially with the assigned target/stable roots.
5. Compare all current original bodies/assertions, protected bytes/modes, gate
   inputs/dependencies and exact index/cached patch. Deliver the supported ten-key
   report with negative schema control. Preserve predecessor REWORK and raw fails;
   acceptance documentation waits for fresh explicit independent PASS.

## Extension reply increment

1. Freeze the version/API and exact source expansion in
   [the extension contract](./research/extension-reply-contract.md) with the supervisor.
2. Preserve current source/modes/index and original tests/assertions before Rust
   edits; retain every historical failed receipt and accepted prerequisite.
3. Add actual replacement/identity/deadline controls, then implement Backend-owned
   versions and typed dedicated transport admission without ordinary receipts.
4. Run full Backend/API and strict scoped gates serially on frozen inputs, compare
   all original tests and protected index, and deliver supported writer evidence.
5. Obtain genuine independent PASS before separate acceptance documentation.

The version seam is a proposal. No implementation or completed checkbox is
claimed. Typed UI/editor drafts, host rebinding and B2-L3/B3/B4/B5 remain open.

## Recorded recovered ownership acceptance

The parent obtained and inspected genuine independent PASS before this docs-only
stage. Backend337/API17 are354 distinct fresh independent passes; inherited
writer337/API17/focused16 stay separate, with focused16 already in full Backend.
See [the verified record](./research/verified-ownership-and-snapshot-prerequisite.md).
The checklist below retains its original execution scope and is complete only
for the bounded assertion repair and unchanged snapshot prerequisite. No task-wide
checkbox closes. This stage validates manifests, links, scoped whitespace,
protected source/modes and exact current index with Node; no Cargo/source edits.
Next leases must freeze host rebinding, extension guards and typed UI contracts
before implementation. UI521/18, workspace fmt1 and native/SDK/provider limits stay.

## Test-only ownership assertion repair checklist

1. Read manifests/artifacts/contracts, trellis-before-dev and predecessor reports.
   Capture fresh dirty bytes/modes, test assertions, exact index/cached patch and
   preserved predecessor evidence outside the checkout; compare the494-file entry.
2. Persist the narrow original leakage-block migration and its structural validator
   design in ownership-assertion-contract.md before editing split.rs. Preserve all
   original owner/equality assertions and every other test/production source byte.
3. Test real plan_generation/rich_v3 with canonical identity and registry strings
   containing all original forbidden words. Inject forbidden root/registry/nested
   layout/dock/draft/order fields and require the same validator to reject them.
4. Format a temporary copy and apply source hunks only. Run full backend --lib,
   API service_semantics and strict API/backend lib+tests Clippy serially with
   locked/offline/j1/test-threads1 on /tmp/mpi-check/target. Use stable temporary
   roots containing snapshot-appearance-themePreset-activeWorkspace-navigator.
5. Run scoped read-only rustfmt/whitespace and before/after source/dependency/mode/
   index/assertion preservation checks. Retain complete logs/exits and validate
   the report's own-key whitelist with an unsupported-key negative control.
6. Deliver writer evidence for a genuine current independent verdict. Parent owns
   the read-only checker; acceptance docs wait for its explicit machine-readable
   PASS. Historical REWORK/test/infrastructure failures remain unchanged.

## Authorized snapshot completeness checklist

1. Read curated contracts and trellis-before-dev; record actual selected model
   signatures/consumers and projection paths in snapshot-projection-contract.md.
2. Capture current repository bytes/modes, exact index/cached patch and original
   backend99/sessions71/API16 test bodies/assertions outside the checkout.
3. Add semantic API DTOs and project retained summary/opening/settings facts through
   shared query/event/bootstrap constructors. Repair only required publication.
4. Add public command/query/subscription controls for independent held reads,
   loading/success/error/retry, settings stages/partial progress, selected metadata,
   explicit choices, stale preparation/reopen and nondestructive resync.
5. Format temporary copies and apply source hunks only. Run serial locked/offline/j1
   backend::tests, sessions::, API service_semantics, strict API/backend lib/tests
   Clippy, scoped read-only rustfmt and whitespace on /tmp/mpi-check/target.
6. Compare original bodies/assertions, final source/mode inputs and exact staging;
   retain full logs/exits/counts, whitelist-check the report and run its unknown-key
   negative control. Independent full backend lib review remains a separate gate.

Fresh independent queue-control PASS closes only the bounded StopWork/ClearQueue
and approved shared sequence gate. See [the contract](../../spec/backend/queue-control-contract.md)
and [the acceptance/next leases](./research/verified-stop-work-and-next-ui.md)
for235 fresh scoped passes, original-body preservation, raw failures and input/index
limits. Older pending-review statements below retain their historical scope.
This documentation increment runs no Rust/Cargo checks or source/test edits.
Production typed controller/composer/close/workspace and B3/B4/B5 remain open.

## Ordered StopWork/ClearQueue acceptance plan

1. Load curated implement/check context, Humanizer, trellis-before-dev, accepted
   exact-release report and live contract. Trace actual selected SDK clear_queue,
   tolerant response codec and UI clear-success/failure ordering without running Pi.
2. Capture live inputs/byte modes, exact staged entries/cached patch and original
   backend80/sessions69/API14 bodies/assertions outside the checkout. Preserve the
   parent stop-work-start-UDJNTD capture and historical failed receipts. Inspect
   real source/Cargo target owners; never kill unrelated processes.
3. Add actual production-command negative controls for held clear/no abort and
   clear Pending before acknowledgement. Run pre-fix red tests directly with
   locked/offline/j1/test-threads1 Cargo, stable TMPDIR/TMP/TEMP and assigned target.
   Save complete input snapshots, logs, actual exits and failure identities.
4. Implement typed API result/Pi list decoding, service-owned transport/deadline
   guards and Backend-owned compound completion/coalescing/query retention.
   Use apply_patch only for source, including formatting from temporary copies.
5. Exercise matching success/rejection then one abort, held abort, delivery and
   acknowledgement errors, exact text/raw tolerance, foreign/duplicate/stale/
   replaced generations, silent/late deadlines, observer drop/cancel/lookup,
   coalescing/mixed Busy/capacity and competing prompt/settings/close/release/idle.
   Apply only the expressly approved original fixture chronology migration.
   Supervisor approval `7aed9784-b9bc-4d4c-9e90-53699dfb5d72` expands requests.rs
   to repair actual command/query
   identity collisions using a shared service-bound sequence. Execute the distinct
   interleaved-ID red control before repair, then verify stable original outcomes.
6. Freeze final formatted relevant source/dependency inputs and run backend::tests,
   sessions::, API service_semantics, Pi protocol::/history::, both argv/header
   controls, strict API/Pi/backend lib/tests Clippy, read-only scoped rustfmt and
   whitespace checks. Cargo runs directly and serially on /tmp/mpi-check/target.
   Compare final relevant inputs and exact index/cached patch after gates.
7. Deliver actual signatures/phase errors/ownership, original assertion inventory,
   exact delta/fingerprints/logs/exits and schema-checked acceptance report.
   Run unknown-key negative control. Independent review, typed production UI,
   B3/B4/B5/full task/native/SDK/provider remain separate open gates.

Steps1–6 have implementer receipts in `/tmp/mpi-check/stop-work-cd65`. Final
pass3: backend99/sessions71/API16/Pi protocol37/history10/argv1/header1, all235
passed with0 failed/ignored; strict API/Pi/backend lib+tests Clippy passes.
Queue terminal ownership pressure exposed one further red0/1 exit101 after1025
actual ClearQueue completions. Queue-only bounded original-ID eviction now drops
expired backend queue completions, keeps Expired lookup and preserves surviving
client observers; terminal-green.log passes1/0. A matching-clear/abort-preflight
replacement control proves successful text survives StaleGeneration abort failure.
Prepass3 comparison against superseded pass2 inputs fails exit1 and remains in
preservation-prepass3.log/json; only fresh final source fingerprints establish the
final acceptance scope. All red/compile101/failed predecessors remain intact.
The final delivery artifact completes step7 with exact original bodies/assertions,
delta and fingerprints, index/cached equality, scoped read-only checks and a
supported schema with unknown-key rejection. The staged index stays nonempty.
Independent check remains the next gate; this does not close broader I6 or B3/B4/B5.

## Current bounded verification and continuation

The release writer and genuine independent read-only checker are complete for
the bounded exact-release seam. Independent results: backend80/sessions69/API14/
Pi-history10/argv1/header1, zero failed/ignored, strict Clippy and scoped read-only
format/whitespace checks. Documentation records signatures, capture/preflight,
deadline/drain ownership, cancellation, progress/errors and safe capacity in
[workspace switching](../../spec/backend/workspace-switch-contract.md) and
[the verified release record](./research/verified-exact-release-and-next-stop.md).
The record preserves both failed reports and actual whitelist diagnostics;
its fresh scoped proof establishes unchanged headless inputs and exact staging.

This docs increment validates task status, JSONL manifests, local links, scoped
whitespace, current source fingerprints and exact index/cached patch without
Cargo or source/test edits. Original backend68/569 assertions,65 unchanged
bodies/three approved chronology migrations and sessions67/519 unchanged
assertions retain independent evidence. Older release-pending statements below
belong to prior prerequisite scopes and are superseded only for this seam.

Next: review/assign StopWork/ClearQueue clear-response/abort/returned-text ownership
before implementation; then assign production typed UI integration and its
virtual-window gates. Neither proposal is implemented here. Full task, native,
SDK/provider, prior UI521/18 and whole-workspace fmt exit1 remain open. Do not
stage, commit or archive this bounded record.

## Ordered exact-release acceptance plan

1. Read curated context, accepted prompt receipts and actual release/runtime/UI
   references. Preserve the parent exact-release-start-4xYpTx capture and verify
   live leased bytes, modes and exact index entries against it. Retain complete
   original68 backend/original67 sessions bodies and assertion inventories.
2. Add production-command queued-worker negative controls before production
   repair. Run Cargo directly, serially, locked/offline/j1 with test threads1,
   target /tmp/mpi-check/target and stable temporary roots. Save full logs, actual
   exits, counts and failed names. Inspect existing checkout/target owners first.
3. Implement service-owned exact terminal correlation and fixed deadline without
   renewed stop retries, then Backend-owned pending completions, complete close
   capture and retained workspace approvals/preflight/progress. Preserve failures
   and outgoing authority. Use apply_patch only for source edits; reread bytes.
4. Apply only the three supervisor-approved fixture chronology migrations named
   in design.md. Preserve every substantive assertion and inventory each body
   delta against the parent capture; original historical49/37/47/64 inventories
   remain historical prerequisites.
5. Cover held matching stop, wrong/replaced generation, timeout, poison/silent
   worker, natural exit before/after commit, dormant close/reopen/revision changes,
   mixed workspace preflight, approval requirement, repeated committed progress,
   partial teardown, observer drop, retained lookup and query/event agreement.
   Also cover matching premature drain acknowledgement and actual preparation
   pressure against retained failed outgoing authority.
6. Format temporary copies of leased paths and apply bounded formatting hunks
   through apply_patch; never run a live write-mode formatter. Snapshot final
   formatted bytes/modes and compiled
   inputs, then run backend::tests, sessions::, API service_semantics, Pi history
   and both existing argv/header controls. Run strict backend lib/tests Clippy,
   scoped rustfmt and diff whitespace. Compare inputs after checks; drift
   invalidates affected receipts. Record exact index equality separately.
7. Deliver source signatures, error matrix, changed paths/delta, assertion/index
   evidence and complete red/green receipts. StopWork, production UI and full
   B2/L3/B3/B4/B5 remain open. Preserve original REWORK/red101/interrupted66/1,
   HTTP2/missing-report, docs-index rejection and protected UI-drift provenance.
   Do not stage, restore, commit, push, merge, archive or claim full acceptance.

Actual production controls retained under /tmp/mpi-check/exact-release-1d880
first exposed premature ReleaseSession completion and unapproved dormant
workspace effects (exit101, 0 passed/2 failed). A later preparation-pressure
control exposed eviction of failed outgoing authority (exit101, 0 passed/1
failed). Compilation failures remain separate diagnostics. Final writer receipts
and the independent review gate belong to the bounded external delivery report;
the earlier pass1 receipts are superseded after the capacity repair.

## Start gate

The task is in progress on `refactor/backend-capabilities`, HEAD `472d335`.
Continuation is authorized; preserve the dirty preference and concurrent UI work.
The original start instructions below remain historical. Do not recreate the
branch, activate another child, or require a clean baseline to continue.
The current continuation status and serial leases below supersede the earlier
B2-L desktop-deferral and Unsupported-arm descriptions. Their test receipts
remain historical evidence for their checked inputs.

The source baseline is `main` at `8c659c5`. Review `prd.md`, `design.md` and
`research/main-8c659c5-boundary-review.md`, including the explicit distinction
between passed automated acceptance and unverified predecessor native checks.
Require approval of this refreshed final summary before `task.py start`.

After approval, verify HEAD is still the accepted baseline and remaining edits
are only the reviewed planning artifacts. Create `refactor/backend-capabilities`
while preserving those artifacts, and activate this existing child. Capture source/index/lock and
isolated metadata/draft inputs before lifetime or schema edits. Preserve
complete before/after inventories, including untracked new modules and tests.
No new task or later child is needed for these work packages.

Read applicable specs in full before editing their layer. In particular,
`ui-module-guidelines.md` exceeds the 32 KiB automatic injection limit; follow
its source path and read the complete file before B2/B3/B4 UI changes.

## Work packages

Use the parent's [ownership contract](../10-04-workspace-remote-refactor/research/parallel-work-map.md)
for exclusive writers. Its older monolithic/vendor observations are historical;
the current child source review is authoritative for paths and dependencies.
B0 freezes and verifies concrete signatures from the reviewed design before
consumers begin; no downstream package substitutes its own interface.

| ID | Depends on | Owner and write scope | Gate |
| --- | --- | --- | --- |
| B0-A | Approved current baseline/plan | I: minipi-api commands/queries/events/snapshots/errors/capabilities, BackendId/key definitions, public feature-handle contract and manifest registrations | Compile and test nonblocking requests, explicit admission/cancellation, atomic snapshot/subscription and overflow/resync contracts; freeze identity, local policy and metadata schemas; no GPUI/network edge |
| B1-E | B0-A | Execution worker: minipi-backend backend/session runtime modules and dedicated headless lifecycle tests | Start/poll/stop authority works in isolated harness with generations, reservations, wake/drain, queues and exact release receipts |
| B1-M | B0-A | Storage worker: minipi-backend persistence and files/workspaces service adapters; desktop client_state/migration implementation and dedicated migration tests | API-conformant file/workspace operations and versioned client/backend records; readable original data, scoped identities, migration/rollback fixtures |
| B2-L | B1-E, B1-M | I: LocalBackend composition/public facades, metadata activation, UI SessionController/AppView and desktop bootstrap handoff | Desktop uses headless authority under unchanged local policy; dormant reads/first-prompt argv, contention/backpressure, idle release, save/close/switch and native-close callback paths pass Rust/TestPlatform tests |
| B3-S | B2-L | Sessions UI worker: old UI session feature -> minipi-sessions-ui controller/view-model/views/commands/dialogs and feature tests | Session handle/event sinks compile; retained state, selection/disclosure/Markdown/scroller and subscription teardown tests preserved |
| B3-F | B2-L | Files UI worker: old UI files feature -> minipi-files-ui controller/view-model/views/drafts-store and feature tests | File handle compiles; retained editor/drafts, save/conflict/recreate, revision/close and keyboard routing tests preserved |
| B4-W | B3-S, B3-F | I: workspace UI -> minipi-workspace-ui; desktop shell/composition/settings; shared UI/theme registrations | Feature handles compose without cycles; dock/placeholder restore, two-phase switch/close, focus and shared-component paths pass Rust/TestPlatform tests |
| B5-G | B4-W | I: full local/headless acceptance, live specs/context updates and final review | All AC-B1-AC-B5; package/lifetime/resource/assertion inventories, complete Rust and TestPlatform regression acceptance; separate native limits retained; no protocol implementation begins before this child is accepted |

B1-E and B1-M run concurrently against the accepted API in separate backend subtrees. B1-M owns the storage adapter implementation; I owns shared backend composition and metadata activation. B1-E does not remove UI runtime code while B1-M is running. B2-L performs the actual single-owner runtime handoff after both implementations pass.

B3-S and B3-F can run concurrently after B2-L accepts their exact shared handles. I owns cross-feature AppView/dock/shell and public facades; feature workers submit needed exports/imports and preserve internal private/test seams without broad visibility changes. B4-W follows both feature handles. It decides actual reused components from their real callers and keeps dependency direction workspace -> feature handles -> shared UI/API.

Integrate each ready B1 or B3 result independently, serialize shared
registrations, then run the consuming integration gate. Delegation is used only
when authorized under the session/project protocol; retain one writer per
shared cwd and one Cargo process. API/schema/handle changes pause affected
consumers for review/rebase. Roll back exact task-owned changes from the live
snapshot; retain migration input and partial-teardown outcomes. B5-G remains
the prerequisite for protocol implementation.

## Ordered execution checklist

- [x] B0-A: Register `minipi-api`; preserve all external Cargo lock records.
  Publish typed service contracts and scoped identities, verify ticket/drop/
  cancellation behavior, and freeze schema/feature-handle contracts.
- [x] B1-E: Move the runtime adapter and lifecycle scheduling into backend.
  Headless tests drive start completion, empty-poll wake, burst drain,
  reservations, stale generations, uncertain delivery, idle release and stop.
- [x] B1-M: Build contained file/workspace adapters and client/backend migration.
  Test valid/default/unavailable/invalid inputs, publication failure/crash,
  repeated startup, original-byte preservation and backend-scoped draft copies.
- [ ] B2-L: Make the existing desktop use LocalBackend before moving views.
  Retain dormant opens, first-prompt argv, settings synchronization, view entity
  identity, request receipts and complete two-phase file/session teardown.
  L1 surface and L2 host/bootstrap are delivered. L3 typed production session
  client and full B2 semantics remain unaccepted. The following composition
  receipt records the earlier partial increment.
  The composed service is landed in `minipi-backend` (`crates/minipi-backend/src/backend.rs`
  + `backend/tests.rs`, registered in `lib.rs`) implementing `minipi_api::Backend`
  over the B1-E `RuntimeService` and B1-M `FileServiceAdapter` /
  `WorkspaceRegistryAdapter` with the production `EventHub`/`RequestQueue`.
  11 headless integration tests drive real service paths (admission/completion,
  queue-full refusal, pre-execution cancellation, retained outcomes,
  snapshot+subscription barrier, scoped identity, contained file queries).
  Desktop host bootstrap and activated preference persistence now exist.
  Remaining work replaces the production `SessionController`/`AppView`/close/
  switch drivers with the typed API client and establishes session semantics.
  Backend session Command/Query dispatch now exists; each arm still needs its
  behavior gate. The current serial leases below define that work. B2-L's full
  gate remains unmet, so the checkbox stays unchecked.
  **In-scope check result: no defect fix required.** The independent check
  (`check-B2-L.json`) labels the landed composition sound and its single
  BLOCKER "scope-not-met, external to checked sub-increment" — i.e. the deferred
  work above, not a code defect. Revalidated green: backend 212/0, api 14/0,
  domain 14/0, strict Clippy 0, fmt 0, workspace check 0, lock external
  source/checksum lines byte-identical; scoped source unchanged since handoff.
- [ ] B3-S/B3-F: Move feature trees/tests only after B2-L passes. Preserve all
  original assertions and test identities in an explicit move inventory.
  Replace concrete backend/Pi imports with API and client adapter handles.
- [ ] B4-W: Move workspace and desktop composition; update the native example
  and performance fixture registrations without duplicating source copies.
  Verify no dependency cycle and no feature-to-shell/shared-UI reverse edge.
- [ ] B5-G: Run complete acceptance on frozen source, independent review,
  update live contracts and document any actual native/SDK limits.

Do not change data ownership and crate locations in the same first batch.
Metadata activation and runtime handoff are the B2 integration owner's edits.

## Planned checks

Refresh only local lock records after new member registration with an offline
Cargo operation, then verify external records/checksums against the captured
baseline. Use `--locked` for all subsequent checks. No dependency upgrades or
registry overrides are part of this task.

```bash
cargo metadata --locked --offline --no-deps --format-version 1
cargo check -p minipi-api -p minipi-backend --all-targets --locked --offline -j1
cargo test -p minipi-api -p minipi-backend --all-targets --locked --offline -j1 -- --test-threads=1
cargo check --workspace --all-targets --locked --offline -j1
cargo test --workspace --all-targets --locked --offline -j1 -- --test-threads=1
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo tree -p minipi-api -e normal,build,dev --locked --offline
cargo tree -p minipi-backend -e normal,build,dev --locked --offline
node --test crates/minipi-pi/src/offline-settings.test.mjs
cargo check -p minipi-desktop --example markdown-native-fixture --locked --offline -j1
```

Before B1, tests must fail when service ownership is incorrectly tied to a view,
when an admitted operation is replayed, or when migration adopts one new file
without the other. Test the production UI callback/subscription and close paths
with TestPlatform after B2/B4; headless tests alone do not establish routing,
focus or retained entity behavior. Preserve original failures and complete logs.
Use explicit adequate tool/subprocess deadlines and a stable TMPDIR/TMP/TEMP;
the accepted UI suite took about four minutes, so a 60-second runner is invalid.

Record actual terminal exits, per-executable counts and before/after source
fingerprints. On infrastructure failure preserve the partial diff and receipts,
then use a same-protocol recovery; do not switch agent execution modes silently.
No implementation tests have been executed for this planning refresh.

## Current continuation status and serial leases

| Increment | Status | Remaining work |
| --- | --- | --- |
| L1 service surface | Delivered | Session dispatch exists; behavioral parity remains incomplete |
| L2 desktop bootstrap | Delivered | Live startup retains LocalBackendHost; scoped preference seam independently PASS |
| L3 typed production session client | Unaccepted | Production still constructs SessionController with RuntimeSupervisor |

Full B2-L, B3-S/B3-F, B4-W and B5-G checkboxes remain unchecked. Dispatch coverage
does not establish parity for every session command/query. Follow
[the preference contract](../../spec/backend/client-preference-persistence-contract.md)
for backend63/UI56 evidence, pending intent, validated recovery, registry
revalidation, failure drain/retry and shared persistence deadline. No Cargo
or Rust changes were made by this documentation refresh.

The source-backed proposal is
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/b370e91d-9b2b-4b97-9869-893b09b11ac4/backend-capabilities/typed-session-handoff-after-rework.md`.
Its observations are planning evidence, not executed backend regression proof.
The independent adjacent `recheck-client-activation-loss.json` records
`value.verdict = PASS` only for the preference seam. Preserve the recovery
snapshot at `/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/typed-session-start-qhiey3nr/`.

Backend owns runtime scheduling, reservations/leases, accepted correlation,
confirmed settings, authoritative history/conversation and release records.
UI owns retained entities, unsubmitted Prompt/Steer/FollowUp drafts,
selection/disclosure/scroll/Markdown caches, focus and presentation persistence.
Backend SessionResource still embeds drafts/presentation; ConversationSnapshot
excludes drafts. Extract client state without a second mutable authority.
Extension editor text and returned clear-queue text need typed identity/version
guards before they can affect client drafts.

### Delivered backend-only writer: typed settings response projection

Independent acceptance now passes for this increment: backend 34/0 and sessions
64/0, zero ignored, strict backend Clippy/scoped rustfmt/diff-check exit 0, with
291 independent compiled inputs unchanged. All 29 original backend test bodies
remain unchanged. The implementation's separate inventory covers 142 inputs.
The five delivered source paths include private `backend/session_projection.rs`
and the approved narrow `sessions/service.rs` context/history helpers; host and
resource settings inputs remain unchanged. See
[the recovery record](./research/recovered-attached-settings-contract.md) for
receipts, hashes, preserved failures and the exact next proposed source lease.
No B2-L/L3/B3/B4/B5 checkbox is closed by these scoped receipts.

The following paragraphs preserve the original first-writer brief and its
pre-repair observations. They are superseded by the delivered source contract
and are not instructions to repeat this implementation or its checks.

Make existing typed settings snapshots truthful and consume real correlated
attached-settings responses in backend. Live `pump` discards the resource's
routed response; `settings_snapshot` hardcodes `confirmed_lease` and `failure`
to None and publishes changes before runtime synchronization. This is a bounded
prerequisite, not full session parity.

Exclusive allowlist: `crates/minipi-backend/src/backend.rs`,
`crates/minipi-backend/src/backend/session.rs`,
`crates/minipi-backend/src/backend/tests.rs`; narrowly needed correlation helpers
in `sessions/runtime/host.rs` and `sessions/resource/settings.rs` under that crate.
Prefer a private `backend/session_projection.rs` registered by `backend.rs`.
No UI, persistence, domain, API, manifests or lockfile edits. Review any named
scope expansion before editing. Keep foo.rs roots and narrow facades.

Existing seams: `RuntimeService::correlate(&mut self, id: &SessionId,
request_id: &str) -> Option<PendingCommand>`,
`LocalBackendWorker::pump(&mut self) -> usize`,
`settings(&mut self, session: SessionKey, intent: SettingsIntent)
-> Result<CommandResult, BackendError>` and
`session_settings(&mut self, session: SessionKey) -> Result<QueryResult, BackendError>`.
An optional private `project_session_response(&mut self, session: &SessionId,
generation: u64, response: RpcResponse)` is proposed, not a public API.

Consume actual internal routing, correlate once, reject unknown IDs, wrong
session/generation and stale context, and preserve identity quarantine. Expose
existing SettingsSnapshot/BackendError/SessionChanged values. Confirmation must
belong to the current service/session/generation; sending a setter does not
confirm selection. Preserve failure distinctions and publish final snapshots
after generation synchronization. Never replay accepted setters or fabricate
RpcResponse/DecodedRecord bridges.

Use backend/tests.rs's queued-runtime harness and actual issued IDs. Assert
unknown/wrong-generation replies have no effect, setter acknowledgement precedes
reads, omitted-data thinking acknowledgement confirms clamp/no-op, stale context
cannot overwrite confirmation, query/event expose failure, and exit invalidates
the lease with honest unknown outcome and no replay. Final subscription
generation/confirmation must match query; settings-only updates advance event
cursor independently of transcript revision.

Preserve `rename_and_settings_setters_require_a_live_generation` and
`synchronization_accounts_for_all_three_outcomes_and_exit_is_honest` identities
and assertions. This first lease retains attached delivery behavior; later
dormant parity explicitly distinguishes local choices from attached setters.
Harness migrations are allowed with an identity/assertion inventory; no skipped
tests or weakened behavior assertions.

Planned focused checks for that later writer, not run by this increment:
backend::tests, synchronization_accounts_for_all_three_outcomes_and_exit_is_honest,
and backend lib/tests strict Clippy. Run Cargo serially with `--locked --offline
-j1`, tests with `--test-threads=1`, `CARGO_TARGET_DIR=/tmp/mpi-check/target`
and stable TMPDIR/TMP/TEMP. Save complete logs, actual exits, exact changed paths,
staging inventory and compiled input hashes before/after outside the repo.

### Accepted dormant-local-selection and next ready increment

Independent recheck PASS accepts dormant local model/thinking/default selection
and preservation of Sync/UnknownOutcome through repeated refusals until explicit
Refresh/Retry. Backend37 and sessions64 passed, zero failed/ignored; strict
checks exited 0 with all 298 compiled inputs stable. Original REWORK and the
rework's unsuccessful receipt remain historical failures. The exact signatures,
failure matrix, source hashes, assertion inventory and independent receipts are
in [the live settings contract](../../spec/backend/session-settings-contract.md#verified-backend-dormant-local-selection)
and [the dormant acceptance record](./research/verified-dormant-selection-and-next-opening.md).
No full B2-L/L3/B3/B4/B5 checkbox closes.

The following saved-opening proposal is historical; independent opening/history
PASS now supersedes it within that bounded scope. The linked dormant record
defines four backend paths (backend.rs, backend/session.rs, private new
backend/opening.rs, backend/tests.rs) and a proposed narrow sessions/service.rs
root/spawner seam requiring review, configured saved-path discovery, retained
opening incarnation and independent catalog token, history source revision,
active ancestry versus append cursor, exact source/title retention and focused
tests. Assign that source lease and freeze the existing typed unknown-cursor
refusal before implementation. First-prompt/deferred receipts and exact release
remain subsequent gates. No Rust or Cargo change is part of this documentation
stage; accepted preferences and concurrent UI work remain protected.

### Accepted saved opening/history and next first-prompt gate

Independent `recheck-opening-workspace-preparation.json` accepts opening/history
after the real PrepareWorkspaceRelease/CancelWorkspaceRelease guard repair.
Backend49/sessions64/Pi-history10 pass with zero failed/ignored; strict scoped
checks exit 0 and all 308 independent inputs remain stable. All 47 pre-repair
bodies/329 assertions match; original37 identities/195 assertions remain, with
one documented fixture borrow extraction and 36 byte-identical bodies. The
original workspace-guard REWORK/backend47 receipt, executed exit101 red control,
no-op REWORK, capacity/HTTP2 interruptions and earlier failures stay unchanged.

Follow [the live opening/history contract](../../spec/backend/saved-opening-history-contract.md)
and [the acceptance/next-prompt brief](./research/verified-opening-history-and-next-prompt.md)
for exact signatures, cursor/error matrix, tokens, retained actual completions,
prepare/cancel semantics, source hashes and full receipt locations. The earlier
documentation run observed 56 staged paths at its intermediate checks, but final
automatic acceptance rejected `Staged index changed after launch.` Preserve that
rejection and original report. The recovery starts with 89 staged modified paths
and 473 total index entries; noStagedFiles=false. Current protected tree is
`78baaab5cd580eafb6e87735ae9596d34a3042fd`, text-entry SHA-256
`35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a`.
Do not restore the old 56-path tree. This documentation recovery runs no Rust/Cargo
verification or implementation.

Next assigned work is first-prompt argv plus deferred admission/delivery. The
integration owner selected pending original Prompt handles, existing retained
outcomes and no API edits. Follow
[the assigned first-prompt contract](./research/first-prompt-admission-contract.md)
and retain fresh capture, exact delta, assertion migration inventory and serial
validation logs under /tmp/mpi-check/first-prompt-91466. The implementation owner
holds the seven source paths and optional private prompt module listed there.
That contract defines the ownership/error matrix and required controls. The
implementation writer's frozen checks pass (backend63/sessions66/Pi-history10/
API14, strict scoped Clippy/fmt/whitespace), with fourteen backend and two service
controls added and all original identities retained. Preserve the failed attempts
and approved asynchronous fixture chronology. Fresh independent read-only review
remains required. The older public Deferred proposal
is historical and superseded. Preserve all current49 tests and original37/47
assertions. Exact release remains a subsequent gate. No B2-L/L3/B3/B4/B5
checkbox closes; full UI521/18, workspace fmt exit1, native/installed-SDK and
actual Pi/provider execution retain their limits.

### Subsequent serial gates

The current first-prompt REWORK repair is authorized under the existing eight-path
source lease and three task-artifact paths. Capture fresh live source/index under
/tmp/mpi-check/prompt-eligibility-f9b5, preserve the original writer/reviewer reports,
execute Prompt/Rename and unlocked-history negative controls before production
changes, then enforce service version eligibility and projection-before-delivery.
Keep all backend63/sessions66 identities and assertions. Run all assigned serial
scoped checks on final formatted bytes, record every failure and compare source,
dependency and protected index inputs. Independent acceptance remains pending.
Successor evidence is /tmp/mpi-check/prompt-after-http2-702. The retained pre-fix
rename/history controls each failed 0/1; the interrupted 66/1 fixture result and
HTTP/2 failure remain unchanged. Final writer checks pass 68/67/10/14 plus both
Pi controls and strict scoped checks. No new task, source restoration or staging
occurred. Hand off these frozen inputs for a fresh independent read-only recheck.

Fresh independent PASS now closes only the bounded first-prompt gate. Follow
[the delivery contract](../../spec/backend/first-prompt-delivery-contract.md) and
[the acceptance/next-release brief](./research/verified-first-prompt-and-next-release.md)
for source-backed signatures/errors, 161 independent scoped passes, 7116 stable
input paths, assertion preservation and retained failure/index provenance.
No Rust/Cargo checks were rerun by the acceptance documentation stage.
Next is the exact-release brief's concrete source/contract review before assigning
its implementation lease; no release implementation occurs here. Broader B2-L/L3/
B3/B4/B5, UI/fmt/native/SDK gates remain open. The numbered first-prompt requirements
below retain their historical execution scope, with the bounded gate now accepted.

1. Backend first-prompt argv and deferred admission/delivery: build on accepted
   saved path/title/source bytes, ancestry/append cursor, independent opening
   tokens and explicit/restored choices. Retain the first intent while reads run
   without spending contention retries; capture separate provider/model/thinking
   argv once at eligible start and retain it across retries. Keep original API
   handles pending until real send acceptance or typed failure using the existing
   Completion/RetainedOutcome/RequestOutcome seam. Identical unsent submissions
   share a nonzero intent version and one send; changed unsent intent settles old
   observers with session-scoped Cancelled. Only actual acceptance advances
   downstream_accepted, completes Delivered and clears the matching slot; use a
   real RuntimeLease. Preserve 30-second
   settings stages, serialized history receipts, late timeout reply, read-only
   Retry and one full replay after attached cursor rejection.
2. Exact session/workspace release: clear-queue acknowledgement precedes abort
   and returned-text transfer, with failed-clear fallback. Retain dormant
   identity/revision approvals and committed progress; report release only after
   exact-generation terminal stop/drain acknowledgement, with honest stale,
   failure and timeout outcomes. Stop scheduling alone is not release.
3. Production typed controller: use BackendHandle/WorkspaceKey, typed outcomes
   and atomic snapshot/subscriptions. Overflow requires fresh bootstrap with
   service epoch/cursor checks and preserved client state, never command replay.
   Preserve retained entity, focus, selection and production callback assertions.
4. Feature crates after L3 acceptance, then workspace/shell composition after
   feature-handle acceptance. Move tests/catalogs/fixtures with owners, maintain
   acyclic dependencies and avoid production cfg(test) export workarounds.

Freeze each signature/gate before consumers. Inventory original settings,
opening, deferred, close and workspace identities/assertions, including
`settings_timeout_preserves_history_receipt_for_late_reply_and_retry`,
`settings_history_is_serialized_recovers_once_and_preserves_leaf`,
`dormant_tabs_select_independently_and_first_prompt_captures_parameters_once`,
`first_prompt_is_delivered_once_without_automatic_rename`,
`deferred_delivery_does_not_clear_later_unsubmitted_edits`,
`workspace_switch_commit_reports_only_exact_acked_resources` and
`a_stale_stop_result_never_releases_a_replacement_generation`.
Live thinking feedback invents no marker/cursor; streaming thinking and settled
model policy remain intact. Preserve virtual/physical SDK resolution and
close/reopen guards. Headless injection does not establish painted interaction.

One exclusive writer and one Cargo owner, serially. No first-batch UI migration
or crate relocation, networking/Tokio/SSH, dependency upgrades/overrides, native
automation, commit/push/archive or remote-child activation. Prior raw workspace
fmt exit 1 and UI 521/18 retain their real limits. Native, installed-SDK,
popup-pointer and whole-task acceptance remain unverified. Shared-deadline
evidence does not stall two real filesystem writers simultaneously; already
started I/O can finish after timeout and pending unsaved choices remain transient.

## Workspace host binding continuation validation

Use the delivered binding contract and its final recovery/readiness decisions.
The source lease remains ten Rust files, with additive tests in the three
specified test modules. Preserve original bodies/assertions and staged blobs.
Validate current source with serial locked/offline Backend lib, API
service_semantics, the retained Pi extension serialization control, strict
API/Pi/Backend lib+tests Clippy, scoped read-only rustfmt and tracked/added
whitespace checks. Retain every failed receipt and its actual exit alongside
the final receipts; earlier successful suites do not cover later edits.

The writer delivery includes actual bytes/modes/index comparisons, the guard
launch/send/drop/claim and physical-query caller inventory, and validation of
the ten allowed writer-report keys with an unsupported-key negative control.
Fresh independent review must read the delivered authority corrections before
it evaluates recovery or producer failure. This execution record grants no
native, UI, remote or whole-task acceptance.

The resumed writer also verifies the approved failed-commit proof correction and
three-transaction fixture policy in the binding contract. Preserve the full380/1
failure and each later failed control or lint receipt. A fresh full Backend pass
must follow the final test/format edits; focused passes are overlapping evidence.
Independent review must challenge committed observer-capacity Busy, one proof
admission, exact identity/capture matching and cancellation after a competing
commitment before any acceptance documentation stage.

## Host REWORK repair after HTTP/2 interruption

Preserve the predecessor independent 407-pass REWORK and the failed HTTP/2 writer
and workflow. The interrupted four-control behavioral red is 0/4, exit101; its
repair-1 is 4/0, exit0. Two scaffold compile failures are not behavioral reds.
New receipts live under /tmp/mpi-check/workspace-host-binding-rework/http2 and
must not overwrite those four interrupted receipts.

1. Reconcile the 503-file OHAHo8 input, current formatting, modes and exact staged
   blobs. Keep automatic helper formatting and record its actual no-index diffs.
2. Complete actual full/Busy candidate ownership, successful join/fresh prepare,
   sticky timeout/panic and shutdown deadline controls. Complete initial/recovery
   held validation, result-before-completion, late joins, healthy/panic branches
   and cancellation failure retention without release replay.
3. Preserve the additional controls-1 failure, 11/1 exit101: Failed polling
   re-admitted cancellation after its original Applied result and validation
   timeout. Prevent that re-entry without changing failed-Commit positive proof.
4. Format temporary copies and apply scoped patches. Capture current final inputs;
   run full Backend lib, API service_semantics, Pi extension serialization, strict
   API/Pi/Backend lib+tests Clippy, ten-path read-only rustfmt and whitespace gates
   directly and serially with locked/offline/j1 and test-threads=1.
5. Compare every original and prior additive test body/assertion, protected source,
   dependencies, modes and raw/text/cached staging. Retain actual exits and count
   overlapping subsets once. Validate the complete ten-key delivery and its
   unsupported-key negative control before the parent requests independent review.

Use CARGO_TARGET_DIR=/tmp/mpi-check/target and stable TMPDIR/TMP/TEMP under
/tmp/mpi-check/snapshot-appearance-themePreset-activeWorkspace-navigator/workspace-host-binding-rework-http2-tmp.
The source lease and all open production UI/native/whole-task gates remain unchanged.

## Recorded independent headless host acceptance

Fresh `check-http2-recovered-host-lifecycle.json` parses as PASS with findings[].
Independent full Backend401/API18/Pi1, strict API/Pi/Backend lib+tests Clippy,
ten-path read-only rustfmt, whitespace diagnostics and preservation pass on stable
503 recorded inputs/modes. Count 420 distinct tests; focused and historical suites
overlap and add nothing. See [the evidence record](./research/workspace-host-binding-contract.md#independent-http2-recovery-acceptance)
and [the executable contract](../../spec/backend/workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass).

The numbered HTTP/2 repair steps above have writer and fresh independent receipts
for this bounded seam. Preserve predecessor407/REWORK, behavioral-red0/4 exit101,
repair-1 4/0 exit0, both scaffold compile failures, controls-1 11/1 exit101 and all
older infrastructure/test/raw comparison failures as separate chronology.
This docs-only stage follows explicit parsed PASS, validates links/manifests,
source bytes/modes, exact raw/text/cached staging, whitespace and report own keys
with Node, and runs no Cargo or source/tests formatter.

Before further implementation, assign the typed controller/subscription lease,
then composer callbacks, then one shell/close/workspace integration owner. Keep
the existing production-action/TestPlatform assertion inventories and freeze
shared signatures first. No B2-L3/B3/B4/B5 or AC-B checkbox closes. UI521/18,
whole-workspace fmt1 and native/installed-SDK/Pi/provider/remote gates remain open;
no staging, commit or archive follows from this scoped PASS.

## Typed observer/discovery component validation

Preserve the failed HTTP/2 component/workflow and missing-report result. Resume
from the stable reads and 521-input before capture outside checkout. Implement
only the five frozen controller paths after this planning append. Add controls
using actual EventHub and RequestQueue for atomic bootstrap, held original
discovery across overflow/Busy, exact scope/cursor refusal, closure without
release, bounded/fair intake and harmless late wakes. Original test bodies and
the existing registration file prefix remain unchanged.

Run fresh minipi-ui all-target check, the complete controller test filter and
ui_architecture directly and serially with --locked --offline -j1 and test
threads1, /tmp/mpi-check/target and the frozen typed-observer-discovery-tmp root.
Format temporary copies only; apply formatting hunks through apply_patch.
Run five-path read-only rustfmt and whitespace checks, compare recorded source
bytes/modes, original tests, dependencies and raw/text/cached staging. Retain
full logs, exits and nonzero executed counts. Validate exactly the ten supported
delivery keys and reject an injected unsupported key. Strict UI Clippy follows
the real catalog consumer in integration. Stop component work at handoff;
independent PASS precedes documentation and broader acceptance stays open.

## Root policy repair followed by catalog integration

1. Preserve current original bytes/modes/tests/dependencies and exact staging
   outside checkout. Add configured public host openers and retain the raw root
   policy through candidates and publication; forward AppServices configuration.
2. Add isolated actual-host JSONL discovery/configuration/None/transition controls.
   Run full Backend library and strict Backend lib+tests Clippy serially before
   UI catalog integration, preserving all failures and original assertions.
3. Bind startup from genuine host agreement, route admitted discovery to the
   existing membership/restoration consumer, reject stale intake/results and
   refuse checked generation exhaustion. Add append-only production controls.
4. Freeze composed inputs and run UI all-target check, controller/background/
   startup filters, ui_architecture, strict UI lib+tests Clippy, fourteen-path
   read-only rustfmt and tracked/added whitespace. Compare original test prefixes,
   approved literal field, excluded source/modes, dependencies and exact staging.
   Deliver the ten-key supported report with an unsupported-key negative control.

## Producer registration repair revealed by the composed Backend gate

1. Capture the two repair inputs, original tests and exact index outside checkout.
   Keep the full 403/1 failure and unchanged exact 1/0 diagnostic separate.
2. Append deterministic held-ledger controls and retain their red output before
   changing production. Prove pending original ownership, no dispatch while held,
   one effect after unlock, duplicate preservation, original expiry without late
   dispatch, truthful poison/exhaustion and replacement/completion guards.
3. Change only private exact-stop scheduling state and bounded lifecycle intake;
   preserve original deadline, command/release identity and physical accounting.
4. Freeze the final inputs and rerun full Backend library/strict Clippy and all
   required UI gates. Read-only formatting covers sixteen Rust paths. Preserve
   every original prefix/assertion, modes, excluded source and exact staging.
   Independent review must pass before acceptance documentation.

## Frozen host fixture execution

1. Capture original bodies/assertion expressions, bounded headless inputs/modes,
   dependencies, UI fingerprints and raw/text/NUL index/cached bytes outside checkout.
2. Append real-worker feedback showing the old unsequenced capture assumption.
   Preserve its actual behavioral failure or limitation separately from compilation.
3. Add private controlled helpers and migrate exactly the three approved original
   bodies, preserving assertions, session names, recovery branches and deadlines.
   Complete queued poll/start jobs before capture, process genuine release requests,
   run the exact stop once and drain physical/result obligations before retirement.
4. Add held-real-poll Validate/Commit refusal and TimedOut-one-effect versus queued
   deadline-zero-effect controls. Failed operations never retry or revive as success.
5. Freeze final inputs and run full Backend lib, API service_semantics, strict scoped
   Clippy, five-path read-only formatting and tracked/cached/added whitespace serially.
   Compare protected bytes/modes/index/assertions and retain raw logs/exits/names.
6. Deliver the exact ten-key report with unsupported-key negative control and
   noStagedFiles=false. Another original failure requires a specific scope decision.

Evidence belongs under snapshot-completeness-start-PMOgWk/host-fixture-evidence.
The existing failed Backend gates and recovered report remain separate evidence.
No production repair or acceptance documentation is authorized by this plan.

## Frozen editor-text observation execution

1. Read current scope, retained audit, artifacts/manifests, applicable contracts
   and actual source seams. Capture bounded bytes/modes/dependencies, complete
   original test prefixes and raw/text/NUL/cached staging before source edits.
2. Append this plan and the research contract. Add the frozen DTOs, one private
   Backend authority, accepted-route capture, lifecycle reconciliation, explicit
   successful-preparation invalidation and shared projection arguments.
3. Append public-path controls for exact/empty/codec/identical text, unchanged
   transcript revision, query/event/bootstrap/overflow, attachment-pump ordering,
   lifecycle/refusal/preparation/cancel/failed capture/multiple guards, removal/
   reopen/retirement and checked exhaustion with unaffected owners. Compare real
   pending requests, sends/starts and deadlines. Preserve original assertions.
4. Freeze final bytes and confirm sole Cargo ownership of /tmp/mpi-check/target.
   Run full Backend lib, API service_semantics, Pi protocol:: lib and the missing
   pure domain_projection integration controls; zero-test filters fail evidence.
   Run strict API/Pi/Backend lib+tests Clippy, seven-path read-only rustfmt edition
   2024/skip_children=true and scoped tracked/cached/added whitespace.
5. Compare final source/dependencies/modes/index and original prefixes. Retain
   complete logs/exits/test names/scripts under Dv4yEy/editor-text-evidence/writer.
   Validate exactly ten report keys and reject injected preserveStagedIndex.
   Deliver writer evidence without an independent or whole-task acceptance claim.

Cargo is direct, serial, --locked --offline -j1 with --test-threads=1. TMPDIR,
TMP and TEMP use /tmp/mpi-check/snapshot-appearance-themePreset-activeWorkspace-navigator/editor-text-observation-tmp.
Two unrelated checkout-target builds may remain under the parent's ownership
clarification; leave them untouched. Protected dependencies/staging drift pauses
affected gates. No Python, live formatter, UI/native/SDK/provider/network work,
stage/unstage/restore/commit/merge/push/archive or generic passing retries.

## Exact-stop fixture follow-up gates

1. Read the explicit eighth-path expansion; preserve current153 bounded input
   bytes/modes, original host body/assertions and raw/text/NUL/cached index.
   Retain both426/1 full failures and the new settings ordering repair separately.
2. Migrate only the named exact-stop host body using unchanged controlled helpers.
   Return actual start/poll jobs before capture; run registered exact-stop work
   in an owned thread and prove entry/Pending while held. Drop the real sender,
   join and claim its result. Preserve all original assertion expressions in
   order, loops, ownership/progress/requests and two-second host deadlines.
3. Run the exact migrated test and retained held-poll Commit-Busy/queued-stop
   deadline controls on real workers. Diagnose any failure before repair; no
   unchanged full retry, general Busy retry or another original body migration.
4. Freeze final composed inputs and run one full Backend gate, affected strict
   API/Pi/Backend lib+tests Clippy, eight-path read-only formatting and scoped
   whitespace. Compare source/dependencies/modes/index; reverse only the named
   host migration and approved API field for original-prefix/assertion receipts.
5. Deliver the supported ten-key writer report with actual input mappings,
   retained failure provenance, noStagedFiles=false and unsupported-key rejection.
   Independent reviewer reads the explicit expansion before applying old lease
   wording. PASS-only acceptance documentation and broader gates remain pending.

## Ordered editor retirement repair controls

1. Preserve predecessor REWORK, all failed/green receipts and current154 bounded
   inputs/modes with raw/text/NUL/cached index. Confirm assigned target ownership.
2. Append actual held-admission and panic-poison controls using unchanged
   test_with_admission_held and real queued runtime batches. Freeze red inputs
   while editor_text.rs remains byte-identical; retain actual assertion failures
   separately from any compilation failure. Preserve these assertions afterward.
3. Add only RuntimeService::retirement_started returning self.retiring. Correct
   editor allocation with a held active admission guard, and reconcile known
   retirement separately from unavailable admission without losing active text.
4. Run focused repaired controls, freeze final inputs and run fresh serial full
   Backend/API/Pi protocol/domain tests, strict scoped Clippy, nine-path read-only
   rustfmt and whitespace. Compare final inputs/modes, protected bodies and index.
5. Retain new receipts under MiCR9O/editor-text-retirement-repair/writer. Deliver
   the exact ten-key report, noStagedFiles=false, with unsupported-key rejection.
   Independent review and PASS-only documentation remain the parent's steps.

## Borrowed transcript read execution

1. Preserve the captured writer originals, assertions, modes and index. Retain
   both the interrupted baseline and its authorized durable rerun receipts.
2. Introduce the borrowed reader in resource/read.rs and the resource facade;
   adapt presentation and exactly two production callers within the seven paths.
3. Append typed-read controls using genuine public Backend snapshots, legacy
   borrowing, unchanged production projection and stock Root interactions.
   Keep original bodies/assertions unchanged. Bound and release fake work;
   record internally detached producer join/retirement as UNVERIFIED.
4. Run serial locked/offline UI panel and controller filters, ui_architecture,
   all-target check and strict lib/tests Clippy using the assigned target/tmp.
   Compare all original panel outcomes with the four-failure baseline exception.
5. Run read-only seven-path formatting and scoped whitespace checks; compare
   final inputs/modes and exact staging. Validate the ten-key delivery schema
   and rejection of unsupported preserveStagedIndex. Keep review/task gates open.

## Bounded Copy diagnostic and additive tab execution

1. Capture actual entry bodies, ordered assertion locations, bytes/modes and
   raw/text/NUL/cached index externally before edits. Inventory process policy
   and assigned target ownership; leave unrelated processes alone.
2. Instrument only the original Copy callback/selection write and final original
   pointer sequence. Execute its exact command once with locked/offline/j1,
   test-threads1 and nocapture. Preserve raw logs, inputs, patch, PID/deadline
   and actual outcome. A pass alone supplies no cause or repair authorization.
3. Remove only owned observation hunks and compare entry Markdown bytes/modes.
   Append the painted-tab fixture and the approved cfg(test) injected AppView
   constructor. Preserve all existing source and assertion bodies.
4. Run the exact new tab control, four existing typed_read controls once,
   UI all-target check and strict lib/tests Clippy serially on composed inputs.
   Changed new-fixture inputs may justify focused reruns; preserve failures.
5. Run scoped read-only rustfmt edition2024/skip_children=true and tracked,
   cached and added whitespace. Compare protected inputs/index and reconstruct
   app.rs by subtracting only the constructor. Validate the ten report own keys
   and injected preserveStagedIndex rejection, with noStagedFiles=false.

Evidence belongs under snapshot-completeness-start-8rvxQq/
transcript-read-copy-and-tabs/writer. No full panel/controller/architecture replay,
production behavior repair or acceptance documentation is assigned. Independent
review and all broader gates remain open.

## Recorded committed borrowed-reader acceptance

The parent parsed the actual four-key independent PASS/findings[] and accepted
only current borrowed-reader compatibility. Panel309/controller119/architecture12
are440 distinct passes from five serial Cargo gates, each exit0; UI check and
strict Clippy are the other two gates. Fresh ten-path read-only formatting and
tracked/cached whitespace pass at their recorded scopes. Follow
[the accepted record](./research/transcript-read-contract.md#independent-committed-reader-acceptance)
and [the executable UI contract](../../spec/backend/ui-module-guidelines.md#accepted-borrowed-transcript-reader).
Earlier writer plans and pending statements retain their historical inputs.

This documentation stage leases exactly eight existing documents: design.md,
implement.md, research/transcript-read-contract.md, implement.jsonl, check.jsonl
and the matching backend UI-module, quality and index sections. Preserve complete
entry prefixes and unrelated concurrent prose. Node/read-only Git validation uses
the existing normalized45245-record/44728-file inventory, actual report/gate logs,
local links/anchors/manifests, bytes/disk modes, whitespace and exact raw/text/NUL/
cached index. Evidence is retained externally under
`snapshot-completeness-start-8rvxQq/transcript-read-acceptance-docs`.

Current HEAD is `9b1f70b88fdaddb653b6356a3318198740feecfc`, parent `472d33565dea78274d2b98a61bf62c74c76a27cd`,
branch `refactor/backend-capabilities`, with empty staging/noStagedFiles=true.
Old89 staged paths/noStagedFiles=false are historical. The complete LAST report
uses exactly ten supported keys with executed Node/read-only Git commands and
an injected unsupported preserveStagedIndex rejection. That name is a launch
policy, never an output key; the independent four-key verdict remains separate.

No Cargo/formatter replay, source/test/dependency/mode/index edits, staging,
restoration, commit, push or archive belongs to this stage. All task status/ACs,
full typed owning integration and native gates remain open. Further implementation
requires its own concrete source lease; no automatic next stage follows.

The final raw-index equality check failed and remains failed. A separate
supervisor-approved conditional follow-up proves the raw57415380-to085a2362
transition changes only one entry's ctime/mtime stat-cache fields and checksum:
version2/count499, path bytes/mode/OID/stage/all flags/extended flags/padding/TREE
extension remain identical and both checksums verify. HEAD/parent/branch/text/NUL/
cached remain equal with empty staging/noStagedFiles=true; raw equality is false.
Keep original entry and both raw files without restoration or actor attribution.
Follow [the exact exception record](./research/transcript-read-contract.md#documentation-stage-raw-index-exception)
and external index-proof/original-policy-final/amended-final receipts. Parent
review remains required; this exception grants no source or next-stage authority.

## Runtime dependency composition execution plan

Use the frozen eleven-path source lease and three planning records. Capture
immutable source, assertions, dependencies, context, modes and raw/text/NUL/cached
index externally before Rust edits. Add the lazy RuntimeDependencies policy and
complete private adapter delegate; forward that policy through initial Host,
prepared candidate, recovery, AppServices and asynchronous AppView startup.
Preserve the controlled compose_with fixtures and all original assertions.

Add production-route controls in the three dedicated test modules. Run each
named full suite once on final bytes: minipi-backend --lib, minipi-api
--test service_semantics, minipi-ui --lib, minipi-ui --test ui_architecture.
Use --locked --offline -j1 and --test-threads=1, the sole /tmp/mpi-check/target,
and the frozen stable temporary root. Inspect target ownership before admission.
Then run strict API/Pi/Backend/UI lib+tests Clippy, eleven-path read-only rustfmt
edition2024 skip_children=true, scoped whitespace and original/index preservation.
Retain raw failures and actual exits; do not execute blanket all-target tests.

Before the UI library gate, verify the unchanged fake_pi_for_commands helper
and both tempfile callers against the immutable capture. Its execution is
authorized only by the parent runtime-dependencies-composition-python-fixture-
adjudication.md authority beside the frozen external scope. Record actual test
outcomes in delivery evidence. This plan carries no acceptance claim.

Writer execution receipts are retained externally under
runtime-dependencies-composition/writer with distinct http2-* stems. The complete
named final suites report Backend436, API20, UI646 and architecture12 passes;
strict four-package lib/tests Clippy and the eleven-path read-only rustfmt check
exit0. These are writer observations pending independent review.

The unchanged full UI gate had two tool interruptions at60 and180 seconds,
without terminal exit receipts. Keep their partial119/578 passing identities
separate. The parent-authorized600-second attempt completed in225.28 seconds
with646 passes and exit0. Tool-timeout authorities:
/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/runtime-dependencies-composition-ui-tool-timeout-adjudication.md
and
/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/runtime-dependencies-composition-ui-600-second-tool-adjudication.md.
They change invocation timeouts only. Original Rust deadlines and test bodies
remain unchanged. Both adjudicated fake_pi_for_commands callers executed and
passed in the complete Rust UI gate; their helper/caller bytes and tempfile roots
were verified against the immutable capture before admission.

Final gate input comparisons report drift[]; all6460 captured originals retain
their hashes/modes. Reverse removal of the sole lazy field reconstructs the
entire binding test file and original124-line helper. Existing AppServices test
bodies and exact raw/text/NUL/cached index remain equal. Acceptance documentation
still awaits the parent's independent review process.

## Recorded independent composition acceptance

The independent checker PASS and parent-consumed receipt now support the bounded
[runtime dependency composition contract](../../spec/backend/runtime-dependency-composition-contract.md).
The [research acceptance record](./research/runtime-dependencies-composition-contract.md#independent-bounded-composition-acceptance)
preserves exact report identity, original gate accounting, seven additive
controls, single-field reconstruction, and retained failure provenance.
Documentation reuses Backend436/API20/UI646/architecture12 (1,114 distinct cases)
and the original exit0 Clippy, eleven-path read-only rustfmt, and whitespace
receipts. No tests or Python/native/SDK/provider execution run in this stage.
The asynchronous production startup route is covered; typed owning activation,
detached physical-worker joining, B2-L/L3/B3/B4/B5 and whole-task acceptance stay
open. Parent consumption of this documentation writer's actual report remains
required; this record does not advance task status.

## Frozen settled-idle execution

1. Read the frozen authority, prerequisite receipt, manifests/artifacts, applicable
   complete contracts and actual owner/helper bodies. Retain the untouched external
   capture at runtime-settled-idle/writer, including full modes, original assertions,
   dirty patch and exact raw/text/NUL/cached index. Apply Humanizer to prose.
2. Add dedicated public Backend/Host fixtures only. Freeze predecessor production
   fingerprints and run a genuine five-second Host behavioral red; compilation
   failures remain separate. Use isolated stores, injected policy, bounded channels
   and unwind gate release with genuine Host-owned worker shutdown/join.
3. Implement the four frozen private helper signatures in the six leased Rust
   paths. Capture actual accepted/applied events in order, preserve pump processing
   order/count, and run maintenance after run_once. Reconcile semantic owners under
   actual active admission before exact generation/capacity/stop admission.
4. Exercise quiet attachment, routing/boundary/reset/multiple sessions, semantic
   guards and real operations, preparations/cancel, capacity, contention/poison,
   retirement, late work, exact drain/failure/replacement/deadline and no replay.
   Keep the private clock isolated from every request and lifecycle deadline.
5. Freeze final bytes and inspect Cargo owner/descendants. Run direct serial full
   Backend lib, API service_semantics and strict API/Pi/Backend lib+tests Clippy with
   locked/offline/j1 and test-threads1. Use /tmp/mpi-check/target and the approved
   settled-idle-tmp root; retain complete raw logs, argv/cwd/env/exits/counts.
6. Check six-path read-only edition2024/skip_children rustfmt, tracked/added
   whitespace, original-prefix/full-mode/input/index preservation and exact ten-key
   writer schema with unsupported-key rejection. Deliver one canonical saved and
   structured result. Independent review remains the next stage.

## Settled-idle writer execution

The frozen-production public Host red compiled and failed at the actual stop-entry
channel after accepted quiet AgentSettled: exit101, 0 passed/1 failed, 6.96s.
The source fingerprints and complete scaffold copies remain in the external
runtime-settled-idle/writer/behavioral-red-inputs.json and red-scaffold directory.
Compilation failures and fixture setup failures remain separate from this red.

The final serial Backend library run passed 455 cases in 41.51s; API
service_semantics passed 20 cases. These are 475 distinct writer cases, including
17 new Backend controls and two new threaded Host controls. Focused runs are
subsets and add no distinct cases. Strict API/Pi/Backend lib+tests Clippy with
-D warnings and the six-path read-only edition2024/skip_children rustfmt passed.
The external receipts retain actual argv, cwd, environment, source/full-mode
fingerprints, raw streams, exit status and elapsed time.

The Host controls preserve nonempty history through held exact stop/drain and
exercise real Prepare/Cancel followed by public None rebind, captured raw root,
draft Arc, injected policy and genuine Host-owned worker shutdown/join. Busy
retries apply only to public requests rejected before admission; accepted handles
remain the original handles. The Starting attachment expectation and supplemental
service-owner quiet control follow the actual resource contract.

Retained failures include the initial Host admission fixture, capacity/startup
fixture bounds, catalog fixtures that mistook attached Refresh for offline catalog
work, the unsupported new Idle attachment assertion, and two apply_patch operation
failures during formatting. The first failed transfer formatted only the three
new leased Rust files; existing destinations returned EEXIST. Same-tool ordinary
updates completed formatting after the preservation check. No original test or
helper was migrated. Independent review and parent consumption remain pending.

## Settled-idle guard coverage repair execution

The new freeze and parent REWORK receipt govern SI-1 and SI-2. Before edits, the
writer captured all 6,483 current inputs/full modes, both predecessor additive
test modules, exact writable prefixes and raw/text/NUL/cached index. It also
captured 6,948 predecessor evidence files without overwriting them. The parent
approved only one extra source edit: an individually cfg(test), borrowed service
receipt accessor consumed by the new held-history control.

SI-1 issues public attached Settings Refresh and holds its real get_entries reply.
Actual receipt kind/cursor/context/deadline remain equal through repeated due
maintenance and bounded waiting beyond both original real 30-second deadlines.
The original public handles, lease, resource address and nonempty history remain
owned. The original late response correlates once and preserves its raw history
effect. Quiet completion cannot rearm; a new actual AgentSettled restores the
4999ms/5000ms grace boundary. No settings or transport time is injected.

Separate SI-2 controls report NotRunning and Stopping through the adapter status
method. Both reach due admission with retained authority/history and no idle
reservation, original stop owner or dispatch. Restoring eligible status schedules
at that same due instant without another settlement, replacement or lifecycle flag.
The existing exact stop/drain owner decides the eventual detach.

Fresh full Backend458/API20 establish 478 distinct writer cases; the three new
focused cases overlap that total. The stable focused run passed 3/0 in 30.16s;
full Backend passed 458/0 in 71.98s. Strict API/Pi/Backend lib+tests Clippy and
six-path read-only rustfmt passed. The first formatting check remains a retained
exit1; ordinary apply_patch updates affected only newly appended code. Complete
receipts live under runtime-settled-idle-coverage-repair/writer outside checkout.
Predecessor REWORK/475 and every original failure remain separate evidence.
