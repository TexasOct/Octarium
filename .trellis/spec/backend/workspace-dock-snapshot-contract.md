# Workspace dock snapshot boundary

## 1. Scope and trigger

Use this contract when changing workspace layout persistence, dock state types, panel encoding, or the boundary between `crates/minipi-backend/src/workspaces/`, `crates/minipi-backend/src/persistence/`, and `crates/minipi-ui/src/ui/workspace/`.

Workspace and persistence code own data and validation. GPUI Kit adapters belong in `crates/minipi-ui/src/ui/workspace/snapshot.rs`; mounted layout and retained panels belong in `crates/minipi-ui/src/ui/workspace/dock.rs`.

## 2. Signatures

The neutral types are declared in `minipi_backend::workspaces::dock`:

```rust
DockSnapshot
PanelSnapshot
PanelSnapshotInfo
SideDockSnapshot
DockSidePlacement
WorkspaceSnapshot { dock: DockSnapshot, /* existing metadata fields */ }
WorkspaceSnapshotAdapter::validate_structure(&WorkspaceSnapshot)
WorkspaceSnapshotAdapter::validate_for_restore(
    &WorkspaceSnapshot,
    &dyn WorkspaceRestoreResolver,
    impl Fn(&SessionId) -> bool,
)
```

UI entry points are restricted to `crate::ui`:

```rust
WorkspaceDock::dump(&self, cx: &App) -> DockSnapshot
WorkspaceDock::load(&mut self, state: DockSnapshot, window: &mut Window, cx: &mut Context<AppView>) -> Result<(), String>
```

The adapter functions are declared in `ui::workspace::snapshot`:

```rust
encode_panel_state(&WorkspacePanelPayload) -> gpui_kit::component::dock::PanelState
dock_from_gpui(&gpui_kit::component::dock::DockAreaState) -> DockSnapshot
dock_to_gpui(&DockSnapshot) -> gpui_kit::component::dock::DockAreaState
```

Saved-data fixtures use `workspaces::dock::encode_panel_snapshot(&WorkspacePanelPayload) -> PanelSnapshot`. Neither workspace nor persistence code imports UI or GPUI Kit, including their test modules.

## 3. Data and conversion contracts

The neutral serde schema matches the locked GPUI dock schema. `WorkspaceSnapshot` keeps its existing camel-case wrapper and strict fields. Nested dock fields remain snake case.

| Data | Wire contract |
| --- | --- |
| Dock version | `Option<usize>`, missing defaults to `None`; always serialize, including null |
| Center | Required recursive panel |
| Side docks | Optional; omitted when absent; explicit null reads as absent |
| Panel | Required `panel_name`, `children`, and `info` |
| Stack info | Externally tagged `stack` with required `sizes: Vec<f32>` and `axis: usize` |
| Tab info | Externally tagged `tabs` with required `active_index: usize` |
| Leaf info | Externally tagged `panel` containing the original `serde_json::Value` |
| Side state | Required `panel`, `placement`, `size: f32`, and `open: bool` |
| Placement | `center`, `left`, `bottom`, or `right`; preserve the inner value independently of the side field name |

Dock structs accept and discard unknown struct fields as upstream does. Required fields do not gain defaults. A leaf's JSON value remains intact. Conversions copy fields and match all variants explicitly; they do not serialize and deserialize JSON during UI operations, clamp geometry, infer side placement, normalize axes, or decode/re-encode panel payloads.

Use `f32` directly for persisted pixel values. GPUI adapters use `Pixels::as_f32()` and `px(f32)`. Do not widen to `f64` or replace the zero-size sentinel with an omitted entry. Keep invalid geometry unchanged during direct conversion so validation remains the owner of rejection.

Capture the mounted dock's current dump, convert it to neutral data, and validate through the existing metadata update path. When an asynchronously loaded resource fills a saved slot, reconstruct from the current live GPUI dump. This retains user moves made while the resource was loading.

GPUI can normalize shape and resolve sizes when mounting or measuring a layout. Direct wire conversion must preserve data before that live behavior occurs. A neutral snapshot never becomes a second live layout owner.

## 4. Validation and errors

| Condition | Required result |
| --- | --- |
| Missing/null required field or unknown info/placement variant | Deserialization fails with the same acceptance shape as GPUI |
| Unsupported version | `UnsupportedDockVersion` |
| Any present side dock | `SideDockNotSupported`, including closed docks |
| Nonfinite/negative size, invalid axis, or size/child count mismatch | Existing stack validation error |
| Invalid active tab index | `InvalidTabs` |
| Duplicate logical tab or escaping path | Existing identity/path error; do not install a partial layout |
| Missing contained file/session | Unavailable descriptor retains the original neutral panel |
| Accepted future panel kind | Preserve the original leaf through UI placeholder load/dump |

Structural payload policy remains stricter than the raw wire schema. Direct conversion can retain any JSON leaf, while full workspace validation still checks the application's allowed payload keys and kinds.

## 5. Good, base, and bad cases

- Good: a nested split with fractional sizes and an accepted future leaf converts to GPUI and back with identical state and serialized JSON.
- Base: an empty workspace serializes version 1 and an empty `StackPanel`, with absent side docks omitted.
- Bad: deriving a side placement from the outer field name or converting every nonzero axis to vertical changes data before validation can reject it.

## 6. Required tests

Compatibility tests belong under the UI snapshot adapter so neutral workspace tests do not import GPUI. Decode fixed JSON fixtures independently into both type families, compare their serialization, and verify both conversion directions. Cover recursive splits, child order, both axes, indexes, fractional/zero sizes, optional omission/null behavior, side fields and all placements, ignored extras, required-field errors, and arbitrary nested leaf JSON.

Retain workspace/persistence validation tests and recursive UI restore tests for unavailable placeholders, active indexes, asynchronous saved-slot replacement, live snapshot capture, and unchanged mounted layout after invalid input.

`crates/minipi-ui/tests/ui_architecture.rs` scans backend workspace and persistence sources, including tests, for GPUI and UI dependencies. It also tests the scanner against ordinary, grouped, aliased, and qualified imports. The lexical check complements compilation and behavior tests.

Run the workspace formatting, all-target compilation, strict Clippy and all-target tests in [Directory Structure](./directory-structure.md) after changing this boundary.

## 7. Wrong and correct

Wrong: store a GPUI type in a persistence-facing snapshot or import UI to obtain it.

```rust
use gpui_kit::component::dock::DockAreaState;
struct WorkspaceSnapshot { dock: DockAreaState }
```

Correct: keep the wire model neutral and convert inside UI.

```rust
struct WorkspaceSnapshot { dock: DockSnapshot }
// UI captures the current layout and returns its neutral snapshot.
snapshot.dock = workspace_dock.dump(cx);
candidate.update_snapshot(snapshot)?;
```
