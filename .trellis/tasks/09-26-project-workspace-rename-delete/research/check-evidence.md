# Check evidence

## Scope and baseline

Reviewed the task PRD/design/implement artifacts and all entries in `check.jsonl`, plus the `humanizer` and `trellis-check` skills. The shared checkout contains extensive concurrent changes. The task's UI source and workspace test files were already dirty before this check. There is no captured task-only pre-edit baseline or complete implement-agent diff for these files; `git diff --cached` contains earlier edits and cannot establish ownership. I reviewed current behavior and did not reset or rewrite whole files. No changes were staged and no commit was made.

## Findings

- Rename callbacks use supplied-window `WeakEntity::update` for both Project and Workspace; inline editor calls `select_all` after focusing. The existing regression test drives both actual row menus, checks invalid input retention, submits/cancels, and reloads persisted names.
- Active-removal cancel test verifies selection, pending state, editor resources, active running session, and untouched workspace files. Active removal completion verifies metadata persistence and workspace/snapshot clearing.
- Project menu -> confirmation dialog -> Cancel is covered end to end by `project_remove_dialog_cancel_keeps_metadata_and_selection`. The GPUI alert dialog uses a dispatch anchor and the current test support does not expose its default OK button as a clickable selector in this window; simulated Enter also did not invoke the callback. I therefore verified the positive cascade through `remove_project` in an isolated fixture, not through the dialog's OK button. The changed `on_ok` callback still lacks a passing UI regression test.
- `project_removal_cascade_preserves_unrelated_data_and_storage` verifies an unrelated Project/Workspace/snapshot remain after a confirmed-model cascade and persisted reload, and it checks project directory, Pi-history sentinel and `DraftStore` sentinel survive. Confirmation-button activation remains the missing link for this evidence.

## Commands

- `cargo test navigator_row_rename_validates_persists_and_cancels --lib -- --test-threads=1`: PASS (1 test).
- `cargo test confirmed_active_project_removal_commits_after_resource_release --lib -- --test-threads=1`: PASS (1 test).
- `cargo test active_project_removal_session_cancel_keeps_dirty_files --lib -- --test-threads=1`: PASS (1 test).
- `cargo test removing_project_cascades --lib -- --test-threads=1`: PASS (1 test).
- `cargo fmt --all -- --check`: PASS.
- `git diff --check`: PASS.
- `cargo check --all-targets`: PASS (existing dead-code warnings and future-incompatibility notice).
- `cargo test project_removal_cascade_preserves_unrelated_data_and_storage --lib -- --test-threads=1`: PASS (isolated direct cascade; asserts unrelated registry entries and project/Pi-history/draft sentinels remain).
- `cargo test project_remove_dialog_cancel_keeps_metadata_and_selection --lib -- --test-threads=1`: PASS (menu -> dialog -> Cancel leaves metadata and resources unchanged).
- Positive menu -> dialog -> OK remains unverified because dialog action dispatch is not addressable by the current click helper; an attempted test failed. Do not claim the dialog OK path is covered.

No full suite was run. Manual/native interaction was not performed. AC2 metadata isolation and AC3 existing cancel/atomicity evidence were reviewed; AC1 rename path is covered. Positive dialog confirm flow and AC4 Pi-history/draft-sentinel preservation remain uncovered, so this check is REWORK rather than PASS.
