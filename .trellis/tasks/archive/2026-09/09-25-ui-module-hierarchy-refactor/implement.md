# UI module hierarchy implementation plan

## Sequence

1. Establish baseline
   - Record current test/build status before restructuring.
   - Capture existing module boundaries, public paths, tests, and feature ownership.
   - Keep the current `crate::ui::open_app(cx)` callable throughout.

2. Create the UI facade and extract shell boundaries
   - Convert the current monolithic `src/ui.rs` implementation into `src/ui.rs` plus `src/ui/` children, following the established `src/file/mod.rs` pattern.
   - Extract launch/window options and close-handler registration, then chrome, background event handling, persistence coordination, and close sequencing.
   - Extract file surface and workspace switch coordination into workspace modules.
   - Leave `AppView` as composition/orchestration rather than a home for unrelated helpers.

3. Decompose session features
   - Split session sidebar and catalog presentation from app composition.
   - Split `session_controller.rs` into command routing, runtime polling, lifecycle, and response projection modules, preserving one controller owner and generation checks.
   - Split `session_panel.rs` into transcript, row rendering, composer, activity/status, and extension interaction modules while preserving the dock-facing panel boundary.
   - Split `session_resource.rs` only where cohesive state-machine boundaries are visible; retain its GPUI-independent contract.

4. Consolidate genuine shared components
   - Search for repeated status, notice, and control implementations across UI features.
   - Move only multi-consumer widgets with stable contracts to private `ui::components`; keep one-off widgets in their feature module.
   - Add `test_support` only for genuinely repeated fixtures; keep shell integration tests at the shell/app boundary.

5. Publish and apply conventions
   - Add `.trellis/spec/backend/ui-module-guidelines.md` with the final tree, responsibilities, visibility rules, dependency direction, shared-component criteria, test placement, and file cohesion guidance.
   - Update `.trellis/spec/backend/index.md` to include the new guideline.
   - Document that large files should be split by cohesive responsibility and that no numeric line threshold substitutes for cohesion.

6. Verify and review
   - Run formatting, compile, lint, and test checks after each extraction batch and at the end.
   - Compare behavior-sensitive shell, persistence, close, workspace switch, session runtime and panel tests against baseline.
   - Review public API stability, accidental visibility expansion, cyclic dependencies, and target tree accuracy.

## Validation commands

Use the repository's pinned toolchain and project scripts where applicable. Required checks:

```bash
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
```

Run focused UI/session tests during extraction using the relevant Cargo test filters. Perform manual native window chrome checks on supported platforms because platform controls and drag regions have OS-specific behavior. If the repository's supported target/toolchain makes a listed command unavailable, record the exact limitation and run the closest supported equivalent.

## Risk points and safeguards

- GPUI derives and trait impls may rely on module-local imports or visibility. Move complete impl blocks and their direct helpers together, then compile immediately.
- `AppView` fields currently couple shell, workspace and session coordination. Introduce narrow methods or typed callback/sink contracts rather than making fields broadly visible.
- Session runtime generations, Stop/End ordering, close deadlines and wake coalescing are behavior-sensitive. Preserve existing tests and event sequencing.
- Snapshot restore and final persistence flush ordering must remain unchanged.
- Reusable-component extraction can create reverse dependencies. Keep shared components feature-agnostic and private to `ui`.
- Existing working tree contains unrelated uncommitted changes. Stage and review only task-owned files; do not reset, overwrite, or include unrelated changes.
- Baseline reinspection and recovery identify 6,607 lines in the original `src/ui.rs`, not the earlier 6,447-line observation. The approved `design.md` hierarchy remains authoritative. The existing 187 named UI tests must survive the migration; compare names and assertions against the recovered original and child-file snapshots.
- `tests/ui_architecture.rs` guards the facade, required responsibility branches, absence of legacy flat paths, test-fixture-only `include!` exception, and shared-component dependency direction. These checks supplement behavior tests; directory existence alone is insufficient.
- The final implementation tree and its reasons are recorded in `design.md` and `.trellis/spec/backend/ui-module-guidelines.md`. It includes `sessions/commands.rs` for shell/controller sinks, `sessions/controller/backend.rs` for the injected runtime boundary, `sessions/status.rs` for session-only badges, and `test_support/performance.rs` for test-only counters. `test_support/files.rs` is omitted because the file fixtures have only app-integration consumers and remain in `app/tests.rs`.
- The final shared-components review moved session-only status badges into `sessions/status.rs` and shell-only notice framing into `shell/notices.rs`. `components/controls.rs` remains shared because shell, workspace, and sessions all consume its compact outlined action.
- Keep an immutable pre-edit source snapshot outside the worktree. Undo only task-owned edits; never restore a staged or HEAD version over pre-existing unstaged work.

## Rollback points

Each extraction batch should be independently revertible. If a batch causes behavior or test regressions, restore that batch's module movement before proceeding; do not combine structural extraction with feature behavior changes.

## Review gates before implementation

- User approved the final planning summary with “开始”; the task is `in_progress`.
- The user subsequently clarified that implementation must strictly follow `design.md`.
- Sub-agent context manifests contain real spec entries. Code implementation and architecture-test work have separate file ownership.
