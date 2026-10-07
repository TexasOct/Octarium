# Backend extraction execution plan

## Start gate

Require accepted `10-04-split-cargo-workspace`, refreshed source/context paths, resolved PRD decisions and approval of this child's final summary. Preserve a source/data baseline before lifetime or schema edits.

## Work packages

Use the parent's [ownership contract](../10-04-workspace-remote-refactor/research/parallel-work-map.md). The table assumes reviewed async API, local lifetime, metadata rollback and feature-handle choices; freeze their exact signatures before consumers begin.

| ID | Depends on | Owner and write scope | Gate |
| --- | --- | --- | --- |
| B0-A | A5-G | I: minipi-api commands/queries/events/snapshots/errors/capabilities, BackendId/key definitions, public feature-handle contract and manifest registrations | Complete API/queue/receipt/cancellation/local-policy and metadata migration contract; headless API checks; no GPUI/network edge |
| B1-E | B0-A | Execution worker: minipi-backend backend/session runtime modules and dedicated headless lifecycle tests | Start/poll/stop authority works in isolated harness with generations, reservations, wake/drain, queues and exact release receipts |
| B1-M | B0-A | Storage worker: minipi-backend persistence and files/workspaces service adapters; desktop client_state/migration implementation and dedicated migration tests | API-conformant file/workspace operations and versioned client/backend records; readable original data, scoped identities, migration/rollback fixtures |
| B2-L | B1-E, B1-M | I: LocalBackend composition/public facades, metadata activation, UI SessionController/AppView and desktop bootstrap handoff | Desktop uses headless authority under unchanged local policy; dormant reads/first-prompt argv, contention/backpressure, idle release, save/close/switch and native close pass |
| B3-S | B2-L | Sessions UI worker: old UI session feature -> minipi-sessions-ui controller/view-model/views/commands/dialogs and feature tests | Session handle/event sinks compile; retained state, selection/disclosure/Markdown/scroller and subscription teardown tests preserved |
| B3-F | B2-L | Files UI worker: old UI files feature -> minipi-files-ui controller/view-model/views/drafts-store and feature tests | File handle compiles; retained editor/drafts, save/conflict/recreate, revision/close and keyboard routing tests preserved |
| B4-W | B3-S, B3-F | I: workspace UI -> minipi-workspace-ui; desktop shell/composition/settings; shared UI/theme registrations | Feature handles compose without cycles; dock/placeholder restore, two-phase switch/close, focus and shared-component tests/native actions pass |
| B5-G | B4-W | I: full local/headless acceptance, live specs/context updates and final review | All AC-B1-AC-B5; package/lifetime inventory, complete regression and native evidence accepted before P0-C |

B1-E and B1-M run concurrently against the accepted API in separate backend subtrees. B1-M owns the storage adapter implementation; I owns shared backend composition and metadata activation. B1-E does not remove UI runtime code while B1-M is running. B2-L performs the actual single-owner runtime handoff after both implementations pass.

B3-S and B3-F can run concurrently after B2-L accepts their exact shared handles. I owns cross-feature AppView/dock/shell and public facades; feature workers submit needed exports/imports and preserve internal private/test seams without broad visibility changes. B4-W follows both feature handles. It decides actual reused components from their real callers and keeps dependency direction workspace -> feature handles -> shared UI/API.

Integrate each ready B1 or B3 result independently, serialize shared registrations, then run the consuming integration gate. API/schema/handle changes pause all affected consumers for review/rebase. Roll back exact task-owned changes from the live source/data snapshot; retain migration input and partial-teardown outcomes. B5-G is the prerequisite for protocol implementation.

## Planned checks

```bash
cargo check --workspace --all-targets --locked
cargo test -p minipi-api -p minipi-backend --all-targets --locked
cargo test --workspace --all-targets --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo tree -p minipi-backend -e normal,build,dev
```

Add focused metadata/lifetime tests before moving owners and native interaction evidence after feature extraction. A headless passing test does not prove panel teardown/focus/close behavior. Restore task-owned code/data migration only from the captured baseline on failure; do not reinterpret partial teardown as rollback. No tests have been executed by this planning artifact.
