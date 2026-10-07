# Dock snapshot and UI boundary

## Ownership

`workspaces::dock` owns the persisted workspace snapshot, structural validation, and restore descriptors. These contracts use standard Rust values, serde, and existing domain identities. They must not import GPUI Kit or UI.

`ui::workspace::snapshot` owns conversion between the persisted dock tree and GPUI Kit's dock state. It also owns GPUI panel construction and live dock capture. This module is visible within `crate::ui` and does not depend on file/session panel implementations, avoiding a cycle with `ui::workspace::dock`.

`WorkspaceDock` remains the sole owner of the mounted recursive GPUI dock. The persisted tree is a snapshot, not a second mutable layout controller.

## Data flow

Saving: live `DockArea` dump in UI -> explicit neutral snapshot conversion -> existing workspace validation -> existing metadata persistence.

Restoring: existing metadata decoding -> existing neutral structural/resource validation -> neutral dock state passed to `WorkspaceDock::load` -> explicit GPUI conversion in UI -> existing recursive `DockLayout` construction and retained-panel registration.

Unknown leaves keep their complete `serde_json::Value`. File containment, logical identities, unavailable-resource reasons, and duplicate detection stay with their existing owners.

## Wire contract

Introduce crate-owned `DockSnapshot`, `PanelSnapshot`, and `PanelSnapshotInfo` in `src/workspaces/dock.rs`. Match the installed dependency's serde field names, enum representation, defaults, and optional fields exactly, as documented in `research/dock-wire.md`. Use `f32` for persisted pixel sizes and retain the current numeric axis encoding. Represent side dock fields with neutral data matching the dependency; side docks remain unsupported by workspace validation.

The installed definitions are reexported from `gpui-base 0.6.4`. Use externally tagged `stack`, `tabs`, and `panel` variants. Keep version defaulting to `None` and serializing as null, but omit absent side docks. Required panel/container/side fields remain required; ignore extra dock-struct fields as upstream does. Use `SideDockSnapshot { panel, placement, size, open }` and all four `DockSidePlacement` variants, including center. Preserve mismatched side placements and invalid numeric geometry during direct conversion; validation keeps rejecting unsupported layouts.

Add a neutral panel-payload constructor for workspace/persistence fixtures. Keep the GPUI-returning `encode_panel_state` helper only in UI. Use explicit field/variant conversions instead of serializing to JSON and decoding back during UI operation. Preserve all fields, order, sizes, indexes, and unknown payloads in both directions.

`WorkspaceDock::dump` returns the neutral dock snapshot for UI persistence consumers. `WorkspaceDock::load` accepts that snapshot and converts once before existing layout reconstruction. Internal live-placeholder rebuilding continues to use the live GPUI dump so resource arrival does not undo an intervening drag.

Remove GPUI-bearing methods from `WorkspaceSnapshotAdapter`. Retain its pure validation entry points. Place live snapshot capture at the UI boundary and have it call the existing structural validator. Avoid retaining an unused public adapter API solely to mirror the old method.

The old `WorkspaceSnapshotAdapter::capture` has no callers. Remove it; the existing shell capture path already uses `WorkspaceDock::dump` and `UiStateV3::update_snapshot` to capture and validate. Do not add an unused replacement helper.

## Change boundary

- `src/workspaces/dock.rs`: neutral data, unchanged validation, neutral test fixtures.
- `src/ui/workspace/snapshot.rs` and `src/ui/workspace/mod.rs`: UI bridge, GPUI panel encoder, wire compatibility tests.
- `src/ui/workspace/dock.rs`: neutral load/dump boundary, retained recursive restore tests.
- File and session panel modules: import the GPUI panel encoder from UI.
- Persistence tests and UI snapshot fixtures: use neutral layout values where they construct saved metadata; use GPUI values only for live panel dump assertions.
- `tests/ui_architecture.rs`: prevent workspace/persistence dependencies on GPUI Kit or UI.
- Relevant backend guidelines: document ownership and the changed `WorkspaceDock::load` signature.

Persistence schema/store algorithms, file/session resource behavior, dock interaction, application entry points, dependency versions, and theme/style behavior are outside this change.

## Compatibility and validation

No schema bump or metadata migration is needed. Compare neutral serialization with the locked GPUI types in tests that live under UI. Cover empty and recursively nested centers, both split axes, fractional/zero sizes, active tabs, absent/explicit optional fields, side-dock fields, and arbitrary future leaf payloads. Test decoding legacy JSON, both conversion directions, and validation rejection before mounted layout mutation.

Retain existing assertions for resource resolution, unavailable leaves, duplicate logical tabs, invalid paths/geometry, independent workspace snapshots, switching, and asynchronous placeholder replacement.

## Worktree safety and rollback

Pre-edit live source, tests, specs, staged diff, and unstaged diff were captured outside the worktree at `/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-dock-baseline-x_lx1eir`. Compare task changes against that live baseline. Do not restore from HEAD or the index, and do not stage unrelated work.

Rollback only task-owned hunks. Saved JSON remains compatible in both directions, so restoring the old implementation does not require a data migration.

## Authorization

The user approved planning and then activated a Goal requiring autonomous implementation and verification. That current instruction authorizes proceeding after the artifacts and context manifests are ready.
