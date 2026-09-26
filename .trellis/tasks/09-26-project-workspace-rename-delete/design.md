# Project and workspace rename and removal design

## Boundaries

Keep Project/Workspace row rendering, menu actions, rename state, and delete orchestration in `src/ui/workspace/navigator.rs`. Keep atomic registry validation and cascade mutation in `src/persistence/validation.rs`. Keep active workspace preparation, draft capture, session release, commit, and cancellation in `src/ui/workspace/switch.rs`. Add UI integration coverage in `src/ui/app/tests/workspace.rs` and metadata invariants in `src/persistence/tests/validation.rs` as needed.

## Rename flow

The row ellipsis menu is the public user entry point. Both existing Rename callbacks must switch from `WeakEntity::update_in` to `WeakEntity::update` while using the callback-provided `window`; the locked GPUI source shows `update_in` fails while the window is already being updated, and the callbacks discard that error. `begin_row_rename` then creates the existing `RowRename`, prefilled with the current name. Focus is set before popup dismissal, and source tracing indicates popup and enclosing popover preserve focus moved to the editor; no deferred-focus change is justified without a runtime regression. Select the prefilled text so direct typing replaces it. Retain the existing validation and `schedule_candidate_metadata` persistence path. Verify Enter, Escape, save/cancel controls, duplicate/invalid name feedback, and persistence failure retain expected behavior. Avoid rewriting already-working model or persistence paths.

UI tests must activate Rename from each actual row menu, verify the corresponding inline input is rendered, and exercise submit/cancel. Existing direct-begin tests may remain for focused state coverage but are insufficient as the only entry-path test.

## Project removal flow

The confirmation dialog remains the explicit user decision. If the Project owns the active Workspace, continue through the current workspace switch state machine: prepare session release, capture dirty editor drafts, release resources, select no Workspace, then apply `remove_project_with_workspaces` as one validated metadata candidate. If inactive, apply the same metadata cascade directly. A cancellation must leave metadata, current selection, editor resources, and sessions intact and clear any pending operation. Persistence failure must not publish a partial Project/Workspace cascade.

`remove_project_with_workspaces` remains the metadata boundary. It removes Workspace definitions, ordering, snapshots and active selection in the candidate state. It must not delete the filesystem project root, Pi session JSONL, or draft store content.

## Risks and compatibility

- Popup menu dismissal/focus ordering should preserve focus moved to the new editor per locked source. Still verify actual menu typing without refocus in UI tests; only add focus deferral if the test fails.
- Workspace switch close behavior uses draft capture, not an individual Save/Discard prompt. Preserve that established safety contract and its cancel/session-release semantics. Existing session cancellation test is the relevant safety path.
- The checkout contains concurrent modifications in the same UI/test files. Restrict edits to task-owned blocks and compare exact current source before patching; do not restore whole files.

## Rollback

Revert only changes introduced for menu-to-rename integration/tests or cascade-removal cancellation fixes. Keep existing metadata cascade and resource-release implementation intact unless a focused regression proves it defective.
