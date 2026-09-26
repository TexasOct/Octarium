# Check evidence

## Scope and baseline

Reviewed the task PRD/design/implementation artifacts and check manifest. The shared checkout contains extensive concurrent changes; the UI source and workspace test files were already dirty before this task. There is no task-only pre-edit baseline, and staged changes cannot establish ownership. No broad reverts or commits were made.

## Findings

- Rename callbacks use supplied-window `WeakEntity::update` for Project and Workspace. The row editor selects the prefilled name. The regression test drives actual menus, immediate typing, submit, cancel, validation, and persistence.
- Active-project cancellation retains selection, editor resources, running session, and dirty files. Successful active removal persists the cascade.
- `AppView::render` omitted `Root::render_dialog_layer`, so `window.open_alert_dialog` only registered an invisible alert. `has_active_dialog` passed without any rendered dialog controls. The layer is now included in the root render tree.
- `project_remove_menu_opens_visible_confirmation_dialog_and_cancel_preserves_state` drives the Project menu, asserts visible OK/Cancel controls, then cancels and verifies state is retained.
- `project_remove_menu_confirms_and_cascades_workspace_metadata` drives the Project menu, asserts visible dialog controls, clicks OK, and verifies persisted removal of the Project and its Workspace metadata. This fixture uses no active mount so it exercises the direct cascade branch.
- `project_removal_cascade_preserves_unrelated_data_and_storage` confirms unrelated Project/Workspace/snapshot records remain and project directory, Pi-history sentinel, and DraftStore sentinel survive.

## Verification

- `cargo test project_remove_menu_opens_visible_confirmation_dialog_and_cancel_preserves_state --lib -- --test-threads=1`: PASS.
- `cargo test project_remove_menu_confirms_and_cascades_workspace_metadata --lib -- --test-threads=1`: PASS.
- `cargo test project_removal_cascade_preserves_unrelated_data_and_storage --lib -- --test-threads=1`: PASS.
- `cargo test active_project_removal_session_cancel_keeps_dirty_files --lib -- --test-threads=1`: PASS.
- `cargo test confirmed_active_project_removal_commits_after_resource_release --lib -- --test-threads=1`: PASS.
- `cargo test navigator_row_rename_validates_persists_and_cancels --lib -- --test-threads=1`: PASS.
- `cargo test removing_project_cascades --lib -- --test-threads=1`: PASS.
- `cargo fmt --all -- --check`: PASS.
- `cargo check --all-targets`: PASS with existing dead-code warnings and dependency future-compatibility notice.
- `git diff --check`: PASS.
- LSP diagnostics on changed Rust files: no findings.

The full test suite and manual native interaction were not run. Dialog visibility and positive OK activation are now covered by UI tests.