# Planning and execution record

[Plan](README.md) · [Design](design.md) · [Gates](implement.md)

## 2026-11-15 — Planning only

### Confirmed decisions

- User requested file-tree toolbar/context actions, session-tab management and
  workspace naming/state/grouping/host metadata, and asked to start planning.
- Q1 was replaced: project registration creates no workspace; a client draft
  composer selects project and agent, and creates workspace/session only on Send.
- Q2–Q8 were accepted: deterministic first-text naming; errors dominate while
  concurrent work remains visible; exposed Files controls; resource Copy/Paste;
  move-existing-tab Split; shared rename dialog; host metadata preparation only.
- Q9–Q19 were accepted: durable per-window draft; retain partial provisioning;
  capability-qualified Terminal first input; all-member activity; two grouping
  modes; one-shot 32-visible-character base title; file create/open targeting;
  no-overwrite copy; safe-close-before-rename; persistent session names/aliases;
  equivalent non-right-click command paths and single-line Files overflow.

### Investigation performed

Read project/design/UI/workspace/session contracts and owner documentation;
read-only workers traced creation, persistence, session/terminal evidence,
menus, file authority and related active plans. Source, not historical migration
claims, determined the baseline. In particular, Add project currently creates
an empty workspace through the client flow even though daemon registration does
not require one; this linkage must be removed.

Repository inspection found substantial pre-existing tracked/untracked work,
including client NSH, composer, terminal, theme, protocol and active-plan files.
It is not owned by this task. No business source, Cargo manifest, lockfile or
existing runtime behavior was changed by this planning work.

### Artifacts and verification scope

Added this plan directory and one active-plan index entry.

Executed documentation checks:

- Four new Markdown files: 36 local links and 58 referenced source/path entries
  resolve; final newlines, trailing whitespace and control-character checks pass
  (Python check, exit 0).
- Active-plan index: `git diff --check -- docs/plans/README.md` exits 0.
- Scoped status shows the modified plan index and new plan directory. Existing
  unrelated working-tree changes remain outside this delivery.

No Cargo build, unit/integration/provider test or native UI acceptance is claimed:
this delivery is a proposal, not an implemented feature. Every stage G0–G6 is
still open in implement.md.

### Multi-subagent scheduling requested

Added B0–B6 concurrent batches to implement.md and linked the schedule from the
plan entrypoint. The plan separates contract freeze, independent service paths,
feature surfaces, single-writer integration, fresh review/validation and repairs.
It reserves shared schema/facade ownership, limits implementation fanout to three
isolated writers, and requires an authorized reproducible baseline before writable
worktrees because the current checkout contains unrelated changes.

Scheduling-update validation: four Markdown files, 37 local links, one in-plan
fragment link and 58 source/path references pass; final newline, whitespace and
control-character checks pass (Python, exit 0). The active-plan index whitespace
check also exits 0.

No subagent was launched and no business implementation was started by this
scheduling update. Implementation and native acceptance gates remain open.

## 2026-11-15 — P0 naming/persistence foundation

### Baseline and ownership

The user authorized continued implementation in an independent worktree.
Execution uses `/Users/texas/Workspace/minipi-ui-workspace-foundation`, branch
`work/workspace-session-files-foundation`, created from clean commit
`159cba04b8e6491735a3ef0a0970bec19e97404f`. Other worktrees were not reused or
modified; their subsequently observed unrelated changes remain outside this
slice. No automatic commit, staging, merge, reset or cleanup was performed.
Read-only workers inspected creation, terminal evidence, Files authority and the
naming implementation. No writable implementation subagent was launched.

### Implemented subset

- Domain naming provenance (`Placeholder`, `FirstUserText`, `User`,
  `LegacyPreserved`), naming revision and automatic-name settlement metadata.
- Required backend-owned naming map in `BackendStateV2`. Both real backend
  readers use a strict shared version decoder. Valid v1 files upgrade in memory
  without rewriting; old names are legacy-preserved and settled. A subsequent
  backend mutation writes v2 atomically at the existing `backend-state-v1.json`
  path, with no parallel stale-authority sidecar. Unknown/missing/mixed/future or
  invalid input fails closed; client, activation, legacy and draft paths stay put.
- Name-only revision-fenced store/registry rename. It rereads durable authority,
  preserves concurrent membership/epochs/agent owners/native bindings, settles
  explicit user intent even for unchanged text and rejects stale fences without
  writing. Delete/recreate cannot reuse the old naming fence. Full-definition
  updates now reject changed names with `NameMutationRequiresCas`.
- Legacy, remote-validation, removal-authority and adopted-host projections carry
  conservative naming metadata. Existing rename/ABA authority tests use the new
  seam instead of full-definition name replacement.
- Thirteen additional store regressions cover strict version compatibility,
  nonempty agent/native-binding preservation, invalid/colliding names, stale and
  delete/recreate fences, same-name settlement, real on-disk lazy upgrade/restart,
  independent adapters, simultaneous CAS and client-only writes over v1 input.
  Owner READMEs and affected current contracts describe this scope.

### Executed validation

- Affected package `cargo ck`/`cargo ckt` checks passed for store, host and service;
  domain `cargo ck` passed. Final store nextest: **252 passed**, no skips.
- Combined host/service nextest initially returned **620 passed, 1 failed** out
  of 621. The host test
  `backend_host::owner::tests::unselected_registration_and_scoped_retirement_preserve_shared_authority_and_other_scope`
  failed at `crates/host/src/backend_host/owner/tests.rs:421` with
  `Busy: "registry ownership is contended"`. Five isolated reruns passed.
  Source comparison found the same pre-existing acquisition/snapshot-lock race
  at the baseline; no unrelated concurrency patch was made. The later full
  workspace test run passed this test and both packages in full.
- `cargo fmt --all -- --check` passed. Only changed Rust files were formatted.
- `cargo check --workspace --all-targets --locked --offline` passed.
- `python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1`
  passed: **2,977 passed, 0 failed, 11 ignored**, across 58 test binaries. This
  does not include doctests or ignored/native/provider scenarios. Two test-only
  fixtures were subsequently strengthened with nonempty native bindings; the
  final 252-test store run passed after that change.
- Full workspace `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings`
  was blocked by three existing `collapsible_if` diagnostics in unchanged files:
  `crates/ui-message/src/presentation.rs:268`,
  `crates/ui-message/src/presentation.rs:269` and
  `crates/ui-message/src/view/header.rs:52`. These files match this worktree's
  baseline. Scoped clippy for domain/store/host/service with the same flags
  passed; the existing `nix v0.28.0` future-incompatibility warning remains.
- `git diff --check` passed. New Markdown local links resolved. A whole-file
  link scan also found the pre-existing missing `navigation.rs` target in
  `crates/domain/README.md`; it was not introduced or repaired by this slice.
- Read-only correctness review found no actionable defect in this slice. Its
  conclusions are static review, not native or cross-process-locking evidence.

Full logs are local temporary artifacts under
`/tmp/octarium-foundation-{store-tests,host-service-tests,workspace-check,workspace-clippy,workspace-tests,scoped-clippy}.log`;
the commands and results above are the durable record, not a dependency on those
logs remaining present.

### Still open

This is a **partial P0**, not G0 completion. Draft/provisioning operation custody,
external first-input acceptance, automatic title generation, naming wire/daemon/UI
commands, terminal membership/aliases, aggregate activity/host projections and
Files mutation contracts are not implemented here. Session tabs, Files and the
new-workspace interface remain unchanged. G0–G6 remain open; no real-agent,
real-filesystem feature acceptance or native UI acceptance is claimed. Next work
must freeze the remaining P0 typed operation/receipt contracts before P1/P2/P5
feature integration; do not treat the storage CAS as a mounted rename feature.

## 2026-11-15 — Public naming route and local pre-workspace draft custody

This supersedes the preceding checkpoint's pending **wire/daemon naming** and
**local draft storage** items only. It does not close G0–G6 or claim UI delivery.

### Main synchronization

The independent worktree remains
`/Users/texas/Workspace/minipi-ui-workspace-foundation`, branch
`work/workspace-session-files-foundation`. It was safely fast-forwarded from
`159cba04b8e6491735a3ef0a0970bec19e97404f` to main's
`f7f5821da9c672dcd0fef0a1cb85e606c6b095b6`, preserving all local work. The two
known overlapping files were backed up and reapplied after the fast-forward;
other modified/untracked bytes were verified unchanged. No stash, reset, commit,
staging or main-worktree edits were performed. A later checkpoint still reports
`HEAD...main` as `0 0`; future slices must continue checking for new main work.

Main's schema 12 added agent-neutral notices while this work independently used
12 for naming. The integrated naming schema is therefore **13/13**, retaining
schema-12 notices and schema-11 report timestamps rather than reusing an
incompatible version number.

### Implemented subset

- Registry snapshots atomically expose required, exact workspace naming fences.
  `RenameWorkspace` carries a full workspace key and observed naming revision;
  its narrow durable receipt carries the committed name/fence and independent
  global revision. Service admission/execution/queue scope and retirement checks
  remain intact. Daemon preselection checks the backend before stripping the
  local ID, without composing an unopened workspace runtime.
- Wire conversion refuses absent/foreign/duplicate naming maps, invalid settlement
  metadata and non-user/unsettled/zero or inconsistent rename receipts. A durable
  commit remains successful if event publication later fails: close the failed
  stream while retaining the exact original outcome instead of reporting an
  apparent mutation failure or exposing a fresh stale bootstrap.
- The separate client-local `WorkspaceDraftPersistence`/`WorkspaceDraftStore`
  retains logical-window/draft/original-operation identities, exact selection,
  mixed attachment order/duplicates and a revision-fenced immutable first-Send
  original. Later edits preserve that original; double Send cannot replace it.
  The bounded asynchronous worker retains admitted IO independently of its
  observers and validates size limits before queue admission.
- Draft documents fail closed on corrupt/future/foreign input and absent intent
  fields. Private directory/process-lock primitives are shared with session
  drafts without merging formats. Dedicated Unix roots require current-user
  ownership and private permissions; private atomic files use mode 0600. No
  ancestor chmod is performed. Tests cover pre-write and uncertain post-write
  failures, reload, observer drop, bounded admission and actual process locking.

### Validation and limits

- API/store/wire/service/daemon package checks and affected test checks passed.
- Public naming cross-layer nextest passed **923/923** before the draft addition.
- After draft repairs, `cargo nextest run -p octarium-store --lib` passed
  **266/266**; strict all-target/all-feature locked/offline clippy for API/store
  passed. The focused draft regression covers **24** session/workspace draft
  tests within that full store run.
- The combined domain/API/store/wire/service/daemon nextest rerun passed
  **937/937**, zero skipped. Its first run hit the existing timing-sensitive
  `persistence::tests::coordinator::coordinator_coalesces_and_writes_only_on_its_worker`
  (completion poll returned `None`); the isolated rerun and complete rerun passed.
  No unrelated coordinator code/test change was made.
- Earlier full-workspace validation above predates these additions; it is not
  evidence for the latest state. Compilation/headless tests are not native UI or
  external agent acceptance. Temporary logs are under
  `/tmp/octarium-{public-naming-regression,workspace-draft-store,draft-route-regression-rerun}.log`;
  the recorded commands/results do not depend on those files remaining present.

### Still open at this checkpoint

The shell does not yet restore a stable logical-window draft identity or mount a
new-workspace composer. Backend provisioning, idempotent resource correlation,
real Session/Terminal first-input acceptance and recovery remain unimplemented.
No automatic-name producer, aggregate membership/status/host projection, shared
rename dialog, tab menu or Files feature integration is claimed. Files authority,
mutation receipts and the retained-editor preflight barrier remain prerequisites
for safe create/rename/copy UI. All G0–G6 gates remain open.

## 2026-11-15 — Files presentation and client preference integration

This checkpoint adds the bounded P5 presentation subset only. It does not close
P0/P5 or G0–G6, and does not supersede the remaining work listed above.

### Implemented subset

- Files sorts cached siblings by Name, final-extension Type or Modified, with
  directories first in either direction, unknown modification times last and
  deterministic name/path ties. Modified-only changes invalidate a Modified
  projection. Hiding dot-prefixed rows preserves keys, expansion, cache and watch
  state; it does not close editors or mutate filesystem authority.
- The explicit toolbar is one horizontal scroll region: sort field, direction,
  Refresh, Show hidden, New file, New folder. Sort items use icon-and-label radio
  semantics; all usable controls retain keyboard and composition guards. Creation
  is visibly unavailable until safe daemon mutation contracts exist. Root refresh
  reloads expanded directories; a collapsed root invalidates lazily, fences an old
  read and waits for expansion without opening the root.
- Additive `ClientStateV4::file_tree` preferences use the existing sole client
  coordinator. The first tree waits for validated hydration, not a temporary
  default. Narrow patches preserve appearance, fonts, syntax and workspace state;
  invalid input is refused unchanged. Ordinary session/editor access is not gated.
- Preference admission happens before the absolute desired choice reaches the
  actor's coalescing slot, avoiding partial admission between two bounded queues.
  Rapid deltas compose against the preference owner's latest admitted value.
  Refusal changes neither value; admission is not durable acknowledgement.
  Bootstrap/write diagnostics stay independent from directory and admission
  errors and feed the existing window notification policy after hydration too.
- Fresh read-only source review found no remaining concrete blockers in this
  bounded subset. Earlier findings (silent backend identity failure, hidden
  post-hydration write failure, collapsed-root refresh refusal) were repaired and
  regression-tested. Four old client JSON fixtures now include the required empty
  workspace naming map without relaxing production wire decoding.

### Validation on the latest source

- Scoped `cargo ck`/`cargo ckt` passed for affected domain/store/settings/files/client
  packages. Combined Files/Settings/store nextest passed **405/405**, zero skipped.
- Client nextest through `python3 scripts/test_client_daemon.py --` passed
  **282/282**, zero skipped. An earlier direct run correctly refused PTY tests
  that require that wrapper; it is not counted as a product failure or success.
- Headless toolbar tests cover light/dark states, typed actions, exact root/scope
  fences and all six controls in order in one scrollable row at **320px**.
  Actor/runtime tests cover blocked reads, rapid changes, full disclosure queues,
  stale incarnations, lazy refresh and preference write failures.
- `cargo fmt --all -- --check`, `git diff --check` and
  `cargo check --workspace --all-targets --locked --offline` passed. Formatting
  changed only already-modified/new files, not unrelated sources.
- Strict all-target/all-feature locked/offline clippy passed for domain/API/store/
  ui-settings/ui-files. Full workspace clippy remains blocked by three existing
  `collapsible_if` diagnostics in unchanged `crates/ui-message/src/presentation.rs`
  and `crates/ui-message/src/view/header.rs`; no unrelated lint fixes were made.
- Full prescribed validation
  `python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1`
  passed **3055 tests**, **0 failed**, **11 ignored**, across **58 test binaries**.
  Temporary logs use `/tmp/octarium-files-{combined,client-wrapped,workspace-check,workspace-clippy,workspace-tests,scoped-clippy}.log`;
  these recorded results do not depend on the logs remaining present.
- Independent worktree HEAD/main remain
  `f7f5821da9c672dcd0fef0a1cb85e606c6b095b6` (`0 0` distance). No commit, staging,
  stash, reset, main-worktree write or writable subagent launch occurred.

### Still open

New workspace UI/provisioning/first-input recovery, automatic naming, typed
terminal membership/status/host grouping, shared naming dialogs and tab menus
remain open. Files create/rename/copy/paste and row/root resource menus still
require daemon entry authority, typed receipts and all-editor preflight. The
headless/source evidence above is not real daemon/watch timing, external-agent,
native keyboard/focus/IME/accessibility or crash/exit acceptance. G0–G6 stay open.

## 2026-11-15 — Workspace Rename and captured tab command integration

### Implemented bounded subset

- Workspace Rename now uses an exact sidebar-row capture without activating an
  inactive row, an accessible header entry, and one shared Modern naming dialog.
  The window owns bounded reusable form fields; transient context-menu owners do
  not own input or result custody. Old form callbacks cannot affect a replacement.
- The field uses the project's existing typography, inset/border/focus/shape
  roles, selects all once on opening, preserves native caret/IME editing, and
  distinguishes invalid and duplicate names. Busy input is explicitly readonly,
  not merely press-disabled. Foreground rename and close dialogs arbitrate without
  discarding either original request. Headless light/dark/narrow coverage is not
  real AppKit focus, IME, accessibility or visual acceptance.
- One prepared registry mutation retains its selected authenticated lane and full
  original request identity before execution. Daemon registry mutations now retain
  typed command outcomes. Pending/Unknown may be dismissed and resumed for receipt
  observation without cancellation, replay or retargeting. Only an exact committed
  naming receipt updates the captured workspace, never current selection or membership.
  Hidden completion does not steal focus, nor does dismissal beneath a close dialog.
- Tab context menus and the active header share an exact-target command inventory.
  Opening pointer/keyboard menus does not activate an inactive tab. Close captures
  that resource; four-direction Split reuses the existing move transaction and
  preserves the original session host or terminal binding, without creating/copying.
  Availability reacts to captured authority/incarnation, placements, selection,
  topology and minimum geometry without recapture. IME revokes an already-open
  menu; terminal Start/Reconnect rechecks live eligibility before navigation.
- Session Rename and persistent verified terminal aliases remain unavailable;
  an admitted native intent is not a completed rename receipt. Files mutations,
  new-workspace/provisioning/first-input, automatic naming, all-member aggregation
  and grouping remain open. No G0–G6 closure or full P4 completion is claimed.

### Validation and review

- Scoped client checks/test compilation, workspace all-target locked/offline check,
  full formatting and `git diff --check` passed. Formatting touched only already
  modified/new files. Captured tab/drag tests passed **42/42**; original-request,
  runtime rename, mounted form/recovery/header/arbitration and daemon receipt tests
  are included in the full result below.
- Fresh independent read-only reviews found and then verified repairs for form
  lifetime, IME editability, non-dismissible Unknown, modal/focus handoff, context
  revocation, reactive split availability and terminal eligibility. The final
  bounded-source review reported no concrete remaining blockers; native acceptance
  is explicitly separate.
- Strict client/daemon all-target/all-feature locked/offline **`--no-deps`** clippy
  passed without lint allowances. Full workspace strict clippy still fails on
  three pre-existing `collapsible_if` diagnostics in unchanged
  `crates/ui-message/src/presentation.rs` and `crates/ui-message/src/view/header.rs`.
- First full prescribed workspace test run failed at
  `crates/service/src/instrumentation_tests.rs:775` in
  `diagnosis_snapshots_are_per_owner_coalesced_and_expired_changes_are_not_replayed`:
  `snapshots.len()` was **1**, expected **2**. The unchanged test passed **5/5**
  isolated stress iterations. Source review found that best-effort diagnostic
  emission permits queue/control-lock loss and marks a generation attempted before
  delivery; the test assumes lossless persistence. This is a plausible mechanism,
  not proof of which stage dropped this run. No unrelated logging/test policy changed.
- A fresh complete prescribed rerun passed **3088 tests**, **0 failed**, **11 ignored**,
  across **58 binaries**, including **313 client tests**. Command:
  `python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1`.
  Temporary logs: `/tmp/octarium-rename-tabs-{workspace-check,workspace-clippy,scoped-clippy,workspace-tests,workspace-tests-rerun}.log`
  and `/tmp/octarium-diagnostic-snapshot-repro.log`; evidence above does not require
  those temporary files to remain available.
- Independent worktree `/Users/texas/Workspace/minipi-ui-workspace-foundation`,
  branch `work/workspace-session-files-foundation`, HEAD/main
  `f7f5821da9c672dcd0fef0a1cb85e606c6b095b6`, distance `0 0`. No commit, staging,
  stash/reset, main-worktree write or writable subagent launch occurred.

### Next safe foundation

Files create needs captured daemon root/parent entry identity and live directory
handles, exclusive no-follow effects, durable immutable original operation custody,
matching typed receipts and conservative crash/Unknown recovery. The current
request ledger and path strings alone cannot supply that authority. Keep new-file/
folder controls unavailable until those contracts and their real effect path exist.

## 2026-11-16 — Exclusive regular-file create foundation and typed custody

### Implemented boundary

- Store now owns a private durable original-operation journal and non-cloneable
  live root/parent directory capture. Immutable intent is durable before the
  effect-lifetime lease begins. Exclusive regular-file creation uses the captured
  handle, revalidates authority and syncs file/parent before Completed. Duplicate
  or recovered originals are query-only; abandoned execution and uncertain writes
  remain Unknown. Serialized object identity is not a live execution grant.
- Daemon owns expiring connection/workspace-generation grants. It checks the full
  immutable intent before consuming one, fences workspace release through effect
  and receipt, invalidates earlier release proofs, and never holds the workspace
  owner mutex over filesystem IO. Its private journal namespace is backend-wide
  shared-token authority, not per-GUI privacy isolation.
- The additive `files.create.v1` route advertises `files.create_file.v1` on Unix.
  Capture/Execute require the full current daemon service and acquired origin;
  Inspect only needs the original backend/workspace/operation key. Strict DTOs
  retain decimal-string u128 epochs and all actual receipt phases. Schema/min
  stay 13/13. Directory intent is durably Unsupported until an exact-created-
  identity publication path exists; it does not pretend mkdir success.
- The client adapter checks the acquired lane's capability/daemon identity,
  captures that exact lane and reserves the request ID before sending. A
  non-cloneable prepared Execute consumes once without reconnect. Retained
  `FileCreateOriginal` can inspect through another same-backend control lane and
  compares the entire immutable intent. Missing/Busy/Unknown are not success or
  permission to replay. The feature owner must still persist original custody
  before Execute; this adapter does not supply that client persistence itself.

### Validation and limits

- New typed wire tests **5/5**, named daemon-dispatch/store tests **3/3**, and
  authenticated production-lane client tests **5/5** passed. They cover damaged
  scope/evidence, grant origin, request identity before send, no replay after
  reply loss, old-epoch observation, exact intent matching and all receipt phases.
  Independent read-only adapter review found no concrete correctness defect.
- Scoped check/test compilation for wire/daemon/client passed. Strict scoped
  clippy with `--all-targets --all-features --locked --offline --no-deps --
  -D warnings`, workspace formatting and `git diff --check` passed. Formatting
  touched only 20 already-modified/new files named by the formatting check.
- Four-package wrapper nextest initially passed **774/775**: the existing client
  session-close round trip failed with `Busy: registry ownership is contended`.
  Its isolated wrapped rerun passed; the entire wrapped four-package run with
  `-j 1` then passed **775/775**, zero skipped. No unrelated close/locking policy
  was changed and this is not a claim that the timing sensitivity is repaired.
- No client new-file dialog, durable client operation custody, folder publication,
  resource rename/copy/paste or native acceptance is claimed. New file/folder
  buttons remain unavailable; all G0–G6 gates remain open.

### Main integration checkpoint

Source worktree remains `/Users/texas/Workspace/minipi-ui-workspace-foundation`,
branch `work/workspace-session-files-foundation`, HEAD
`f7f5821da9c672dcd0fef0a1cb85e606c6b095b6`. Main advanced to
`0e76c6abc0fc57dc6790767643d4417b94321719` (12 incoming commits), including
occlusion/leveled feedback, tree projection, preference shutdown and terminal
restoration. Eighteen tracked paths overlap. Preserve the source checkout and
capture its full tracked/untracked contents externally before integrating those
changes into a separate main-based candidate. No automatic stash, reset, commit
or main-worktree write is authorized by this checkpoint.

## 2026-11-16 — daemon ownership integration and client custody foundation

Integrated onto main `01b83f1be80c1f655d34b866dc4e217961dc81c7` in
`/Users/texas/Workspace/minipi-ui-workspace-daemon-integration`, branch
`work/workspace-session-files-daemon-integration`. The previous candidate remains
untouched; its complete tracked/untracked backup and merge inputs are retained at
`/tmp/octarium-daemon-integration-20261116-yba8xyfz`. No staging, commit, reset or
main-worktree write was performed. Main and candidate HEAD remain equal.

Preserved main's BackendOwner/profile connection policy, public wire module owners,
protocol-5 transport and grouped store/service/daemon modules. Combined wire schema
is 14/14, retaining main's schema-13 session patches and binary PTY behavior.
Rename originals remain outside BackendOwner and are partitioned by BackendId:
Unknown A cannot overwrite/block B, but reconnecting A cannot bypass its original.
Eight unresolved owners are bounded without eviction. Queued/receiver-drop and
stop-during-preparation regressions prove unsent tickets settle without mutation;
started original executors deliver after worker teardown. Postcommit publication
failure again preserves the committed registry receipt while closing the stale hub.
PTY preparation now uses the existing bounded Busy retry for the pre-effect root
read; it does not retry opening/spawning a terminal.

Implemented the separate client `FileCreateCustodyStore`: one private backend
ledger, 64 originals / 4 MiB, exact immutable submission before dispatch admission,
query-only duplicate/discovery/restart, monotonic retained daemon evidence, and
poisoned permission after uncertain writes. Shared pinned private IO now uses one
safe reserved temporary per locked stem, bounding new crash residue. Unsafe
entries are refused unchanged. Decimal-string epoch persistence covers `u128::MAX`
and lossless legacy integer reads. This is not a serializable live grant. At this
checkpoint the store is not yet connected to the adapter/dialog coordinator;
New file/folder remain unavailable and Directory remains durably Unsupported.

Validation and limitations:

- The wrapped eight-package nextest run passed **1572/1572**, three skipped,
  before the final preparation-stop regression. The latest focused runtime rename
  set then passed **10/10**, including its real handshake barrier red→green test.
- Workspace `check --all-targets --locked --offline` passed after documentation and
  targeted formatting. `git diff --check` passed.
- Full prescribed workspace tests did **not** pass: 44 completed binaries reported
  **2473 passed, 1 failed, 17 ignored** before stopping at the unchanged store test
  `two_real_saves_old_and_unknown_results_never_borrow_newer_operation`, where two
  stale save logs were expected but one was persisted. Isolated stress **10/10**
  and a serial full store rerun **307/307** passed. Source review identifies
  best-effort log queue try-lock rejection as plausible, not proven for that run;
  no logging policy, timeout or assertion was weakened and no full green is claimed.
- Full strict clippy stops on unchanged main's two redundant field names in
  `crates/pi/src/process/supervisor/stdio.rs:296,410`. The scoped six-package
  `--no-deps` run also stops on unchanged
  `crates/service/src/backend/lifecycle/opening/preview.rs:257` explicit auto-deref.
  These are not edited or suppressed by this work.
- Only 28 already-modified/new files were rustfmt-formatted. Full formatting still
  reports clean main's `apps/octarium-client/src/nsh/gpui/native/coverage.rs` and
  `apps/octarium-client/tests/gpui_native_navigation/coverage.rs` (plus the same
  source included by native test targets); unrelated baseline files were preserved.
- Logs are local `/tmp/octarium-daemon-sync-{workspace-check,workspace-clippy,
  workspace-tests,scoped-clippy,store-serial}.log` and
  `/tmp/octarium-save-receipts-repro.log`; the evidence above does not require those
  temporary files to survive. No native input/focus, real-agent acceptance,
  power-loss or full Files mutation acceptance is claimed. G0–G6 remain open.

## 2026-11-17 — Client coordinator, recovery and capture-before-name

Continued on work/workspace-session-files-daemon-integration at
01b83f1be80c1f655d34b866dc4e217961dc81c7, still equal to local main.
No staging, commits, resets or writes to the main worktree were performed.
The preceding storage-only checkpoint remains historical; the following connects
that custody to the client without exposing New file/folder.

- Added the bounded off-UI coordinator: exact immutable submission and durable
  dispatch marker precede one consuming Execute. Acquired workspace ownership
  survives foreground/runtime teardown. Progress separately retains the original,
  last confirmed durable record, unpersisted received observation and error;
  receipt-write failure cannot masquerade as durable completion.
- Runtime admission validates the exact Files scope and acquired observation.
  Navigation/stop compete with final dispatch on one atomic fence; per-form
  withdrawal affects only its own preparation. Unsent receiver destruction is a
  refusal. Preparation failures/panic reclaim capacity without navigation.
- Explicit asynchronous Discover is local and backend-scoped. Inspect captures
  only the original backend, permitting a replacement epoch but never a foreign
  backend. Both are bounded before thread creation and have no Execute path.
  Busy, corruption, Pending, Unknown and a confirmed empty ledger stay distinct.
- Root-only preparation captures the real directory before accepting a name.
  A separate eight-slot pool (one preparation/backend) owns live grants and
  acquired workspaces off-UI. Its 25-second conservative deadline begins before
  Capture. Invalid names and execution Busy return to Ready on the same grant.
- A separate-owner durable-ledger Busy regression failed red: the grant was
  consumed and the phase became Finished instead of Ready. Added the consuming
  FileCreateCustodyReservation seam so ledger lock/capacity are reserved before
  consuming the grant. The regression is now green: identical authority and
  deadline, no original/Execute during Busy, and exactly one Capture/Execute
  after another explicit confirmation. No automatic replay/recapture was added.

Latest bounded validation:

- Wrapped client/store/wire/ui-files nextest: **881/881 passed**, three skipped
  (429 client, 310 store, 54 wire, 88 ui-files).
- Focused coordinator/runtime/custody/journal set: **62/62 passed**, including
  capture-before-name, cancellation-before-dispatch, dispatch-winner lifetime,
  original-only recovery, reserved-ledger corruption/capacity and real lock Busy.
- Client/store all-target/all-feature strict --no-deps clippy passed; scoped
  check/test-check and git diff --check passed. These are not full workspace
  or native acceptance.
- An earlier 861-test subset passed; an earlier broader 853-test run had two
  real-daemon failures (registry Busy during close and lost observation on return
  to a terminal). Serial stress of those two tests passed three rounds; their
  causes were not proven or patched by this coordinator work.
- The latest prescribed full workspace tests still failed the same unchanged
  store stale-save log-count assertion (one persisted log, two expected).
  Best-effort logging contention is plausible, not established for that run.
  Full clippy and formatting retain the unchanged-main limitations recorded in
  the preceding checkpoint. No timeouts, assertions or logging policies were
  relaxed, and no full green is claimed.

Local logs: /tmp/octarium-root-preparation-{store-focused,regression,clippy}.log,
/tmp/octarium-root-custody-busy-{red,green}.log and
/tmp/octarium-runtime-create-workspace-tests.log. Facts above stand without
those temporary logs. Naming/recovery UI, actual daemon/native acceptance,
directory creation, rename/copy/paste and the remaining workspace/session redesign
are still pending. New file/folder remain unavailable; G0–G6 remain open.

## 2026-11-17 — Internal naming form and presentation callback ownership

Continued in the same daemon-integration worktree at
01b83f1be80c1f655d34b866dc4e217961dc81c7, still equal to local main.
No staging, commits or main-worktree writes were performed.

- Extracted a presentation-only Modern naming recipe shared by Workspace Rename
  and an internal/test-only captured-root file form. Validation and original
  custody remain separate operation owners. Public New file/folder stay disabled.
- Mounted tests cover capture-before-name, exact untrimmed UTF-8 file names,
  native composition guards, per-form withdrawal, deferred close confirmation,
  hidden late receipts and explicit receipt display across foreground changes.
  Definitely unsent hidden terminal forms release their slot; any original,
  including an uncertain persistence attempt, remains retained.
- Two lifecycle regressions failed before repair: revoked readiness disabled the
  marked-text owner and blocked composition-end; explicit receipt display was
  hidden again by foreground polling. The editor now survives through composition
  end without authorizing confirmation, and explicit receipt display stays
  separate from mutation authority. These are mounted, not native IME evidence.
- Fixed the mounted test helper to propagate assertion panics outside NSH event
  dispatch. Otherwise event panic containment could falsely report success.
- Dismissal now revokes callback authority independently of retained custody.
  Resume assigns a new presentation token only on hidden-to-visible transitions.
  Tests failed red for both Rename and file receipts when dismissed tokens became
  valid again, then passed after token renewal.
- Actual mounted Dismiss tests exposed a second red case: batched hide/resume
  coalesced visibility and retained inert old callbacks. The recipe now keys its
  subtree by presentation identity. Ordinary value/phase/composition updates and
  already-visible resume keep the existing native subtree. No recapture, Inspect
  or Execute was introduced by resume or polling.

Latest bounded validation before explicit file receipt-query UI work:

- Wrapped client/store/wire/ui-files nextest: **888/888 passed**, three skipped
  (436 client, 310 store, 54 wire, 88 ui-files), 23.674 seconds.
- Focused naming/runtime/coordinator set: **49/49 passed**, including the actual
  mounted controls after batched resume. Scoped check and test-check passed.
- Strict client/store/i18n all-target/all-feature `--no-deps` clippy passed after
  correcting the new collapsible-if and redundant-closure findings.
- Fresh focused read-only review found no remaining blocker in presentation
  token renewal, keyed mounting or marked-text ownership. Native focus/IME,
  power-loss and full Files mutation acceptance remain unverified.
- Full workspace validation is not newly green: the previous unchanged store
  stale-save log-count failure, clean-main formatting differences and Pi clippy
  findings remain recorded above. No assertion or timeout was weakened.

Local logs: /tmp/octarium-form-resume-{red,green}.log,
/tmp/octarium-form-remount-{red,focused}.log and
/tmp/octarium-form-final-{regression,clippy}.log. Public create entry, restart
recovery UI, directory creation, rename/copy/paste and remaining workspace/session
work are still open. G0–G6 remain open.

## 2026-11-17 — Explicit original receipt checking

Restored the prior session and continued in
`/Users/texas/Workspace/minipi-ui-workspace-daemon-integration`, still at
`01b83f1be80c1f655d34b866dc4e217961dc81c7` on
`work/workspace-session-files-daemon-integration`. No staging, commits, main
worktree writes or unrelated cleanup were performed.

- Completed the internal form's explicit Check original receipt action. It
  reserves single-flight before mailbox admission, waits for original execution
  completion, and inspects only the frozen original over its backend control.
  Dismissal/navigation retain an admitted query; resume and polling never query.
- Reproduced both inherited mounted-test failures. One was a test race: durable
  progress rendered before the execution worker completed, so the test clicked
  a correctly disabled query button. Waiting for actual query admission fixes
  the race without weakening the guard or extending the timeout. The other was
  presentation loss: Unknown query detail was stored but not rendered.
- Durable terminal receipt and latest Missing/Busy/Unknown query details are now
  displayed independently. A failed query cannot change a confirmed creation
  into an unknown outcome or enable another Execute.
- Review found and repaired two unsaved-evidence issues: a later Busy observation
  could overwrite an unsaved Completed receipt, and an already-saved Busy could
  reappear as unsaved after a later Missing observation. The window now keeps a
  separate validated received receipt and retires evidence on durable confirmation,
  without promoting an unsaved reply to durable success. Owner tests also reject
  contradictory received terminal outcomes.
- Mounted tests cover three transient query results, single-flight before mailbox
  draining, and hidden late delivery across navigation. They now assert unchanged
  focus after each hidden-delivery poll, not a saved pre-delivery focus value.
  Fresh focused read-only review found no remaining concrete blocker.

Validation from this slice:

- Scoped client check and test-check passed after the edits.
- Receipt tests passed in 10 consecutive runs before the additional owner cases;
  the final focused naming/runtime/coordinator/receipt set passed **54/54**.
- Wrapped client/store/wire/ui-files nextest passed **893/893**, three skipped,
  in 23.228 seconds.
- Strict client/store/i18n all-target/all-feature `--no-deps` clippy passed.
- Full workspace all-target check passed. The first combined full-gate invocation
  exceeded its 580-second tool budget during ui-text tests with no reported test
  failure; a fresh full wrapped test run completed successfully in 490.5 seconds:
  **3,664 passed, 17 ignored, 0 failed** across 60 standard summaries. Client lib
  contributed 438 passed and three ignored; custom composer metrics also passed.
- Full formatting remains blocked only by unchanged HEAD files
  `apps/octarium-client/src/nsh/gpui/native/coverage.rs:79,179` (also included by
  integration aliases) and
  `apps/octarium-client/tests/gpui_native_navigation/coverage.rs:9,74,92`.
  The runtime fixture's local formatting difference was repaired.
- Full strict clippy remains blocked by unchanged HEAD
  `crates/pi/src/process/supervisor/stdio.rs:296,410` redundant field-name lints.
  No lint allowance, baseline assertion or timeout was changed. The older store
  stale-save test failure did not recur in this full run; this is not a flake fix.

Logs: `/tmp/octarium-receipts-{focused,regression,scoped-clippy}.log`,
`/tmp/octarium-receipts-workspace-{check,clippy,fmt-final,tests-rerun}.log`.
Public create entry, restart recovery UI, directory creation, rename/copy/paste
and the remaining workspace/session work are still open. Native focus/IME,
power-loss and full Files acceptance remain unverified. G0–G6 remain open.

## Reviewed integration progress after original-receipt checking

The following later slices are now integrated in the development worktree; the
receipt-only validation above remains historical evidence, not validation of
these later edits.

- The public **New file** action uses the existing native naming form. Its frozen
  target is the activated folder, a file's lexical tree-path parent, or the root
  only when no row was selected. Stale row evidence refuses rather than falling
  back to the root. Existing capture, cancellation, original custody and
  no-overwrite/no-replay rules remain in force. An exact Completed receipt can
  enqueue one read-only refresh of that original parent, only while its browser
  scope is still current; it never opens the file or retries the effect.
- **File creation history** is a public explicit recovery surface. Saved-original
  discovery is local; receipt checks inspect the immutable original on its own
  backend. Retained backend inventories remain reachable offline. Hidden results
  update retained state without querying again, reopening a modal or moving
  focus. Recovery and naming forms share modal exclusion, including resumption.
- Backend workspace names allocate project-local Placeholder names atomically.
  First eligible Pi/Codex native prompt acceptance can settle a name once from
  the normalized first 32 whole graphemes, with collision suffixes within the
  persisted byte bound. Explicit User and legacy names stay closed. Source
  capture includes membership and the exact admitted native request; transport
  admission and ACP's synthetic response are not native naming evidence. This
  acceptance custody is process-local: the crash-before-name-commit gap remains
  open, and strict user rename CAS still requires a fresh fence after a race.
- Ordinary Session rename now waits for the exact native ACK instead of changing
  the retained name optimistically. Original lease/owner/request/deadline custody
  survives startup; uncertain outcomes remain non-replayable. Required captured
  service and public opening incarnation fields are validated before admission
  effects. Wire schema/minimum is **15/15**; transport protocol remains **5/5**.
  This server foundation does not by itself enable the client menu or provide a
  restart-durable rename receipt journal.
- Optional daemon hostname metadata is bounded display data, not authority.
  The footer follows the admitted control lane without rebinding original grants
  or receipts. Missing replacement metadata clears the old label; contention
  does not block the UI or cause a reconnect.
- The logical-window document foundation retains bounded IDs and exclusive
  leases under an explicit stable namespace-owner premise. The local draft
  startup/page and first-Send provisioning are separate unfinished integrations.
- The shared `SourceEditor` host no longer requires a Session row. Session
  presentation delegates to it unchanged; a future local page can retain the
  existing keyless Binding protocol without creating a fake SessionKey. This
  seam does not itself mount a draft page or authorize Send.

Scoped evidence from these later slices:

- Public file integration, localization, exact-parent refresh, naming/recovery
  modal exclusion and related owner tests: **94/94 passed**.
- Reviewed naming, native ACK/capture fences, window documents and related
  integrated owner tests: **104/104 passed**, with affected package checks and
  test checks passing before the still-unmerged lanes below.
- Shared editor extraction: affected package check/test-check passed and
  **17/17** binding, host-protocol and panel tests passed.

At that checkpoint, Files path-action menus, atomic provisioning reservations,
client Session rename and the payload-free local-window startup poll still
required independent validation. Their later integration evidence follows below;
the numbers above do not validate those later changes.

## 2026-11-18 — Startup, reservation and Files path-action integration

The same independent development worktree now includes three further slices.
Their source was merged against each lane's exact dirty baseline, not against
HEAD; targeted edits preserved subsequent naming, receipt and shared-editor work.
No automatic commit, staging, reset or main-worktree modification was performed.

- Logical-window startup mounts one owner and a nonmodal status/Retry surface.
  It restores the first catalog identity, creates once only for a missing catalog,
  and does not skip Busy or create a replacement. Catalog and per-ID locks use
  the explicit stable external namespace-owner premise. The worker holds the
  lease through accepted full-content saves and final I/O draining. The 16 ms UI
  poll reads lightweight status, not a cloned draft body or frozen intent.
- The API/store reservation foundation atomically retains the original intent,
  caller-proposed resource IDs, workspace/session membership and Placeholder
  naming. Exact duplicates return the same original without execution authority;
  changed duplicates fail. Trusted preflight runs outside both store locks, with
  durable revalidation after it. A concurrent exact commit still wins if that
  preflight subsequently fails. Strict v1/v2 reads upgrade in memory and v3 writes
  retain bounded history; the independent 16-live-workspace, 64-original and
  32 MiB serialized-registry bounds are enforced without eviction. This is not a
  host executor, wire dispatch, native acceptance or a working first Send.
- Files context/header menus expose Open and lexical absolute/relative path copy.
  They freeze scope, key, kind and symlink evidence without activating a row;
  typed root paths are never recovered from labels. Each opening retains its
  original popup witness across lazy mounting; a competing modal or changed
  acquisition revokes callbacks instead of allowing recapture. Disk Rename and
  resource Copy/Paste remain disabled. The shared popup release-ACK requirements
  were preserved.

Actual isolated-lane evidence, before parent integration:

- Startup: client check/test-check and **5/5 focused tests passed**. The payload-free
  poll repair received structural review. This is not a native-window or measured
  performance claim.
- Reservation: store check/test-check and **11/11 focused tests passed**, including
  reentrant preflight and exact-versus-changed concurrent commit. Fresh review
  accepted the main repair and the final two-file concurrency change.
- Files: ui-files/ui-theme checks and test checks passed; the complete
  ui-files/ui-theme/i18n nextest run passed **166/166**, including row removal,
  independent reopening and a pre-existing-modal refusal. Parent review checked
  the final popup witness logic after an independent review timed out; that
  timeout is not recorded as reviewer approval. Clipboard tests use the memory
  backend, not the OS clipboard.

Logs: `/tmp/octarium-startup-status-validation-deepseek.md`,
`/tmp/octarium-provisioning-concurrent-{check,test-check,tests}.log`, and
`/tmp/octarium-files-final-{check,test-check,tests}.log`. Parent-integrated checks
must still be rerun after the remaining client lanes merge.

Client Session rename has separately passed its isolated client/i18n checks and
**486/486 tests**, three skipped, using `scripts/test_client_daemon.py`; fresh
review is pending and it is not yet integrated. An initial unwrapped run failed
because the daemon artifact environment was absent, not because the rename test
failed. Its passing log is `/tmp/octarium-rename-ui-full-wrapped-tests.log`.

Directory creation remains explicitly Unsupported until exclusive exact-object
publication has a trusted authority. Resource rename/copy/paste, Terminal aliases,
complete activity/grouping, usable local draft routing, the accepted-name crash
window and end-to-end first Send remain open. No native focus/IME, OS clipboard,
power-loss or full G0–G6 acceptance is claimed. Full workspace gates must be rerun
after the remaining integrations.

## 2026-11-18 — Internal reserved transport and nonblocking naming cleanup

The internal sessions dispatcher now consumes one durable dispatch winner for
an already-attached Pi/text runtime. Original membership, generation, settled
settings, withdrawal and producer drain remain independent fences. Results are
registered before native event intake resumes; there is no production caller,
startup, first-Send UI, native-ACK settlement or automatic replay in this slice.
The bounded dispatcher received an independent scope-limited PASS at
`/tmp/octarium-reserved-prompt-review.md`.

The full sessions/service regression initially exposed a service-pump registry
lock wait in accepted-name cleanup, not a dispatcher delivery failure. Cleanup
now uses an empty-inventory fast path and nonwaiting registry observation; a
blocked original survives contention or read failure. A deterministic lock-holder
regression verifies this without a machine-speed timeout assumption.

Current integrated evidence:

- Reserved-dispatch focused tests: **9/9 passed**, including changed/uncertain
  settings before admission and before queued commitment;
  `/tmp/octarium-reserved-settings-tests.log`.
- Sessions and service full library regression: **728/728 passed**, no skipped;
  `/tmp/octarium-reserved-regression-fixed.log`.
- These are headless correctness controls, not native Pi acceptance, power-loss
  durability or completion of G0–G6. Host/wire execution, exact draft handoff and
  end-to-end first Send remain open.

## 2026-11-18 — Exact host forwarding and retirement boundaries

The host now consumes a dispatch winner through the original acquisition and
already-ready host. It neither acquires a workspace nor opens, starts, arms or
retries a session. All refusal branches consume the call-local winner without
clearing the durable marker. Native response custody stays in the original service.

A retirement test initially assumed that closing admission forcibly stops pending
semantic work. That assumption was false: retirement retains the pending receipt
until exact settlement or explicit release. The corrected tests cover both a late
original ACK after terminal UnknownOutcome and exact ReleaseSession followed by
source/producer drain without any ACK. A synchronous closeable fixture preserves
per-generation events and certifies only its in-memory source, not an OS process.

Current evidence:

- Host forwarding focused tests: **8/8 passed**;
  `/tmp/octarium-host-forward-final-tests.log`.
- Complete host library regression: **119/119 passed**, none skipped;
  `/tmp/octarium-host-forward-regression.log`.
- Host scoped check/test-check and strict all-target no-deps Clippy passed;
  `/tmp/octarium-host-forward-final-check.log`,
  `/tmp/octarium-host-forward-final-test-check.log`,
  `/tmp/octarium-host-forward-clippy.log`.
- The independent review timed out without a verdict; it is not a review PASS.
  The parent completed a source self-review and the tests above.

Before this host slice, workspace format, strict all-features Clippy, all-target
check and wrapped full workspace tests passed on the main-synchronized tree.
Those full gates must be rerun after subsequent changes. First-Send orchestration,
durable draft handoff/acceptance, Execute wire and UI Send remain open; G0–G6 are
not closed by these headless checks.

## 2026-11-18 — Latest-main integration and module-boundary regression

The integration branch includes main `a1b4d03866ae6f8e04ca6f81af792dd5b6a6d82f`.
A fresh fetch after validation found no additional main commits. Both synchronizations
retained external working-tree backups and safety stashes; unrelated edits in the
main worktree were not imported. No feature commit or staging was performed.

The semantic merge preserves upstream carrier injection, immutable session rows,
bounded maintenance, reading cursors and history windows alongside provisioning,
naming fences and original-response custody. The wire schema is 20/20. Combined
controls retain nonempty read cursors through dispatch writes and strict migration,
and settle a reserved dispatch while bounded maintenance still owns its turn.

The module review removed a production ui-message → wire dependency rather than
adding an architecture exception. History admission remains count-based and keeps
large entries, source overlap and custody; transport-byte telemetry is not owned
by the presentation window. Borrowed pre-save validation and one canonical IPC
original remove synthetic revisions and duplicated original facts.

The full regression also corrected test assumptions without weakening production
rules: carrier fixtures include naming fences, status observation permits lock
contention, native-response fixtures carry exact command identity, and retained
native generations are explicitly released before host retirement. The idle
control waits for the real history receipt before a fresh settled observation;
quiet catchup completion itself cannot create a five-second timer.

Current integrated evidence:

- Host library: **127/127 passed**; `/tmp/octarium-host-gate-fixed-regression.log`.
- Full format, all-target workspace check and strict all-features Clippy passed;
  `/tmp/octarium-sync2-host-fixed-{format,check,clippy}.log`.
- Wrapped full workspace tests passed: **66 reported suite results, 3972 passed,
  zero failed, 19 ignored** (including child-process result records);
  `/tmp/octarium-main-sync2-final-workspace-tests7.log`.
- These are build and headless regression results, not native IME/focus, OS
  clipboard, power-loss, installed-agent opt-in or full G0–G6 acceptance.

At that historical checkpoint, Pi/text first-Send orchestration, durable
acceptance and exact draft settlement, Execute wire and UI Send remained open.
Terminal first input and aliases, all-member activity/grouping, accepted-name
crash recovery, folder creation and filesystem resource mutations also remained
open. Later backend execution/native-ACK evidence follows below.

## 2026-11-18 — durable historical native ACK and restart observation

The separate Pi/text daemon executor now consumes the newly won dispatch slot,
uses the service-owned fresh-start continuation, and accepts only the exact
positive native Prompt response. Transport admission retains recorder custody
but cannot construct acceptance proof. The privately constructed service proof
is consumed on the daemon worker to append historical native evidence under the
original adapter and activated generation.

Canonical backend schema v5 requires `provisioningNativeAcks` at the unchanged
backend filename. Strict original-byte v1–v4 reads upgrade only in memory; next
real mutation writes v5. ACK records are append-only and bounded with the existing
originals, dispatch and complete-document budget. Exact duplicate evidence is a
no-write read; conflicting evidence, malformed correlation, stale activation and
unknown/duplicate fields refuse. Full-range service epochs survive tagged JSON
as decimal strings. Historical evidence survives resource removal.

Execute and Inspect now consult durable ACKs before process-cache/marker fallback.
A regression performs actual native ACK → explicit runtime release → old daemon
shutdown/drop → reopen the same store with a fresh daemon epoch. Both operations
return the original `AcceptedInProcess` evidence, with zero starts and zero prompts
on the new runtime. Separate checks override stale Pending/Unknown cache entries.
The legacy tag grants no current lease, task completion or client draft settlement.
A lost write acknowledgement remains Unknown; original-only reads may recover a
committed record without reconstructing dispatch custody or resending.

Validation at this slice:

- Targeted reservation/native-ACK/service/host/session regressions: **85 passed**;
  `/tmp/octarium-native-ack-first-tests.log`.
- Daemon execution regressions, including real reopen and stale cache: **8 passed**;
  `/tmp/octarium-native-ack-reopen-tests.log`.
- Full workspace all-target check and strict all-features Clippy passed;
  `/tmp/octarium-native-ack-final-workspace-{check,clippy}.log`.
- Wrapped full workspace tests passed: **66 reported suite results, 4002 passed,
  zero failed, 19 ignored** (including child-process result records);
  `/tmp/octarium-native-ack-final-workspace-tests2.log`. The first attempt ended
  at the tool’s 240-second limit, without a recorded test failure; it was not
  counted as success.

These are build/headless results, not native OS/provider or G0–G6 acceptance.
The native-ACK-to-durable-commit crash interval can still be Unknown. Client
may-have-sent custody, exact durable draft handoff/settlement and mounted first-
Send orchestration remain open, so Send is still disabled. Ordinary accepted-
name crash recovery, Terminal first input/aliases, all-member activity/grouping,
folder creation and filesystem resource mutations remain separate open work.

## 2026-11-18 — typed client Execute and local dispatch custody

The headless client now prepares Execute on one admitted control lane after a
fresh identity/capability check. Its non-Clone request consumes that exact lane
and reserved request ID once, without reconnect or retry. Inspect correlates the
complete immutable reservation and can recover historical evidence on a new
same-backend epoch without requiring the execution feature. Missing, Reserved,
Busy and Unknown never authorize replay. The daemon now checks historical ACK
and arm evidence before new capacity, shutdown or workspace-hold refusal; a stale
pre-arm refusal cannot hide a durable arm. Live Pending/Unknown custody remains
attached to its original process record.

The local draft writer is v4 at the unchanged path and 64 MiB bound. Alongside
its existing frozen intent and compact proposal it retains a fully correlated
compact reservation and exact prepared Execute backend/epoch/sequence. It copies
no third payload and invents no daemon client namespace. Receipt retention is
idempotent, but every duplicate execution append conflicts. A new acknowledged
append must be paired with the same live prepared request; stored facts alone
are never an execution permit. Save preserves every custody fact through newer
edits. Strict original-byte v1–v3 reads and no-op retries preserve bytes/revisions;
new mutations publish v4. Nested receipt decoding, explicit nullable settings,
full-range decimal-string epochs and each separate append revision are checked.

The sole draft worker now refuses nonregular documents with Unix no-follow,
nonblocking open plus descriptor type checks. Regressions cover FIFO, valid and
dangling symlinks, and directories: Load and Save refuse without replacement,
then the same worker can read a restored document and another logical window.

Validation at this slice:

- Local draft store regressions: **38 passed**;
  `/tmp/octarium-custody-resume-store-tests.log`.
- Typed client execution regressions: **8 passed**, logical-window regressions:
  **11 passed**; `/tmp/octarium-custody-resume-client-execution-tests.log` and
  `/tmp/octarium-custody-resume-window-tests.log`.
- The first full run exposed an intermittent terminal fixture error: it checked
  the default slot rather than the parked tab's immutable ID. Adding a current
  sibling made the wrong lookup fail deterministically; the corrected fixture
  uses the same exact-ID lookup as production Dock routing and retains controller,
  generation and Running assertions. No production terminal authority changed.
  `/tmp/octarium-custody-terminal-regression-{red,green}.log`.
- Full format, all-target workspace check and strict all-features Clippy passed;
  `/tmp/octarium-custody-resume-final-{format2,check2,clippy2}.log`.
- Wrapped full workspace tests passed: **66 reported suite results, 4024 passed,
  zero failed, 19 ignored** (including child-process result records);
  `/tmp/octarium-custody-resume-final-tests2.log`. The first failing run is not
  counted as success.

These are build/headless results, not native OS/provider, power-loss or G0–G6
acceptance. Client execution orchestration, durable draft handoff/settlement and
mounted first Send remain open; Send stays disabled. Terminal first input/aliases,
all-member activity/grouping, accepted-name crash recovery, folder creation and
filesystem resource mutations remain separate open work.
