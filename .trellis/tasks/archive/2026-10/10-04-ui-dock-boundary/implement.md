# Implementation plan

## Preconditions

- [x] Confirm the request and dependency direction through current source.
- [x] Capture pre-edit live files and both Git diffs outside the worktree.
- [x] Confirm baseline formatting passes.
- [x] Confirm baseline all-target compilation and tests pass (599 application tests and 10 architecture tests).
- [x] Read `research/dock-wire.md` and resolve the exact neutral serde contract.
- [x] Curate both context manifests and validate the task.
- [x] Activate the task after planning convergence under the current Goal authorization.

## Execution

1. Replace GPUI dock/panel state types in `workspaces::dock` with neutral serde snapshot types. Retain validation and existing restore assertions; change pixel fixtures to plain persisted sizes.
2. Add `ui::workspace::snapshot` as the narrow GPUI bridge, including explicit conversions and the GPUI panel encoder. Move live capture behavior to the UI boundary if it has a real caller.
3. Change `WorkspaceDock` load/dump entry points to neutral snapshots. Preserve the live-placeholder reconstruction path and installed-layout atomicity.
4. Update production panel imports and all saved snapshot fixtures. Keep panel dump assertions on actual GPUI types.
5. Add wire-compatibility and architecture regression coverage. Preserve every existing behavior assertion.
6. Have the independent check agent review the complete task diff against the live baseline and task/spec contracts. Fix task-owned findings.
7. Update the relevant backend specs with the resulting ownership, API, and compatibility contract.

## Validation

Run focused coverage while integrating:

```sh
cargo test workspaces::dock
cargo test persistence
cargo test ui::workspace
cargo test ui::files::service_restore_tests
cargo test ui::app::tests
cargo test --test ui_architecture
```

Run final quality gates after the complete extraction:

```sh
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
```

Keep full command logs outside the worktree and record results in `verification.md`. If a final check fails outside this task's scope, reproduce it on the pre-edit live baseline before classifying it as pre-existing.

## Finish

- [x] Match each PRD acceptance criterion to actual source/test evidence.
- [x] Confirm unchanged dependency manifests and preserved pre-existing work against the backup.
- [x] Record specification-review outcome and completed validation.
- [x] Prepare the commit-scope review in `commit-review.md` without including pre-existing work.
- [ ] Resolve the user's Git handoff choice before committing or treating the Trellis commit step as skipped.
- [ ] Report the resulting module boundary, validation, and any remaining limitation.
