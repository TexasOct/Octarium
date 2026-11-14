# Implementation sequence and acceptance gates

[Plan](README.md) · [Design](design.md) · [Evidence](records.md)

**Status: not started.** These are planned gates, not execution results.
Product decisions Q1–Q19 are settled as recorded in the design. Review and
confirm this implementation plan before business-code changes.

## Working rules

- Recheck the dirty working tree before each slice. Do not revert unrelated
  modifications or perform broad formatting to obtain a clean baseline.
- Read the touched crate README and relevant contract. For external NSH/product
  APIs, inspect locked installed source and authoritative documentation before
  implementation; do not apply GPUI APIs or guess terminal product flags.
- One cohesive mutation/persistence owner per concern; original receipt custody
  spans all view entrypoints. Add only the modules needed for the slice.
- Update owner READMEs/contracts when the production behavior changes; keep this
  plan a proposal until actual evidence is recorded.
- Existing NSH, ACP, TTY, daemon and scroll-memory plans retain their unrelated
  scopes. Reuse their owners instead of creating competing implementations.

## Dependency graph

P0 fixes shared identity, persistence, command and receipt contracts. After that,
Session provisioning (P1), terminal adapter first input (part of P2) and file
mutation services (part of P5) can proceed independently. Terminal integration
still requires the actual P1 coordinator; file UI requires its service contracts;
workspace grouping requires typed membership/evidence. Shared presentation can
be built before feature-specific callers.

P0 → {P1, P2 adapter, P5 service};
P0 + membership/evidence → P3;
shared naming/menu presentation + typed commands → P4 and P5 UI;
P1 + P2 adapter → Terminal composer integration;
all feature lanes → P6 integration and acceptance.

P0–P6 name deliverable scopes, not mandatory serial execution. Use the bounded
parallel batches below when multiple subagents are authorized. Do not launch
implementation solely because this scheduling plan exists.

## Multi-subagent batches

### Execution rules and launch prerequisite

- The parent is the only integrator and acceptance authority. Default maximum:
  three implementation agents in separate worktrees, or two fresh reviewers
  plus one validation agent. Do not multiply concurrency merely to fill slots.
- Exactly one writer per cwd/worktree, including the parent. Non-overlapping
  directories in the same cwd do not authorize concurrent writers. The parent
  may integrate completed lane outputs while other isolated worktrees continue,
  but never edit a running child's worktree.
- Current checkout is dirty. Do not launch managed worktrees from HEAD and assume
  they include the current source. Before writable fanout, obtain an authorized,
  reproducible baseline that preserves and includes all required current changes,
  then verify every lane's baseline. No automatic stash, reset, commit, cleanup
  or adoption of unrelated changes. Until this prerequisite is met, use read-only
  fanout and a single writer only.
- Every batch starts from one accepted integration baseline. Reserve shared
  facades/registrations, Cargo manifests/lockfile, wire/command enums, persistence
  codecs and preference schema edits for the integrator unless explicitly
  assigned to one lane. Batch dependency changes. A lane requests a shared change
  rather than silently editing another lane's reserved surface.
- Freeze semantic interfaces, error/unknown behavior, identity scope and migration
  fixtures in B1. An interface change during later work blocks its dependents
  until the parent updates the contract and issues a synchronized baseline.
- Children own scoped code and tests, not repository-wide policy or final merge.
  Each brief includes exact baseline, owned/forbidden files, accepted contracts,
  validations and stop conditions. Deliver a change set, actual command exits,
  blockers and a report artifact; return a digest of at most 15 lines.
- Scoped checks run per lane with isolated Cargo target directories or an explicit
  build queue to avoid lock contention. Native UI/PTY controls that require the
  same host, focus or daemon are serialized. Do not run duplicate full-workspace
  checks in every lane.
- Launches use native async completion; no status polling. A launch/runtime failure
  blocks that lane and is reported, with partial changes preserved. Do not replace
  a failed subagent with an unapproved CLI or treat missing evidence as success.

### Batch map

| Batch | Parallel assignments | Parent/integrator responsibility | Exit gate |
| --- | --- | --- | --- |
| B0 — Contract review | A: workspace/draft/provisioning/metadata review. B: Terminal first-input, identity and task-evidence review. C: Files authority/editor safety and shared interaction review. All read-only. | Reconcile dependency/owner map, resolve incompatible assumptions, establish the authorized launch baseline. | Each new effect has one owner; shared fields/commands, custody and unknown-outcome policy are agreed. No implementation acceptance is claimed. |
| B1 — Foundations + common presentation | A: P0 domain/API/store/service contracts and complete foundational mutations/migrations. B: reusable rename dialog and icon+label menu presentation, with generic feature-owned callbacks and tests; no workspace/session/files business effects. Separate worktrees. | Integrate shared API/wire/codec/preferences/hostname capability changes under one designated owner. Review persistence and external-effect boundaries. | G0 passes; shared presentation is implemented and tested, not a fake feature stub; later lanes can compile against accepted contracts. |
| B2 — Three independent service paths | A: P1 client draft + Session first-send, including backend provisioning ownership. B: P2 adapter capability discovery, real first-input receipt path and terminal association. C: P5 Files mutation service/IPC adapters, containment, copy and mutation receipts. | Merge and register completed modules at agreed facade points; reconcile only contract-conforming changes. Terminal chooser/first-send glue is deferred, not independently reimplemented in B. | G1 passes; Terminal adapter and Files service portions of G2/G5 have source-bound evidence. Full G2/G5 remain open. |
| B3 — Three feature surfaces | A: P3 one-shot names, aggregate/member evidence, hostname projection and sidebar grouping. B: P4 tab/header context actions, native rename/terminal alias integration and object-command adapters. C: P5 Files toolbar/context UI, preferences, resource clipboard and safe-close-before-rename. | Enforce sidebar ownership: A owns row/projection changes; B supplies reusable project/workspace menu builders/callbacks, not competing sidebar edits. C consumes the B1 dialog, not a private replacement. | G3 passes; P4 and P5 lane controls pass. Sidebar menu mounting and cross-feature completion stay explicitly open for B4. |
| B4 — Integration and recovery | One integrator writes. Two read-only agents may inspect a fixed prior snapshot: A for custody/reconnect/duplicate-effect hazards; B for menu/IME/editor/status interactions. | Compose actual P1+P2 Terminal Send, bind member/evidence/name events, mount project/workspace menus, complete preferences/navigation wiring and integration fault controls. Rebase findings onto the integrated candidate. | Complete G2/G4/G5 on the composed implementation; prepare a fixed G6 candidate. No feature is accepted solely because its lane passed. |
| B5 — Independent acceptance | A: fresh correctness/spec review of the fixed candidate. B: fresh standards/security/migration review. C: validation owner runs scoped-to-workspace checks and a coordinated native/real-agent/real-filesystem acceptance schedule. Reviewers do not fix code. | Hold candidate fixed; deduplicate findings and record exact source/version/command evidence. A code fix invalidates affected prior evidence and starts B6. | G0–G6 have valid evidence or explicit blocking findings; no false native/provider completion claim. |
| B6 — Bounded repair and recheck | Assign independent fixes to at most three isolated writers only when file/interface ownership permits. Shared schema/coordinator/sidebar fixes use one owner. Resume the relevant reviewer after integration. | Integrate fixes, rerun affected controls and repeat final workspace validation on the final candidate; update owner docs and evidence. | All blocking findings closed with evidence; remaining limits disclosed. Publication remains a separate user decision. |

### Lane boundaries and dependency details

- **B1-A** owns foundational state, schemas and complete metadata/command behavior:
  name-only revision-fenced mutations, draft/provisioning records, terminal
  membership/alias identities, aggregate inputs and Files operation types. It
  does not implement all feature workflows under the label of foundations.
  The parent may act as this single writer instead of launching an extra agent.
- **B1-B** owns standard presentation, localized copy and its tests. Dialog
  validation/submission remain injected by feature owners; it neither imports
  daemon connections nor starts a runtime. Freeze its callback/focus semantics
  before B3 callers start.
- **B2-A** owns new-workspace client orchestration and the Session branch of
  provisioning. **B2-B** owns terminal adapter/run/native evidence, not a second
  workspace coordinator. Both consume the same original operation model.
- **B2-C** owns daemon/store Files services and feature ports. Rename service
  effects still require B3-C's real retained-editor preflight in the client;
  service readiness alone is not user-facing rename acceptance.
- **B3-A** owns sidebar projection and row layout. **B3-B** owns dock/header
  context surfaces and reusable row-menu builders. The parent mounts those
  builders into the sidebar in B4; two agents do not both edit sidebar.rs.
- **B3-C** owns ui-files and its client feature adapters. Grouping and Files
  preference schema are already frozen; each lane uses the existing validated
  coordinator rather than saving a stale full preference document.
- Changes in shared service/daemon dispatch, API exports, i18n registries and
  module registration use preassigned ownership or an integrator change request.
  Do not create compiling-but-false success implementations to bypass a dependency.

### Fanout reporting and batch acceptance

Before the next batch, integrate each lane once, run the affected-package checks,
review contract drift and publish one new baseline. Record partial gate completion
honestly: B2 does not close all of G2/G5, and B3 does not close unmounted P4
interactions. If one independent lane blocks, unrelated lanes may finish and be
retained, but its dependent lanes cannot start from guessed results.

Each completion digest identifies: baseline and output change set; files changed;
actual checks and exits; unverified native/real-product behavior; API/schema
requests; blockers. Final reports belong in run artifacts, not scratch files in
the repository root. Durable accepted evidence belongs in records.md.

## P0 — Baseline, contracts and data evolution

**Owners:** domain, API, service, store, wire/protocol, daemon; client preferences.

Tasks:

1. Verify real creation/rename/member/evidence seams and align stale owner docs
   relevant to the change, without sweeping historical documentation rewrites.
2. Define typed draft identity, immutable provisioning intent, durable operation
   record/receipts and exact resource correlation. Explicitly separate client
   draft custody, backend registry persistence and external prompt acceptance.
3. Define name provenance/revision, narrow revision-fenced naming mutations,
   terminal native association/alias and scoped task-outcome facts.
4. Define aggregate inputs/coverage and daemon metadata projection; no hostname-
   based identity or duplicate client business reducer.
5. Specify backend/client document migrations and wire capability/schema handling;
   fixtures must preserve existing names, members, epochs, agent owners and drafts.
6. Specify typed filesystem mutation targeting/receipts, source/destination
   containment, collision and partial-copy behavior before adding UI commands.

**Blocking gate G0:**

- Old documents migrate without data loss or automatic legacy retitling. Strict
  incompatible readers refuse safely; corrupt/foreign input is not replaced with
  empty defaults. Unrelated preferences and session-draft import proofs survive.
- Durable operation and payload ownership survives a simulated restart, with no
  invented workspace/session key and no reliance on in-memory request dedup alone.
- Full-definition updates cannot overwrite membership when merely renaming.
- Current/old client-daemon compatibility and downgrade behavior are explicit.

## P1 — New-workspace draft and Session-agent first Send

**Owners:** client NSH runtime/window/sidebar, client-local draft storage,
ui-sessions composer, service/store creation and prompt owners.

Tasks:

1. Remove implicit empty-workspace creation from Add project. Add project-local
   and global New workspace navigation and the empty-project draft composer.
2. Retain one durable client draft per logical window; support project add/select,
   Session/Terminal kind and product selection with no runtime side effects.
3. Validate real capabilities and required parameters without creating resources.
4. Implement the correlated workspace → real session → durable-draft handoff →
   first-send path. Preserve the original frozen payload, operation and receipts.
5. Show initializing/failure/unknown recovery states. Keep partially created
   resources and protect navigation/focus when late receipts arrive.

**Blocking gate G1:**

- Add project creates zero workspaces, sessions and agent processes.
- Opening/closing the draft page, choosing any project/product and typing create
  zero backend resources. A failed preflight also creates zero resources.
- Navigation, agent/project changes, restart and unsaved newer edits preserve the
  correct draft. Product incompatibility is visible rather than destructive.
- A single valid Send creates one workspace and one intended session; no duplicate
  creation or first-message execution on double-click, observer loss or reconnect.
- Fault injection before/after each durable step and before/after actual delivery
  retains identities and payload. Unknown outcomes block replay; definitive
  refusals expose an explicit recovery path. No false exactly-once crash claim.
- Session draft import/handoff cannot lose both copies, independently send both,
  clear newer text/images or bypass history/settings/native-identity/IME fences.
- Product selection does not silently mutate an existing session's agent.

## P2 — Terminal-agent initialization and first input

**Owners:** terminal-agents adapters, service/daemon PTY owner, API/wire,
ui-terminal and client provisioning coordinator.

Tasks:

1. Add pre-workspace discovery of actual product availability and first-input
   capabilities; keep native launch/storage authority and no-side-effect probes.
2. Implement product-specific first input and trustworthy correlated acceptance.
   Reuse the existing managed PTY, observers and native restore identity.
3. Bind terminal members distinctly from ordinary sessions and preserve the
   provisioning/draft record through authorization, startup and reconnect.
4. Report unsupported products/configuration, login waits, uncertain acceptance,
   failed initialization and recovery without faking successful delivery.

**Blocking gate G2:**

- Each claimed supported terminal product has isolated real CLI/adapter evidence
  for first input, matching native identity and the exact submitted content.
  Record tested product versions and unsupported cases; use no existing user data.
- PTY byte-write success, native title, hook connection, process presence and
  silence cannot independently clear the first-message draft or name workspace.
- Reconnect/restart, stale producer/run/native identity, partial observer coverage,
  login wait and known/unknown failure controls preserve no-replay custody.
- Terminal is genuinely usable from the new-workspace composer; an all-disabled
  product list or a static terminal mock does not pass this phase.

## P3 — Names, workspace activity, grouping and host display

**Owners:** domain/store naming metadata, service evidence and membership,
client projection/sidebar, protocol/daemon discovery and client preferences.

Tasks:

1. Implement placeholder naming, qualified-first-text one-shot naming and user
   override with an atomic provenance/revision fence. Preserve legacy names.
2. Implement ordinary session rename integration and durable terminal display
   aliases without rewriting third-party native files.
3. Build aggregate evidence from all associated user sessions and terminal runs,
   including hidden/unselected/dormant members. Retain scoped outcome facts,
   not restart-authoritative live status flags.
4. Add By project / By status projections, stable selection/disclosure and
   meaningful-activity sorting. Persist only view preferences in the client.
5. Add server hostname/display metadata and host-icon labels. Keep backend ID,
   service epoch and endpoint trust distinct; host switching remains unavailable.

**Blocking gate G3:**

- Rejected/draft/assistant/shell/title events cannot auto-name a workspace. First
  accepted qualified text names it once; textless messages defer naming. Unicode,
  32-grapheme base/256-byte bound and per-project collisions are tested.
- User rename wins against delayed/concurrent automatic title events. Duplicate
  receipts/restart do not retitle; legacy workspaces are preserved.
- Status matrix covers: failed+running; permission+running; retry/compaction/stop;
  all-success; no task; interruption; Ready without outcome; lost coverage;
  process exit; daemon restart; stale previous-run failure and independent errors.
- Tab selection, hidden views, group changes and reading/unread actions cannot
  imply completion or omit running members. Child agents are not double-counted.
- Group changes preserve the exact selected identity and retained hosts. Polls
  and hydration do not reorder rows as task activity. Empty projects remain
  usable and accessible from the draft project chooser in either grouping mode.
- Same captions/hostnames across different identities never merge. Missing host
  metadata is visibly unavailable rather than falsely Local.

## P4 — Shared menus, rename dialogs and tab commands

**Owners:** client shell menu/dialog, dock tabs, sidebar; original feature intents;
i18n and existing shared theme recipes.

Tasks:

1. Add a shared standard naming dialog with feature-owned validation/submission.
2. Add identity-bound context menus to session/terminal tabs and project/workspace
   rows, with icon+label items and matching active-object menu/keyboard paths.
3. Route Split through existing move/drop semantics and existing size/IME guards.
4. Apply real disabled, loading and error states; retain keyboard/focus paths.

**Blocking gate G4:**

- Right-clicking an inactive object does not switch the active session/workspace;
  commands still target that object. Selection changes/backend replacement while
  a menu/dialog is open cannot retarget a mutation.
- Rename changes persist only after a matching success; dialog draft survives
  failures. Enter/Escape/IME and focus restoration work in a native window.
- Project rename never renames disk directories. Workspace rename never changes
  membership. Session alias survives move/reopen and later native title updates.
- Four-direction Split moves the original tab, creates no session, respects
  minimum pane budgets and is disabled for impossible singleton splits.
- Every important action has an explicit keyboard/menu equivalent, not hover-only
  or right-click-only access. Native icons/labels and disabled states are readable.

## P5 — Files commands, toolbar and context menus

**Owners:** ui-files ports/browser/tree/editor, store file service, daemon file
adapter, API/wire, client IPC/clipboard/preferences; shared naming dialog.

Suggested slices:

1. Add sort metadata projection and persisted sort/direction/hidden preferences;
   replace the ellipsis with the required single-row toolbar.
2. Add daemon-owned New file/New folder and guarded internal open/selection.
3. Add scoped absolute/relative path copying and resource Copy/Paste, including
   recursive-copy containment, collision names and honest failure receipts.
4. Add filesystem Rename with affected-editor preflight and confirmed close;
   do not implement live buffer/undo migration as part of this slice.
5. Expose row/root context menus and keyboard equivalents via the same intents.

**Blocking gate G5:**

- Defaults preserve current dotfile visibility and directory-first name order.
  All sort modes/directions, missing mtime, tied names, hidden selection, preference
  hydration/restart and narrow horizontal toolbar access are covered.
- Creation targets selected directory / file parent / root correctly; name
  validation, collision and read-only errors do not create unintended objects.
- All filesystem effects run in daemon/store, not client filesystem shortcuts.
  Permission, stale source/destination, traversal, symlink escape and race controls
  apply to both ends; explicit external-editor scope cannot widen tree authority.
- Copy handles same-folder naming, repeated conflicts, directories, symlink policy,
  unsupported entries, self/descendant targets and source invalidation. No overwrite,
  implicit merge, uncertain replay, cross-workspace or cross-daemon effect occurs.
- Late directory watches cannot stand in for mutation receipts or retarget a
  command. Failure/partial copy is visible; root refresh does not reload dirty text.
- Rename checks affected descendant/alias editors; save failure, cancellation,
  composition and in-flight writes block it. Successful rename can reopen the new
  path; failed rename has a recoverable old-path route without losing unconfirmed
  text. Other clients' buffers are not claimed to have been flushed.
- Context menus, resource clipboard and copied paths remain bound to the captured
  workspace/backend identity even after the visible workspace changes.

## P6 — Integration, migration and native acceptance

Exercise a user journey from an empty registry through project addition, draft
recovery, one Session-agent workspace, one real Terminal-agent workspace, manual
rename, mixed task outcomes, grouping changes, file creation/copy/rename and
client restart. The first successful path must not rely on an already running
session or an already populated workspace.

**Final blocking gate G6:**

- G0–G5 have source-bound evidence, including failure/unknown paths rather than
  only happy-path UI fixtures. A protocol/document migration has tested fixtures.
- Existing draft/receipt, workspace switching, explicit close, managed PTY,
  canonical-file/save/conflict and retained layout tests are not weakened.
- Native menus/dialogs, inactive-object context targeting, IME, keyboard/focus,
  accessibility, long names, Chinese/English, light/dark, narrow/wide windows,
  large text and the single-row toolbar are actually exercised. Headless geometry
  is not native acceptance. Record the host(s) used and remaining platform limits.
- Real daemon filesystem controls and isolated real agent first-send controls are
  present. Provider/model completion evidence is separate from synthetic input
  or native CLI launch tests.
- Owner READMEs, relevant current contracts and overlapping backlog entries are
  aligned. No unrelated active-plan completion or multi-host support is claimed.
- Full workspace validation is recorded before implementation hand-off. Explicit
  blockers stay open; do not mark a stage complete based on compilation alone.

## Verification commands and existing regression entrypoints

After a code edit, check only affected packages:

~~~sh
cargo ck -p <crate>
cargo ckt -p <crate>  # only when tests in that package changed
cargo nextest run -p <crate> --lib
~~~

Relevant library packages include octarium-domain, octarium-api, octarium-store,
octarium-service, octarium-sessions, octarium-terminal-agents, octarium-client,
octarium-ui-sessions, octarium-ui-terminal and octarium-ui-files; include wire,
protocol, theme or i18n only when touched. Select package suites for each slice,
not this whole list on every edit.

Existing targeted entrypoints to preserve/extend:

- `crates/store/src/workspaces/api/tests.rs`;
  `crates/store/src/persistence/tests/validation.rs`;
  `crates/store/src/persistence/client_store/tests.rs`;
  `crates/store/src/persistence/session_drafts/tests.rs`.
- `crates/service/src/tests/agent_creation.rs`;
  `crates/service/src/tests/prompt_ownership.rs`;
  `crates/api/tests/service_semantics.rs`.
- `crates/ui-files/src/browser/tests.rs`;
  `crates/ui-files/src/view/files/modern_tests.rs`;
  `crates/ui-files/src/editor/tests.rs`;
  `apps/octarium-daemon/src/backend/files/tests.rs`.
- `apps/octarium-client/src/nsh/ui/shell/sidebar/tests.rs`;
  `apps/octarium-client/src/nsh/window/persistence/tests.rs`;
  `apps/octarium-client/src/nsh/window/session/hosts/tests.rs`.

Daemon binary and API integration tests use their actual targets:

~~~sh
cargo nextest run -p octarium-daemon --bin octarium-daemon
cargo test -p octarium-api --test service_semantics --locked --offline -- --test-threads=1
node --test crates/terminal-agents/tests/node/observers.test.mjs
~~~

Add focused provisioning/draft migration, aggregate, one-shot naming, first-input
and filesystem-mutation tests to the corresponding owners. External terminal
APIs need verified current-version controls, not guessed fixtures alone.

Before implementation hand-off, run the root README workspace validation:

~~~sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1
~~~

Use cargo test -p <crate> --doc for changed doctests because nextest does not run
them. The retired octarium-client-daemon-tests suite is not a valid substitute;
use the wrapper only with an explicit command as documented in the root README.
Do not label these planned commands as passes until actual exits are recorded.
