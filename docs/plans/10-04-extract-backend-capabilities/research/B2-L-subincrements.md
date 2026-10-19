# B2-L sub-increment re-scope

Recorded 2026-10-09 by the parent session. The original B2-L work package asked
for the backend service surface, the desktop bootstrap/migration activation and
the UI driver swap in one pass. That is not a bounded pass, so B2-L is split into
three named sub-increments. Each lands on its own and is checked before the next
starts.

## Results so far

- `check-B1` (independent acceptance of the delivered B1-E `RuntimeService` and
  the B1-M file/workspace adapters plus split migration): PASS.
- B2-L1 (partial, landed): `LocalBackend` now composes real registry commands
  (`Register/Update/RemoveProject`, `Register/Update/RemoveWorkspace`) over the
  workspace registry adapter, each persisting durably before republishing through
  the `EventHub` revision barrier, plus `Command::SaveFile` over the file service
  adapter with generation advancement and stale-save refusal. Four new backend
  integration tests. `cargo test -p minipi-backend --all-targets` 216 passed / 0
  failed (was 212); strict Clippy and fmt exit 0; `minipi-api` 14/0 and
  `minipi-domain` 14/0; `Cargo.lock` external source/checksum lines byte-identical
  to base `8c659c5`. Evidence under
  `/Users/texas/Workspace/.minipi-ui-recovery/b2-l-evidence/`.

## Sub-increments

- B2-L1 backend service surface: complete every remaining operational
  `Command`/`Query` arm over `SessionResource` and the existing services.
  Submitting the still-`Unsupported` set in the delivered code:
  `Command::{CreateSession, Prompt, RenameSession, Settings, ClearQueue,
  StopWork, ReleaseSession, Prepare/Cancel/CommitSessionClose,
  RespondToExtension, Archive/RestoreSession, Prepare/Approve/Cancel/CommitWorkspaceRelease,
  FlushPersistence}` and `Query::{DiscoverSessions, History, Settings,
  ValidateWorkspaceRelease, WorkspaceReleaseProgress}`. Backend only. Needs a
  per-session `SessionResource` map, the settings stage machine, session
  catalog/history cursor, archive store, release-token registry, and a
  persistence owner in `LocalBackend`.
- B2-L2 desktop bootstrap + client persistence + reversible migration activation
  in the live open path: `crates/minipi-backend/src/app/services.rs` owns the
  `BackendId` and split store paths, `shell/persistence.rs` and
  `AppView::apply_startup_metadata` construct `LocalBackend` with a
  desktop-owned worker thread and validate the activated
  `(backend-state-v1, client-state-v4)` pair before hydration, `apps/minipi-desktop`
  and `app/bootstrap.rs` tie the worker lifetime to the application. The original
  v3 document and `drafts-v1` stay as rollback input; no cwd fallback.
- B2-L3 UI driver swap: `crates/minipi-ui/src/ui/sessions/controller*`,
  `ui/shell/close.rs` and `ui/workspace/switch.rs` move onto
  `Backend::{command, query}` plus subscriptions, keeping the staged
  prepare/approve/validate/cancel/commit ordering and exact release receipts, and
  preserving all 216 controller/app assertions with a test move inventory.

## Rules for each pass

One writer and one Cargo process. B2-L1 touches `crates/minipi-backend` only;
B2-L2 and B2-L3 touch `minipi-ui`/desktop and must treat the concurrently edited
UI files (`theme.rs`, `ui/workspace/dock*`, `ui/sessions/panel*`, `sidebar.rs`,
`ui/shell/layout.rs`, `ui/workspace/navigator.rs`, `i18n/**`) as external:
re-read before writing, make the smallest scoped change, never revert them.
B2-L is accepted only when the desktop actually runs on `LocalBackend` and the
real Rust/TestPlatform suite passes (the B2-L3 gate).

## B2-L3 decision: deferred (blocked on an API extension or the B3/B4 move)

Recorded 2026-10-09 by the parent after the B2-L3 writer stopped per the
no-fabrication rule. No source was changed for B2-L3.

A faithful `ApiRuntime` cannot be built from the current `minipi-api` surface:

1. There is no caller-side Start. `RuntimeService::open` sets `generation: None`
   and a real generation appears only after the backend worker finishes a lazy
   `start_selected`; a `SessionRuntime::start_selected -> Result<u64>` impl would
   have to invent a generation.
2. The startup seed reads cannot bridge. `attach_started_runtime` seeds
   `get_state` + `get_entries` and expects `RpcResponse` events back through
   `poll()`. Reproducing those from typed `QueryResult::Session`/`History` means
   manufacturing `RpcResponse`/`DecodedRecord` envelopes, which is forbidden;
   routing typed `BackendEvent::SessionChanged(SessionSnapshot)` instead is the
   snapshot/subscription re-architecture reserved for B3/B4.
3. Type-level conflict with "zero test edits": controller tests need
   `SessionController<FakeRuntime>` with concrete `controller.runtime` field
   access, app tests construct `SessionController<RuntimeSupervisor>` at eight
   sites, and one `AppView` field cannot hold all three concrete types without
   editing tests or erasing `R`.

So the task's B2-L3 cannot satisfy both "production drives `Backend`" and
"every original assertion unchanged" as written. Two honest routes remain:

- Extend `minipi-api` with `Command::StartSession { session, selection }` and a
  typed session-update that the controller consumes through
  `snapshot_subscribe`, then re-architect the controller's poll/projection and
  relocate the controller tests with an explicit inventory. This needs an
  explicit API/contract sign-off.
- Fold the driver swap into B3/B4, where the feature-handle move already
  reorganizes the controller; keep every existing test until then.

The B2 "no second authority remains" acceptance is therefore unmet: the live
path still builds `SessionController` over `RuntimeSupervisor` and still holds
`UiStateV3` as saved state. `implement.md` keeps B2-L unchecked. The backend
service surface (B2-L1) and the desktop bootstrap/migration activation (B2-L2)
are delivered and verified.
