# Move GPUI dock integration into UI

## Goal

Keep workspace snapshots independent of GPUI Kit and move live dock adapters into the UI module without changing persisted layouts.

## Requirements

- R1: Remove GPUI Kit types and imports from `src/workspaces/dock.rs`, including its tests. Keep workspace snapshot validation and resource descriptors usable without importing UI.
- R2: Place GPUI dock capture, conversion, and panel construction in `src/ui/workspace/`, with visibility restricted to actual UI callers.
- R3: Preserve the existing v3 workspace metadata JSON format, dock version, recursive splits, tab order, active indexes, split sizes, and unknown panel payloads. Existing saved metadata must load without a migration.
- R4: Preserve restore validation, path containment, duplicate-tab detection, unavailable-resource reporting, and mounted-layout behavior on invalid input.
- R5: Preserve unrelated changes in the dirty worktree. Keep this refactor limited to the dock boundary and its consumers, tests, and relevant guidelines.

## Acceptance Criteria

- [x] AC1 (R1, R2): Workspace and persistence modules contain no GPUI Kit or UI imports; live GPUI dock adapters live under UI.
- [x] AC2 (R3): Compatibility tests prove neutral snapshot dock types serialize and deserialize the current GPUI JSON shape, and conversions preserve nested layouts and arbitrary unknown panel payloads.
- [x] AC3 (R4): Existing workspace, persistence, recursive dock restore, and workspace switching tests retain their assertions and pass.
- [x] AC4 (R1, R2): An architecture regression prevents GPUI Kit and UI dependencies from returning to the workspace/persistence boundary.
- [x] AC5 (R5): All task edits can be compared with a pre-edit live-source snapshot; unrelated staged and unstaged work remains intact.
- [x] AC6: Formatting, all-target compilation, Clippy with warnings denied, and all-target tests pass, or any pre-existing failures are reproduced on the pre-edit baseline and documented.

## Background and constraints

- `WorkspaceSnapshot` is consumed by persistence and workspace mount/restore code as well as UI. Moving the entire module into UI would reverse the service dependency direction.
- GPUI owns live layout geometry. Persisted layout data does not introduce a second live layout owner.
- The requested outcome is a structural refactor with no visible behavior change.
- Task creation and planning were approved by the user's "开始规划" message. The subsequent active Goal instructs autonomous implementation and verification; it authorizes continuing after the planning artifacts are complete.

## Out of scope

- Changing the persisted schema version, layout behavior, pane interaction, resource lifecycle, or product styling.
- Moving persistence, workspace identities, file containment, or validation into UI.
- Upgrading dependencies or cleaning up unrelated worktree changes.
