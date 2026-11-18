# Workspace dock snapshot boundary

[Workspace contracts](README.md) · [Spec index](../README.md)

## 1. Scope and trigger

Use this contract when changing workspace layout persistence, dock state types, panel encoding, or the boundary between `crates/backend/src/workspaces/`, `crates/backend/src/persistence/`, and `crates/ui-workspace/src/`.

Workspace and persistence code own data and validation. GPUI Kit adapters belong in `crates/ui-workspace/src/snapshot.rs`; mounted layout and retained panels belong in `crates/ui-workspace/src/dock.rs`. The neutral leaf codec lives in `crates/ui-framework/src/snapshot.rs`.

## 2. Signatures

The neutral types are declared in `octarium_backend::workspaces::dock`:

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

`apps/octarium-client/tests/architecture.rs` scans backend workspace and persistence sources, including tests, for GPUI and UI dependencies. It also tests the scanner against ordinary, grouped, aliased, and qualified imports. The lexical check complements compilation and behavior tests.

Run the workspace formatting, all-target compilation, strict Clippy and all-target tests in [Directory Structure](../architecture/directory-structure.md) after changing this boundary.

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

## Empty session restoration

`SessionWorkspaceState.history` records `Unknown`, `Pathless`, or `Saved(PathBuf)`.
Legacy records default to Unknown and omit that value during serialization.
Saved paths must be absolute UTF-8 paths within the 4096-byte bound, without
control characters. Known saved paths keep the existing history reader's missing
or corrupt-file failures; restoration does not create replacement history.
The current reader accepts legacy records. Older binaries with strict nested
fields can reject newly written explicit provenance; downgrade compatibility is
not established by this addition.

Owned saved dock slots with known Saved paths restore before discovery.
Pathless and Unknown legacy fallbacks wait for successful scoped discovery;
a discovered saved summary takes precedence over a stale pathless snapshot.
Unknown legacy slots prefer retained or discovered summaries. After successful
scoped discovery, an owned saved slot with the generated three-hex-field
`octarium-*` identity may restore as dormant pathless. Non-provisional and foreign
legacy identities remain unavailable. A deleted history file with that same
legacy identity is indistinguishable from an unsent session; retain Unknown
when capturing that fallback and report this compatibility limit.

Restore the exact identity, workspace, name, draft, model/thinking and saved dock
selection. Opening schedules the independent offline catalog reader without a
prompt, runtime launch, or new JSONL. Catalog completion enriches an explicit
local model's metadata only from the same provider/ID, preserving its selection
and thinking. Saved usage and that model's `contextWindow` must render the context
ring before Send. Dock groups keep independent activation ownership.

## Native close and session creation

Native window shutdown preserves a restart layout before teardown. Capture all
selected and resident workspace snapshots before dirty-file Save/Discard or
decision-driven workspace focus changes; these operations can remove the last
leaf of a split. Reuse that capture through session and terminal retirement.
Final persistence schedules the retained snapshots and the original foreground
workspace instead of dumping docks already emptied by cleanup. File contents,
draft retirement and physical runtime/PTY cleanup keep their existing owners.

A confirmed explicit session-tab close owns permanent removal. If its exact
current close still awaits completion, defer native capture until its
acknowledged completion has also drained through shell tab removal. Match the
controller, workspace, resource identity and current close binding, and inspect
the actual confirmed intent status for dormant sessions too; an unconfirmed decision,
cancelled intent or replacement resource must not qualify. Product-close
completion during an active native close must not persist a cleanup-mutated
layout over the retained restart snapshot. A cancelled native close invalidates
its capture so the next attempt captures current user changes. Clear the
cancelling workspace's file-close flags, pending ID and focus before restoring
the original foreground; moving its FileUiState into residents first retains
stale closing state.

Accepted non-batch file Discard retires the exact workspace/file draft through
the accepted edit revision. The controller retains both the resource and its
background retirement until real completion, rechecking entity and revision
before removal. Failure or revision change keeps the editor and its existing
cancellable decision. Native close waits for selected/resident retirements and
for previously admitted navigation draft writes before capture and file
decisions. This orders application-owned writes; DraftStore's existing
load-then-remove check is not a tombstone or a fence against external writers.

`WorkspaceDock` owns a nonpersisted initial-loading latch. Metadata, selection,
catalog and saved-slot restoration still gate the first reveal. Once that dock
has been revealed, a new session's pending initial history does not replace the
workspace with global loading. Moving the dock into and out of resident storage
preserves the latch and existing panel entities; constructing a fresh dock
starts with a fresh latch.

The group toolbar captures its own `TabGroupContext` NodeId and passes it through
session creation, opening and binding. With pinned GPUI 0.7.0, ordinary center
registration inserts into the first Tabs group; the UI registers then moves the
new view to the captured group, appends and activates it, and restores the first
group's previous selection. A removed target falls back to ordinary insertion.
Saved-slot replacement continues to use its saved position. NodeIds and the
loading latch do not enter the persisted schema.

Behavioral coverage belongs in `app/residency_tests.rs`,
`app/tests/persistence.rs` and `workspace/dock/skin/tests.rs`: reload selected and
resident layouts after runtime cleanup; save/discard dirty files without losing
their splits; cancel, explicitly close a tab and retry; hold a confirmed explicit
close acknowledgement while requesting native close; hold a new session's
initial read while existing splits stay mounted; and click a non-first group's
actual create control after another group's menu changes focus. Native-removal
waiters must observe the retained entity and pump executors without calling
`update_in` after the window has been removed.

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
the composed executable record
for exact inputs, cases and preservation; production typed UI remains open.

### 1. Scope and trigger

Apply this section to semantic API session/settings snapshots before typed UI
migration. Independent check-recovered-ownership.json accepts this bounded
projection and the structural ownership assertion repair with354 distinct
headless passes. Persisted dock wire data and GPUI conversion above retain
their own owners. See the evidence record.

### 2. Signatures

Current private constructors in the [service state machine](../../../crates/service/src/lib.rs) are:

```rust
fn session_snapshot(resource: &SessionResource, key: &SessionKey,
    service: &ServiceId, opening: Option<OpeningSnapshot>,
    extension_request_version: Option<ExtensionRequestVersion>,
    editor_text: Option<EditorTextObservation>) -> SessionSnapshot
fn settings_snapshot(resource: &SessionResource, key: &SessionKey,
    service: &ServiceId) -> SettingsSnapshot
// OpeningState in backend/lifecycle/opening.rs:
pub(in crate::backend) fn snapshot(&self, id: &SessionId) -> Option<OpeningSnapshot>
```

API-owned DTOs live in api/src/snapshots.rs. SessionSnapshot carries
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
The independently accepted [extension contract](../sessions/extension-reply-contract.md)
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
the composed executable record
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

## Terminal tabs and retained PTYs

Terminal leaves use `OctariumTerminalPanel` and the payload
`{"kind":"terminal","id":"<terminal identity>"}`. `WorkspaceTerminalId` is
nonempty, at most 128 bytes, and contains no whitespace or control characters.
Ordinary Terminal payloads remain unchanged. A managed leaf adds optional
`managed: {"version":1,"agent":"<product>","locator":"<opaque value>"}`;
`locator` may be absent before the native observer identifies a durable target.
Known payloads reject other fields and invalid/null managed records. Bounded
unknown managed products/record versions remain managed and unavailable, never
silently become shells. The terminal identity belongs to the Dock; it is not a
SessionId or a saved history path. Preserve the existing Dock version and
future-leaf behavior.

PTY ownership stays in the daemon. Opening or reconnecting a terminal returns a
mapping of the Dock identity to the daemon-issued terminal id and the retained
byte range (`first`/`next`). A fresh client observer starts at the mapped
`first` cursor; it does not assume history starts at zero. If output advances
beyond that mapped range before the first read, the client resets its VT parser
and continues from the available tail. Initial attachment is not a terminal
failure. A later discontinuous range remains an explicit replay gap and uses the
same parser reset without replacing the daemon-owned process. The bounded replay
window also carries a bounded VT protocol prelude at its evicted edge. Fresh or
reset client parsers consume that prelude once, before retained bytes, to restore
native mouse reporting, alternate-screen and input modes even when startup
sequences are no longer retained. Continuing parsers never reapply it, and its
synthetic bytes do not advance stream cursors. The daemon does not retain a
rendered screen or an unbounded control-string payload.

Production Unix output uses an independently authenticated binary connection
on the same listener. `pty.output.attach` binds a one-redemption grant to the
original business origin and live workspace authority; it does not grant a new
lease. The parser consumes nonblocking output, then asynchronously returns
cumulative parsed credit (256 KiB maximum), excluding buffered synchronized
bytes and synthetic prelude. Receipt/dequeue is not consumption. Gap changes
generation and resets the parser; EOF flushes sync and settles the ordered
input/reply writer barrier before exit publication. Changed metadata can arrive
after byte EOF without polling. Scope/control invalidation clears queued data
before cleanup; a new acquire cannot revive old handles. Detach never means
process close. Diagnostic `pty.read` remains available, not a silent fallback.
Windows Named Pipe and remote QUIC require separate adapter/platform evidence.

`ui::terminal::TerminalUiState` owns panels by `(WorkspaceId, WorkspaceTerminalId)`.
A selected Dock mounts those retained entities. Replacing the Dock,
FilesSurface, or SessionController during a workspace switch must not drop the
Terminal owner. Remount a saved Terminal slot with the same panel and PTY, and
restore focus when that slot was active. Physical PTY reads run in the daemon
and ANSI parsing runs in the client observer, including while the workspace is
hidden. On Unix, accepted input wakes the observer worker after queue
publication, and PTY readiness drives reads and pending writes. Preserve bounded
turns, partial-write FIFO and backpressure; wake coalescing must not strand a
queue larger than one work turn. Synchronized output deadlines must flush
without another byte, during continuous output and before EOF retirement. Close
wakes independently of queue capacity; wait errors must not busy-spin, and lock
contention counts toward shutdown deadlines.

`octarium_backend::terminal::LoginEnvironment` resolves the current Unix account's
shell, home and user through `getpwuid_r`. Use portable-pty's default-program
login path and a controlling PTY, inheriting the parent environment and setting
the account, working-directory and terminal variables. Start in the project's
directory and let the shell execute its normal interactive login configuration.
Reject an unavailable configured shell rather than silently selecting another.

A focused terminal owns its PTY keys (Tab, Shift+Tab, function, escape and
application-encoded control keys) before key bindings resolve, so ancestor
contexts such as `Root` focus navigation cannot consume them. Commands declared
in the terminal's own key context stay on the keymap path.

Pointer input is scoped to the painted terminal grid, excluding padding and
status chrome. A primary click on a local OSC 8 file link (or ⌘-click on a
bare absolute path) is an editor action. Its press and release stay out of
PTY mouse reporting; a drag cancels the open. Otherwise, requested mouse
tracking takes priority over alternate-scroll
arrow keys: report wheel, button press, drag and release using viewport-relative
cell coordinates and the requested SGR, UTF-8 or legacy protocol. Never subtract
the scrollback offset from wire coordinates or treat mouse input as typed text
that clears selection and scrolls to the bottom. Retain press ownership until
release, including release outside the panel. Shift bypasses native reporting
for local selection/scrollback. When tracking is disabled, preserve ordinary
scrollback and alternate-scroll behavior, including application cursor mode.
Accumulate fractional trackpad deltas before generating whole wheel steps.
Virtual pointer tests and a real PTY byte-receipt control establish separate
parts of this path; they do not establish every agent's native scroll policy.

Batch reports within a wheel event without dropping or reordering them. Native
input and fractional no-ops must not invalidate an unchanged viewport; parsed
PTY output drives that refresh. Local scrolling invalidates only when the
history offset changes. Rendering may copy the visible grid under the PTY mutex,
but styling, shaping and painting happen after releasing it. Retained glyph
layouts must be bounded and keyed by all relevant style inputs. Preserve cell
positions, fallback, combining characters, emoji and clipping when optimizing
the draw path; do not place overlapping sprites into a shared ordering layer
that allows renderer texture sorting to change their order. Same-window native
pixel equivalence and synthetic timing are separate evidence from interactive
frame rate.

Terminal tabs in NSH keep a dedicated terminal glyph before the optional agent
product mark, regardless of whether the agent was started from a profile or
inside an ordinary shell. Native session tabs keep their separate status slot
and product-mark decoration.
Terminal agent titles show only the native session name, without a textual product
prefix; unnamed agents use the product name. Before the first observation, a
managed profile supplies the same product name and mark while status still comes
from the actual terminal lifecycle, not an inferred agent work state. Observed
metadata takes precedence over profile intent. An ordinary shell without current
agent metadata returns to the localized terminal title and terminal glyph.
Preserve authored brand fills. Native session tabs have no permanent idle dot:
activity appears before the mark only while active, briefly after successful
completion, or for an unread result. Terminal tabs indicate activity on the
terminal glyph itself; an unread result is a steady lower-right corner marker.
Keep tab spacing in the shared theme: the status/terminal-to-product gap and the
product-to-title gap share one compact content spacing token. Reserve the full activity halo inside its status slot
so it never overlaps the product mark or the tab inset. The sibling close target
has its own trailing inset inside the tab surface; keep the header height and
single-line title unchanged.

Terminal glyphs use a reduced-motion-aware accent pulse for observed
starting/working/stopping activity and brief completion feedback. Waiting for
input or permission uses a static warning-colored glyph. The agent product mark
remains static and retains its authored colors. Visible tab text contains only
the title, never lifecycle, work, coverage or last-turn status. Keep those localized details in the accessible label, not
as a secondary text label or hover tooltip.

A successful completion briefly pulses the accent while an independent, steady
success marker remains until the user reads that tab. Failures retain a steady
danger marker by the same rule. Reading means selecting the exact tab in the
active pane in a focused, visible foreground window with available content, not
merely showing it in an inactive split or a background window. Read receipts belong to
the window and survive header remounts, pane moves and workspace switches; new
service/incarnation/run identities cannot inherit old results. Idle/clean process
exit, unknown/interrupted work, translated labels and generic snapshot revisions
are not completion evidence. Terminal turn transitions are observed best-effort:
metadata-only revisions cannot re-raise a read result.

Native completion uses settled conversation outcome and retained measured work
boundaries, not optional producer message IDs or rendered duration text. Keep
localized state, unread outcome, coverage and last-turn details in the accessible
label. Do not expose the full title or status as a hover tooltip; long titles stay
on one ellipsized line. Decorations consume no viewport height and require no PTY
output. Preserve native session names, ordinary shell titles, close/drag behavior
and generic transport-error feedback. Mounted NSH
tests establish state and layout, not native compositor/animation acceptance.

A shell that reports exit claims the same owner close request as its title
control; keep the tab and its settlement retained until physical cleanup
completes. Only the selected workspace's exited terminals claim that close.

Closing a tab through its title control or the stock Dock action, deleting its
workspace, or completing application close requests PTY shutdown. Keep retiring
panels and pending startup tasks owned until cleanup completes. Signal the
owned shell and foreground process groups with SIGHUP, then escalate after
500 ms even if the shell has already exited. Reap the shell before reporting
cleanup completion. Application close waits for all workspaces' terminals before
final persistence.

For managed agents, Backend's `terminal/managed.rs::ManagedTerminalAgent` owns
composite PTY/observer cleanup through the neutral `PreparedTerminalAgent` port.
Desktop supplies native preparation and decoding, not the observer loop. Admit
the observer before launching the child; retain its prepared socket/configuration
until physical PTY cleanup, even after decoder failure or view-handle drop.
`cleanup_finished` and `shutdown_until` include both PTY and observer completion.
One absolute shutdown deadline also covers lock contention; timeout never
surrenders cleanup custody. Failed launch returns only after any launched PTY
and waiting observer have settled.

The title close control also handles the last tab. The stock menu follows the
installed Dock group's closability constraints, which require a draggable group.

Snapshots retain Terminal identities and layout. When a daemon PTY survives a
client restart, ordinary leaves reattach the live shell. Saved managed leaves
with an exact native locator reattach only to the same product and currently
observed locator; the original launch intent alone cannot override a different
observed selection. A saved managed leaf without a locator uses attach-only
`pty.lookup` by workspace, service, logical terminal ID and product. This lookup
never prepares an adapter or starts a process; a miss preserves the unavailable
leaf. This allows a still-running process to reconnect before its native locator
has been observed without authorizing a fresh session.
A closing PTY refuses attachment until physical cleanup finishes. Retained exited
output stays readable but does not block a replacement with the same Dock identity.
When no live PTY remains, ordinary/legacy terminal leaves start fresh shells and
managed leaves restore only the exact adapter-owned locator saved with their
agent intent. Never use a name, `Last`, a replayed prompt or shell/new-session
fallback. Missing locators,
changed workspace/executable/storage authority and unavailable native targets
preserve an unavailable managed leaf; pending or failed startup retains its
original saved payload. Restoring native history does not restore a PTY,
scrollback or a previously saved Working state.

Observed native selection metadata, not terminal output, makes a managed leaf
dirty. Capture all retained workspaces, acknowledge only accepted capture
admission and retry refusals. During normal application close, refresh only
managed leaves in the original captures before admission and again immediately
before PTY shutdown; original Session captures and layout decisions stay intact.
This does not imply synchronous disk persistence before a fresh launch or an
atomic native filesystem open. Native adapters own preflight, loaded-ID checks
and their documented race/configuration limits; see the
[adapter contract](../../../crates/terminal-agents/README.md#exact-restartresume).

Acceptance uses isolated HOME/configuration directories and real PTYs, plus
stock Root virtual-window tests with isolated AppServices. Exercise Unicode
input, ordinary navigator clicks from A to B and back, hidden output, unchanged
panel/PTY/process identity, restored input focus, and both close routes. Compare
live layout topology separately from pixel sizes that GPUI resolves during
measurement. Preserve failed receipts and run Cargo with the existing serial,
locked/offline testing policy.

## Subagents identity and owner restoration

An Agent payload's `sessionId` routes to its logical Octarium parent. The nested
observed identity's `ownerSessionUuid` retains the native runtime owner, which
may differ from that logical ID. Restore preserves both rather than rewriting
one to match the other. Payload decoding grants no read or execution authority;
Backend admission rechecks native ownership, runtime lease, epoch and exact node.

Subagents leaves use `OctariumSubagentsPanel` and
`{"kind":"subagents","sessionId":"<owning session>"}`. Save the logical
owner and Dock placement. Runtime trees, disclosure, inspection replies and
detail selections remain in memory. Missing owners remove their leaves and
empty groups; repair active indexes without changing surviving split sizes.
An explicitly restored panel with a valid owner and no runs shows its localized
empty state.

A Subagents-only Dock still needs the owner's retained resource, draft and
settings. Opening that resource during restoration does not request a Stream
tab. `AppView::bind_restored_session_panel` binds callbacks and fills existing
Session or Subagents slots from the live Dock. It does not add or select a new
Session slot. Both immediate restoration and delayed scoped-catalog completion
use this entry point. User opening uses `bind_session_panel` and retains its
explicit opening behavior.

Exercise a Subagents-only saved Dock through owner binding, repeated binding,
and late owner completion after the auxiliary slot closes. Require the draft
to survive without a new Stream or auxiliary pane. An explicit subsequent
session selection must still open its Stream. Preserve ordinary Session/File/
Terminal restoration and the current active tab. The regression is
`saved_subagents_only_dock_binds_owner_without_opening_stream` in
`ui/workspace/subagents/tests.rs`.

Validate startup and restart through the ordinary desktop entry point with
isolated metadata/session directories. A controlled rendering fixture verifies
its own scenes; it cannot establish ordinary startup, actual extension delivery,
desktop clipboard behavior or scrolling performance.
