# Git handoff review

Implementation and verification are complete. Git staging and commits have not changed.

## Current constraint

The existing application scaffold, including `Cargo.toml` and the original dock source/test files, is absent from HEAD. There are 408 staged additions that predate this task. Committing whole task-touched files now would include pre-existing content and exclude required uncommitted application dependencies if the remaining scaffold were omitted.

The original staged diff remains byte-for-byte unchanged. Its path list and complete patch are available in the pre-edit backup:

- `/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-dock-baseline-x_lx1eir/status.txt`
- `/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-dock-baseline-x_lx1eir/staged.patch`

Do not stage these unrecognized changes or create a partial task commit from the current HEAD without a user decision.

## Prepared task delta

Suggested work message once the application baseline is committed separately: `refactor: isolate GPUI dock snapshot adapters in UI`.

Source and architecture paths:

- `src/workspaces/dock.rs`
- `src/ui/workspace/mod.rs`
- `src/ui/workspace/dock.rs`
- `src/ui/workspace/snapshot.rs`
- `src/ui/workspace/snapshot/tests.rs`
- `src/ui/files/panel.rs`
- `src/ui/files/service_restore_tests.rs`
- `src/ui/sessions/panel.rs` (encoder import only)
- `src/ui/sessions/panel/tests.rs` (encoder import only)
- `src/ui/app/tests/startup.rs`
- `src/ui/app/tests/workspace.rs`
- `src/persistence/tests/mod.rs`
- `src/persistence/tests/store.rs`
- `src/persistence/tests/validation.rs`
- `tests/ui_architecture.rs`

Related specs:

- `.trellis/spec/backend/workspace-dock-snapshot-contract.md`
- `.trellis/spec/backend/ui-module-guidelines.md`
- `.trellis/spec/backend/workspace-switch-contract.md`
- `.trellis/spec/backend/pi-rpc-gui-contract.md`
- `.trellis/spec/backend/index.md`

The source-only delta against pre-edit live files is `/tmp/minipi-ui-dock-task.patch`. Task planning, research, verification, and context manifests live in this task directory. Concurrent session styling/projection changes are excluded from the task delta and remain intact.

## Decision needed

Recommend manual Git handoff so the user can choose how to commit the existing scaffold and other work. The Trellis workflow's Phase 3.4 requires one confirmation before work commits, and explicitly permits manual handoff. Until the user chooses, keep the task active and leave the index unchanged.
