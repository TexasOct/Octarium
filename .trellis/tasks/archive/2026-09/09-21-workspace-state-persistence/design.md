# Workspace state and persistence foundation design

## Source of truth

The parent task's `prd.md` and `design.md` define product behavior. This child owns stable identity, dock persistence adaptation, restore validation, and background GUI-state persistence only.

## Architecture

Add an application state layer that sits between resource commands and the toolkit dock:

```text
WorkspaceController
  +-- canonical WorkspaceId
  +-- HashMap<WorkspaceTabKey, panel/resource handle>
  +-- Entity<DockArea>
  +-- WorkspaceSnapshot adapter
  +-- PersistenceCoordinator
```

`DockArea` remains the only recursive pane/tab layout model. This child must not add an application `Split/Leaf` tree.

## Identities

- `ProjectId` is derived from the canonical existing project root.
- `ProjectMetadata` stores the path identity, custom display name, and optional description in GUI metadata.
- `WorkspaceId` is stable and independent of names and project path labels. A `WorkspaceDefinition` binds one WorkspaceId to exactly one ProjectId and stores its display name.
- `WorkspaceFileId` is a normalized project-relative path validated through `WorkspaceService`.
- `WorkspaceTabKey` is `Session(SessionId)` or `File(WorkspaceFileId)`.
- The workspace registry enforces one panel/resource per logical key.
- Dock `PanelId` and `NodeId` values remain runtime-only.

Panel dump payloads use stable tagged JSON. Builders resolve the payload through the workspace controller so restoration cannot create duplicate runtimes or file buffers.

## Persistence schema

Replace metadata version 1 with `UiStateV2` version 2. Keep application appearance, theme, and locale fields in the new schema, but do not migrate old values.

The root stores ordered project registrations, ordered workspace definitions bound to projects, `active_workspace: Option<WorkspaceId>`, and snapshots keyed by stable WorkspaceId. `None` is a valid user state and remains `None` during restore. Startup may validate known snapshots, but it must not select the process current directory or create a new snapshot solely because no workspace is selected.

Each workspace snapshot stores:

- validated `DockAreaState`;
- session navigator mode, width, and visibility;
- right-side Files panel visibility and width;
- expanded project-relative file-tree paths.

It does not store editor contents, undo history, process state, requests, errors, selection, hover, drag state, or loading state.

Before dock load, validate exact outer and inner versions, canonical root, known panel payloads, unique logical keys, path containment, depth/count bounds, and serialized-size bounds. Missing but structurally valid resources remain representable as unavailable panels. Invalid state falls back to an empty center dock.

Version 1 or malformed metadata is moved aside and ignored. Pi session files and project files are never rewritten during recovery.

## Persistence coordinator

UI mutations submit cheap owned snapshots to a coalescing coordinator.

- Debounce normal updates for 300 ms.
- Keep only the latest pending snapshot.
- Run serde encoding, temporary-file creation, write, flush, `sync_all`, and atomic replacement on a worker thread.
- Return typed success/failure events to the shell.
- A failure keeps in-memory state and permits a later retry.
- Graceful application close requests one final flush after dirty files and active sessions are resolved.

`DockArea::dump` is called only after layout changes settle, never on pointer movement.

## Public contracts for later children

Expose narrow commands for:

- lookup/open/focus by `WorkspaceTabKey`;
- register/unregister retained panel/resource handles;
- encode/decode stable panel payloads;
- schedule and flush snapshots;
- validate restored file identities;
- construct unavailable resource descriptors.

Do not implement file buffers, session runtime ownership, or dock chrome in this child.

## Testing

- canonical project identity and alias convergence;
- project/workspace ownership, stable identity, and ordered registry behavior;
- file ID containment and invalid-path rejection;
- uniqueness registry and duplicate restored payloads;
- panel payload round trips and unknown kinds;
- version 2 metadata round trip, including preservation of `active_workspace = None`;
- version 1, malformed, unsupported, oversized, and invalid-layout recovery;
- coalescing/debounce behavior and background write failure;
- no unsaved text or runtime state in serialized output.

## Rollback

The child can be reverted by removing the new state/adapter modules and restoring the old metadata path. No Pi or project data migration is involved.
