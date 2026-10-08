# Workspace switching and retained resources

## 1. Scope

Use this contract when changing workspace selection, file/session close coordination, saved dock restoration, or session catalog discovery. Native-window close and product tab close remain separate flows.

## 2. Interfaces

- `FilesSurface::{begin_close_batch, next_batch_close, batch_close_approved, close_batch_cancelled, cancel_close_batch, validate_close_batch, commit_close_batch}` coordinate retained file resources.
- `SessionController::{prepare_workspace_switch, approve_workspace_switch, cancel_workspace_switch, validate_workspace_switch, commit_workspace_switch, workspace_release_progress}` use a switch token and captured runtime generation.
- `WorkspaceDock::load(DockSnapshot, window, cx)` converts neutral saved data inside UI and translates the validated center tree to GPUI `DockLayout` using retained entities and payload-preserving placeholders. [Workspace Dock Snapshot](./workspace-dock-snapshot-contract.md) defines the wire and conversion contract.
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

Run the full workspace formatter, locked/offline all-target check/tests and strict Clippy commands in [Directory Structure](./directory-structure.md). Root commands without `--workspace` select only the default desktop member.

Regression coverage includes file batch Discard/Cancel, save completion retention, edit invalidation, session preflight and exact acknowledgements, later-session cancellation after file approvals, outgoing snapshot capture, target preferences, recursive placeholder replacement, and stale catalog rejection. Native window interaction and unavailable-panel Retry/Remove require separate visual/product checks; passing unit tests does not establish those behaviors.

## 7. Wrong and correct sequence

Wrong: close file A, stop session B, ask about C, then try to undo earlier teardown if C is cancelled.

Correct: prepare all owners, collect decisions while retaining resources, validate every approval, capture the snapshot, commit, wait for exact release acknowledgements, then select and mount the target.
