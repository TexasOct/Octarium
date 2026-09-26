# Implementation plan

1. Change both Rename popup callbacks to use `WeakEntity::update` with the callback-provided `window`. The locked GPUI source indicates `update_in` fails because the window is already on the update stack and the errors are ignored. Add UI tests that select Rename from each actual row menu. Verify keyboard input works immediately after dismissal, with no corrective click.
2. Preserve the existing inline editor, validation, metadata candidate scheduling, Enter/Escape behavior, and error retention. Select the prefilled name on entry so direct typing replaces it. Cover actual menu entry, successful save, cancellation, and duplicate/invalid-name feedback. Do not add deferred focus unless a test demonstrates a dismissal regression.
3. Verify Project deletion menu confirmation and cascade semantics. Retain the current project metadata cascade and active-workspace safety flow. Refine the existing session-close-cancel test to assert pending removal/switch state, Workspace selection, dirty editors, and active session remain intact. Do not model this as a per-file close-dialog cancellation; workspace switch captures drafts.
4. Confirm persistence and non-deletion invariants: reload saved metadata; assert the project directory remains. Pi session history and drafts are outside the metadata cascade; use existing test evidence or add focused assertions only if the relevant fixture is already available.
5. Run focused UI/persistence tests, formatting, and relevant project checks. Avoid broad changes in concurrently modified files.

## Validation

- `cargo test navigator_row_rename --lib`
- `cargo test active_project_removal --lib`
- `cargo test removing_project_cascades --lib`
- `cargo fmt --all -- --check`
- `cargo check --all-targets`
- `git diff --check`
- Run UI tests serially if GPUI frame/background timing is unstable; report pre-existing failures distinctly.

## Review gates and rollback

- Use source-researched fix for the menu callback's invalid `update_in`; verify it with actual menu-driven UI tests. Popup dismissal focus is expected to be preserved; defer focus only if those tests fail.
- Keep edits scoped to navigator rename/removal, switch cancellation if evidence warrants it, and the corresponding tests.
- If a change breaks persistence or resource-release invariants, revert only the task-owned hunk and preserve unrelated working-tree modifications.
