# Backend extraction execution plan

## Start gate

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
  **PARTIAL — load-bearing core delivered, desktop activation deferred (supervisor-approved).**
  The composed service is landed in `minipi-backend` (`crates/minipi-backend/src/backend.rs`
  + `backend/tests.rs`, registered in `lib.rs`) implementing `minipi_api::Backend`
  over the B1-E `RuntimeService` and B1-M `FileServiceAdapter` /
  `WorkspaceRegistryAdapter` with the production `EventHub`/`RequestQueue`.
  11 headless integration tests drive real service paths (admission/completion,
  queue-full refusal, pre-execution cancellation, retained outcomes,
  snapshot+subscription barrier, scoped identity, contained file queries).
  **Remaining, deliberately out of this pass (see
  `B2-L-desktop-activation-remaining.md`):** (a) desktop service bootstrap +
  client persistence + reversible-migration activation in the live open path;
  (b) replace the `SessionController`/`AppView`/close/switch drivers with the API
  adapter and compose the still-`Unsupported` Command/Query arms. B2-L's gate
  (desktop uses headless authority; TestPlatform callback paths pass) is **not**
  yet met, so the checkbox stays unchecked.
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
