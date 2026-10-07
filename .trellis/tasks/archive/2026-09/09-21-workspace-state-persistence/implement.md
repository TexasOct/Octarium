# Workspace state and persistence foundation implementation plan

## Preconditions

- Read the parent `prd.md`, `design.md`, and this child's `prd.md` and `design.md`.
- Re-read `src/persistence.rs`, `src/workspace.rs`, `src/ui.rs`, and active theme/i18n changes immediately before editing.
- Do not start files/editor, session extraction, or custom dock rendering in this child.

## Checklist

1. Add canonical Project identity and metadata, stable Workspace identity/definition bound to a Project, file identity, and workspace-scoped tab identity with serialization and tests.
2. Add ordered project/workspace registry validation, the logical workspace-scoped open-tab registry, and stable panel payload codec.
3. Add a workspace snapshot adapter around `DockAreaState`; do not add a second recursive tree.
4. Define the versioned project/workspace registry metadata, preserve optional `active_workspace` including `None`, and implement the exact legacy-reset path.
5. Implement validation for project/workspace references and order, versions, payload kinds, duplicate keys, path containment, layout bounds, and serialized size.
6. Implement unavailable resource descriptors for safe restoration by later children.
7. Add `PersistenceCoordinator` with 300 ms coalescing, background atomic writes, typed completion events, retry behavior, and final flush.
8. Remove synchronous persistence calls from state operations touched by this child without changing unrelated product behavior.
9. Add focused tests, then run full persistence and workspace regressions.

## Validation

```bash
cargo fmt --check
cargo check
cargo test persistence
cargo test workspace_state
cargo test
cargo clippy --all-targets -- -D warnings
```

Run LSP diagnostics on every changed Rust file and `task.py validate` before completion.

## Review points

- `DockArea` is the only layout source of truth.
- Old metadata is never partially mapped into version 2.
- A valid unselected state remains `active_workspace = None`; startup does not infer or mount the process current directory.
- No unsaved buffer or runtime state is serialized; every workspace snapshot and resource identity is scoped to its stable WorkspaceId.
- No file flush or `sync_all` occurs on the UI thread.
- Existing Pi transcripts and project files remain untouched.

## Verification status

The current implementation has passed independent `trellis-check` review. It
covers stable workspace/tab identities, version 2 metadata and restore
validation, `active_workspace = None`, selected-workspace resolver construction,
legacy/corrupt quarantine, and the bounded final flush on application close.
The same validated resolver is used for restore and UI mounting; an unavailable
selected root is retained without falling back to the process directory.

Latest full-scope evidence on the integrated working tree:

- `cargo fmt --check`: passed.
- `cargo check --all-targets`: passed.
- `cargo test`: 219 passed, 0 failed, including two new quarantine/write-permission regression tests.
- `cargo clippy --all-targets -- -D warnings`: passed.
- LSP diagnostics on `src/workspace_state.rs`, `src/persistence.rs`, `src/ui.rs`, and `src/ui/files_pane.rs`: no errors or warnings.
- `task.py validate .trellis/tasks/09-21-workspace-state-persistence`: passed.

The previous GPUI `test` attribute shadowing issue was reviewed and fixed.
Native window interaction checks and a non-Unix target build remain unverified;
these are integration checks rather than known code defects.

Commit is deferred to the parent integration task because the repository's
initial GPUI application, sibling-task work, and this child are staged as the
same set of newly added files. A child-only commit cannot be constructed
without including unrelated active work. The verified child remains available
as the stable dependency for the next implementation child.
