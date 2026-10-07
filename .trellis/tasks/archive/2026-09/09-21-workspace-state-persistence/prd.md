# Build workspace state and persistence foundation

## Archive disposition: merged

This task was administratively archived into `09-25-workspace-project-registry`. This does not claim the unchecked acceptance items below are complete. Current requirements and regression obligations are in `.trellis/tasks/09-25-workspace-project-registry/prd.md`, its design/implementation plan, and `research/foundation-consolidation.md`. The former parent is `09-21-workspace-multi-pane-interaction`; the merged task was removed from its active child list to avoid counting this transfer as completed delivery. The original requirements and historical checkmarks below are retained as evidence.

## Goal

Establish the application-owned workspace state model and a new persistence format that can represent tabs, recursive panes, editor metadata, and files-tree expansion without reading legacy state into the new model.

## Background

- Parent requirement source: `.trellis/tasks/09-21-workspace-multi-pane-interaction/prd.md`.
- This is the first implementation child. The files/editor, session lifecycle, and recursive pane tasks depend on its stable state contracts.
- The existing UI persistence format is intentionally discarded rather than migrated.

## Requirements

- Define stable identities for a Project (canonical existing directory plus app-owned display metadata), a Workspace (stable named workset bound to one Project), and workspace-scoped session/file tabs.
- Use the locked GPUI `DockArea`/`PaneTree` as the only recursive layout source of truth; do not maintain a parallel application-owned pane tree.
- Enforce one logical session or file tab per workspace.
- Represent file editor metadata separately from live buffer contents so unsaved text is not written to workspace metadata.
- Define stable application tab identities and an adapter that maps them to dock `Panel` entities without treating runtime `PanelId` or `NodeId` values as persistent identity.
- Replace the old persistence schema with a new versioned root that stores ordered Project metadata and Workspace definitions, selected workspace, and a separate validated `DockAreaState` snapshot per Workspace, including Files panel state, expanded paths, navigator state, and application preferences selected by the final design.
- Model the selected workspace as optional. A valid persisted `active_workspace = None` must remain unselected during startup restore and must not be replaced implicitly with the process current directory.
- Validate the application schema version and every dock panel payload before calling `DockArea::load`.
- Ignore or quarantine legacy, malformed, and unsupported persisted data without partial hydration.
- Validate persisted paths against the workspace root before restoring them.
- Keep application identity, validation, and persistence logic independent of GPUI render methods so they can be unit tested without opening a window.

## Acceptance Criteria

- [ ] Model tests cover separate Project/Workspace identities, persistent exclusive session ownership, tab identity, payload encoding, and restore validation.
- [x] Persistence adapter tests cover valid dock round trips, duplicate logical tabs, unknown panel kinds, invalid paths, unsupported versions, and empty-root restoration.
- [x] The application does not introduce a second recursive layout tree alongside `DockArea`.
- [ ] Version 3 metadata round trips preserve `active_workspace = None`, or restore the selected Project/Workspace relationship, exclusive session membership, layout, open tabs, Files panel state, expanded directories, and geometry without cross-workspace leakage.
- [ ] Legacy versions 1 and 2, corrupt records, and unsupported metadata are preserved in quarantine before loading unselected defaults. Failed quarantine forbids overwriting the original.
- [x] Restored file paths cannot escape the workspace root.
- [x] Unsaved editor contents and live Pi runtime state are absent from persisted workspace metadata.
- [x] Existing Pi session transcript files are not modified by the new persistence layer.

## Out of Scope

- Rendering tabs, panes, the files tree, or editor controls.
- Starting or supervising Pi runtime processes.
- Migrating values from the old UI metadata format.

## Notes

- Previous verification covered the path-keyed version 2 model. New Project/Workspace acceptance items above require fresh version 3 evidence.
- The approved fixed parallel interface is recorded in `.trellis/tasks/09-25-workspace-project-registry/research/parallel-contract.md`. The registry writer implements this foundation extension; UI work may proceed against those signatures, but integrated acceptance waits for both writers and full verification.
