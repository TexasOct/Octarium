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

## Backend observer snapshot prerequisite

The subsequent independent composed PASS adds origin-only context_window:
Option<u64> to ModelOption and SelectedModel. The existing model_option and
selection_from_snapshot constructors share model_context_window, using exactly
metadata.get("contextWindow").and_then(Value::as_u64). Some(0), positive u64 and
u64::MAX remain known; absent/null/negative/fractional/float/string/bool/oversized
metadata stays unknown. Catalog and selected origins remain independent;
recorded selection invents no SelectedModel. Session/Settings queries,
SessionChanged and atomic bootstrap/overflow use the same settings_snapshot/
session_snapshot projection. ConversationSnapshot.context_tokens retains usage;
observation introduces no work, correlation consumption, deadline renewal or
percentage arithmetic. Persisted dock schema and UI conversion remain unchanged.
Fresh independent Backend417/API19, strict Clippy and five-path formatting cover
this composition with the bounded host fixture controls. Follow
[the composed executable record](../../tasks/10-04-extract-backend-capabilities/research/context-window-projection-contract.md#independent-composed-capacity-and-fixture-acceptance)
for exact inputs, cases and preservation; production typed UI remains open.

### 1. Scope and trigger

Apply this section to semantic API session/settings snapshots before typed UI
migration. Independent check-recovered-ownership.json accepts this bounded
projection and the structural ownership assertion repair with354 distinct
headless passes. Persisted dock wire data and GPUI conversion above retain
their own owners. See [the evidence record](../../tasks/10-04-extract-backend-capabilities/research/verified-ownership-and-snapshot-prerequisite.md).

### 2. Signatures

Current private constructors in minipi-backend/src/backend.rs are:

```rust
fn session_snapshot(resource: &SessionResource, key: &SessionKey,
    service: &ServiceId, opening: Option<OpeningSnapshot>,
    extension_request_version: Option<ExtensionRequestVersion>,
    editor_text: Option<EditorTextObservation>) -> SessionSnapshot
fn settings_snapshot(resource: &SessionResource, key: &SessionKey,
    service: &ServiceId) -> SettingsSnapshot
// OpeningState in backend/opening.rs:
pub(super) fn snapshot(&self, id: &SessionId) -> Option<OpeningSnapshot>
```

API-owned DTOs live in minipi-api/src/snapshots.rs. SessionSnapshot carries
key/summary/opening/generation/revision/transcript/conversation/settings/runtime.
OpeningSnapshot contains incarnation:u64, history_loading:bool,
history_error:Option<BackendError>, source_revision:u64. SettingsProgress carries
Loading/Setting/Synchronizing and state_done/levels_done/history_done booleans.
SettingsSnapshot adds operation/local_explicit/catalog_loading/catalog_loaded/
catalog_error to its existing selection/context/lease/levels/pending/failure.
Selection.selected_model is Option<SelectedModel> with identity:ModelChoice,
name:String and reasoning:bool. Model/thinking identity remains compatible.

### 3. Contracts and owners

SessionResource::summary supplies the exact retained summary. OpeningState
supplies actual retained incarnation/read/error/revision facts. SessionSettings
supplies operation completion flags and catalog/local-explicit state; its
deadline stays private. Local/confirmed selected metadata copies AvailableModel
independently of catalog membership. Recorded selection has selected_model=None.
No arbitrary model metadata or unsubmitted client draft enters these DTOs.

Query::Session and publish_session share session_snapshot; Query::Settings uses
settings_snapshot. EventHub::publish updates retained hub state and SessionChanged
together. Catalog admission publishes loading before queued work; changed opening
transitions publish even without transcript revision change. Bootstrap/resync keeps
the existing atomic snapshot/subscription barrier and service epoch/cursor.
The independently accepted [extension contract](./extension-reply-contract.md)
adds only extension_request_version:Option<ExtensionRequestVersion>. Backend
passes the same eligible token through query and publication; request details and
absolute deadline remain domain-owned. Observation allocates no versions or
renews no deadline. The token cannot substitute for actual service admission:
an already-expired reply under a queue/lifecycle/lock/runtime refusal retains its
projection and emits no false Running update. Valid service-checked matched
expiry publishes its diagnostic and version invalidation. Production typed UI
and host rebinding remain open.
Observation clones authority without starting reads/runtime/setters/prompts,
consuming receipts, extending deadlines or inventing ready/close authority.

The subsequent composed editor/retirement PASS adds
editor_text:Option<EditorTextObservation> through this same constructor for
Query::Session, SessionChanged and atomic bootstrap/overflow. EditorTextObservation
carries the genuine RuntimeLease, a nonzero EditorTextVersion and exact text;
snapshot DTOs remain observations without a new Serde wire/persistence schema.
None differs from accepted Some(empty). The private Backend sequence spans the
ServiceId lifetime and stays independent of opening/dialog/transcript/cursor
identities. Only actual service routing/resource Applied with a guard held through
mutation can mint; queries/resync mint nothing and perform no lifecycle cleanup.
Active admission contention/poison preserves valid old text; real retirement
invalidates once through the existing RuntimeService retiring owner. Successful
preparation invalidates; failed capture preserves; cancellation cannot resurrect.
Final-u64/exhaustion remains affected-only, checked and nonwrapping. No client
draft, edit stamp or consumption owner enters this projection. Follow
[the composed executable record](../../tasks/10-04-extract-backend-capabilities/research/editor-text-observation-contract.md#independent-composed-editor-observation-and-retirement-acceptance)
for the full matrix, independent511, nine-path hashes and preservation. Persisted
dock schema and GPUI conversion retain their own owners; typed UI remains open.

### 4. Validation and error matrix

| Condition | Required projection |
| --- | --- |
| No retained opening | opening=None; no invented incarnation/read readiness |
| Held history/catalog read | Actual independent loading facts; no early completion |
| Read failure/retry | Retained typed error/diagnostic and real subsequent transition |
| Partial settings synchronization | Actual stage and each completion flag |
| Selected model absent from catalog | Retain its own identity/name/reasoning |
| Recorded identity only | selected_model=None |
| Stale preparation/reopen | Current retained incarnation/state; no obsolete adoption |
| Overflow/bootstrap | Fresh retained equality under epoch/cursor; no command replay |

### 5. Good, base and bad cases

Good: a selected model absent from the current catalog retains its original name
and reasoning. Base: a pathless dormant session exposes retained summary without
starting Pi. Bad: infer opening readiness from ClosePhase, select metadata from
catalog membership, or renew an operation deadline during a query.

### 6. Required tests

Preserve original99 Backend/856 assertions,71 sessions/457 assertions and16 API/
85 assertions across19 files. Six actual Backend controls cover independent held
read orders, title retention, errors/Retry, settings stages/partial progress,
selected metadata, explicit choices, prepare/cancel/stale/reopen and overflow/
rebootstrap. One additive API control verifies DTO shape. Retain actual job/start/
command counts, unchanged saved bytes and query/event/bootstrap equality.
Fresh full Backend337 includes105 integration/71 sessions/16 split; API17 adds
17 distinct passes, yielding354. Do not recount subsets or inherited receipts.
Strict API/backend Clippy and scoped formatting passed on stable495 byte/mode
inputs. Production UI, host rebinding/extensions and B2-L3/B3/B4/B5 remain open.

### 7. Wrong versus correct

Wrong: fill selected metadata from a catalog match or mutate work while observing.
Correct: copy the actual selected snapshot and retained owners through shared
constructors, preserving the barrier and leaving execution authority untouched.
