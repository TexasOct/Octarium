# NSH implementation of octarium-ui

The existing `octarium-client` package now starts NSH from its official
`octarium-ui` binary. These modules were moved out of the isolated migration
scaffold; there is no separate NSH product or workspace. Retained-session
observation, structured transcript rows, local text drafts, explicit delivery and
permission responses reuse the existing Backend. There is no GPUI rollback
executable. GPUI-specific rendering is replaced by NSH equivalents, while the
production behavior owners are retained; this is not yet a claim of complete
feature parity or native acceptance.

## Inactive Sessions-list surface (2026-11-17)

There is no separate Sessions navigator or message-preview projection.
Compact navigation goes directly between the workspace drawer
and the existing Dock/session surface, preserving retained bodies and IME pins.
This does not disable message reading, tab activity, drafts or host management.
List summaries, Index/Focus subscriptions and automatic read-cursor UI wiring
were removed from the [original session-message plan](../../../../.archive/11-17-session-message-window/README.md),
not scheduled as paused follow-up work. The active [session history and stream plan](../../../../docs/plans/11-19-session-history-stream/README.md)
keeps them out of scope. The retained source is not an instruction to re-enable
the surface.

## How to use this page

Use this README for current composition, owner routes and implementation limits;
use [DESIGN.md](../../../../DESIGN.md) and the
[UI contracts](../../../../docs/spec/ui/README.md) for design requirements.
Framework reference links are collected under
[Sources and evidence age](../../../../docs/plans/11-06-nsh-ui-migration/research/nsh-feasibility.md#6-来源与证据时效).
Those migration findings were recorded against NSH 0.4. Resolve the current
version from the root [Cargo.toml](../../../../Cargo.toml) and
[Cargo.lock](../../../../Cargo.lock), then inspect that dependency's source before
using an API. Historical GPUI or NSH 0.4 examples are not instructions for the
current NSH 0.5 build.

The control counts, source-review outcomes and operator pauses recorded below
belong to their original implementation checkpoints. They are retained evidence,
not a fresh verification of today's worktree or a standing instruction to skip
tests. Follow the current task scope and root verification entry. Mounted source
composition is distinct from native input, accessibility and visual acceptance.

## Run

macOS is the first compiled target. NSH uses crates.io `0.7.0` through the root
`[workspace.dependencies]`; client and `ui-text` inherit the same dependency
source and versions. The normal workspace lockfile records exact resolutions.
The earlier git revision is historical validation evidence, not the current source. Default builds do not enable GPUI;
remaining legacy `ui` modules are migration inputs, not a supported fallback.
Their old consumers are not covered by the scoped NSH build.

```sh
cargo run --locked -p octarium-client --bin octarium-ui
cargo run --locked -p octarium-client --bin octarium-ui -- --socket /path/to/daemon.sock
```

Default startup reuses `managed_profile_from_environment` and the existing daemon
manager to start the adjacent daemon/supervisor companions on permitted local
failures. Explicit `--socket` is attach-only. Authentication, schema and identity
failures do not authorize process replacement. The same headless authentication,
registry and RemoteBackend adapter are used; this UI does not register projects. Selecting a retained
session submits `OpenSession`; explicit Send submits `PromptWithImages` once and
may start that session's runtime. A responding workspace controller asynchronously
acquires the existing permission response grant; approvals require an explicit
choice on an exact observed request. It independently acquires queue recovery custody for the observed workspace; it
never automatically replays failed business commands.

Select a registered workspace and a retained session to read its text and edit
its local draft. Enter inserts a line break; Send is an explicit button. Closing
this window releases client observations on the worker; it never retires a
workspace or stops daemon-owned execution. Reconnect is explicit, not a retry
of commands.

## GPUI Fast host on macOS

On macOS, `octarium-ui` (and `octarium-ui-gpui`) runs this NSH App on
`nsh-platform-gpui` 0.7.0 (locked `gpui-fast` 0.1.19 and `gpui-fast-platform`
0.1.19) without requiring any feature flag. This is not the retired GPUI
rollback application. See the [build/run and validation limits](../../README.md#gpui-fast-host-macos).

[`gpui.rs`](gpui.rs) owns launch/profile and custom-component registration;
[`gpui/native.rs`](gpui/native.rs) composes the original AppKit composer/terminal
in GPUI native surfaces and forwards their events unchanged.
[`gpui/native/edit.rs`](gpui/native/edit.rs) restores standard responder-chain
Edit actions on NSH's live stock Edit menu (including after restoration),
retaining GPUI's action tags and delegate fallback. Non-stock menus are left
untouched; the backend does not expose role metadata at this boundary. The main-thread `gpui_native_edit`
regression covers menu/Command-V and real composer PNG/text/disabled paste with
an isolated named pasteboard, without a daemon or user clipboard access. Native surfaces
are above the NSH scene and do not inherit NSH ancestor/rounded clipping or GPUI
Tab/modal focus handling. Overlapping controls, focus, IME and pane lifecycle
need real-window acceptance. With `scroll-memory` enabled, the isolated probe
branches before profile initialization and runs the same fixture/driver/reader on
this host; `diagnostics/scroll_memory/host.rs` selects startup and safety-shutdown behavior.
Normal completion uses owner-bound NSH desktop quit for either host. Measurements
are labelled by host and are not interchangeable. See the
[generic scroll design](../../../../docs/plans/11-14-scroll-memory/generalization.md).
The parent transcript now uses a keyed `Parent` virtual list inside its existing
scroll; recycled positions rebind under complete RowId. Native selection,
accessibility and prepend acceptance remain separate from the headless probe.
No terminal GPU rewrite is included.

## Modern Waves 3–5 composition

The root retains the workspace and Settings trees together. Settings owns its
sidebar/page/category title and effective appearance; at compact widths the
same sidebar becomes the shell overlay and can be reopened from the titlebar.
WorkspaceArea now retains a flat keyed set of dock shells under one permanent
relative parent. `ui-surface::dock::tiling` implements the pure split tree:
monotonic live leaf and split IDs, ratio clamps, focus and structural retirement.
The window holds the live tree and resource placements. `window/persistence/topology.rs`
converts live tiling to and from the in-memory `DesktopLayout`. The presentation Store persists the workspace layout, not this adapter type. Absolute
rectangles follow the actual content bounds; compact mode projects the active leaf
without rewriting the desktop tree.
`ui/dock/projection.rs` adapts the keyed boundaries to the [shared splitter](../../../../ui/ui-surface/src/dock/splitter.rs),
providing live geometry, the navigation guard and a ratio update for the exact split.
Each leaf owns only selection, navigation and revisions. The window's bounded
`window/session/hosts.rs` registry owns one Composer, immutable selected key,
reactive root and permanent flat native panel per SessionKey + authoritative
incarnation. Revision/generation remain receipt fences, not host identity.
Selecting an already placed session focuses its open leaf; changing selection,
workspace or projection parks the existing host, never copies its text.
Placement-derived geometry and native focus/composition-end callbacks resolve
the current exact owner, not a captured origin leaf. The shared polling loop
submits and observes each unique host once and drains ACKs once for all hosts.
Accepted publications reconcile an already-admitted logical tab's changed
incarnation in its exact existing placement without another Open, selection
change or native-text transfer. Composition, every close/capture phase and
capacity defer this replacement with explicit localized preparing copy; normal
polling retries after the fence clears. The old native host retains settlement
custody but cannot supply current business authority. A marked transaction
keeps its permanent parent visible until its actual composition-end event.

The session/composer registry has a hard bound of 128 retained hosts per window;
this does not limit terminal instances. At capacity, new session admissions
fail without evicting existing or unresolved custody. Only an authoritative
successful close or a different observed incarnation can retire a host; absence
from a workspace observation is not closure. Retirement waits for withdrawal of
the old published row, a native noneditable adoption and the Composer's read-only
`retention_pending()` proof (edits, exact ACKs, binding/completion handoff,
composition and worker watermarks). The keyed native row owns final detached
reactive-root disposal; window teardown invalidates callbacks and cleans each
host exactly once. Unknown replies retain custody. Native undo remains disabled.
Tab dragging supports edge splits, singleton-pane relocation, center merges and
header reordering using measured tab bounds. Transfers preserve native input
owners; these tests do not establish real AppKit selection/IME, screenshot or
backend acceptance. The header keeps tab-close, add and overflow actions, not
pane-close or directional/split buttons. The header overflow and each tab's
context menu share `ui/dock/tabs/commands.rs`: opening a menu never selects an
inactive tab, and Close / four directional Split commands capture that exact
resource once. Split moves the existing tab through the same guarded drag
transaction; it never creates a session, editor or terminal. Availability reacts
to authority, incarnation, placement, selection and minimum-geometry changes
without recapturing. Composition revokes an open menu. Terminal Start/Reconnect
recheck live eligibility before changing selection. Session Rename and verified
terminal aliases remain unavailable until their completion/identity contracts
are implemented; a local title patch is not a rename receipt.

`window/persistence.rs` restores workspace BSP topology, logical tab order,
per-pane selection and content focus through the process-owned ClientStore and the workspace content controller. Settled tab drops and navigation checkpoint the captured layout revision. Only `client-presentation/presentation.json` stores these layouts; the preferences worker still owns Settings and the active-workspace hint. It is not a fallback source for layouts.
Session discovery adds logical tabs without opening every background session;
explicitly closed session tabs stay closed across restore. Runtime resource
receipts are resolved afresh, including multiple terminal bindings. Native
composer, editor and terminal focus use local capabilities, not window activation.

After a daemon restart, only the selected session in each live pane requests
an Open. Unselected saved session tabs stay in order and request an Open once
selected. The local layout also saves the last known title and agent mark for
each session tab. These are display-only fallbacks until live metadata arrives;
layouts saved before this field existed still restore without it. A logical
selection survives row-less publications, but it cannot mount a session host
until an observed row arrives. The Sessions mailbox
keeps the existing request/service fences, so the service can resolve the
durable native binding without creating a new agent run. Missing rows, unknown
labels and transport/read failures never prove deletion. A native
reread may remove an exact session tab only after a session-scoped `SourceMissing`
verdict, no attached generation, all draft lanes hydrated and durably empty, and
no pending native composer custody. Pi produces that verdict only when the exact
file is absent from a successfully enumerated parent. This is checked on native
reread (close/reopen or restart), not by ongoing filesystem polling.

File editing mounts permanently keyed document bodies outside the dock list:
`ui/hosts/file.rs` positions each `(workspace, file, incarnation)` input from its
own resource placement. Moving a tab changes its rectangle, not its native
parent, local pending text or canonical Editor Actor. Current selection and the
actor's exact acknowledged activation govern edit admission; parked buffers
remain mounted without gaining authority to edit. Terminal bodies are independently
retained by immutable binding ID, with per-terminal placement and visibility.
Authority updates change admission without remounting the native host.
Drawer widths project the user's saved widths. The tools header retains
Files/Subagents with genuine Git overflow. Files opens retain canonical
`WorkspaceFileId`; the per-workspace Editor Actor owns the buffers.

Every tab kind and every dock, including an empty or primary dock, shares the
same default second-confirmation request path. A populated confirmation only
enters Pending; it does **not** hide the tab, end a process or claim a session
was closed. The resource owner must connect real session prepare/commit,
terminal EndProcess and unsaved-editor decisions to the identity-fenced result
seams below. Cancellation and definitive failure retain resources; Unknown
retains the original receipt and forbids replay. Disk files are never deleted
by closing an editor. This intentionally supersedes the former presentation-only
close policy; it is not a claim of completed backend close integration.

Each native composer, file input and terminal leaf retains its own composition
pin. Shared navigation and layout operations that can replace an editor respect
the union of those pins, but it is not a window-wide opacity policy. A composer
uses its own marked-text state; Files Tree receives only the file editor’s
composition state. Worker draft reconciliation and queue recovery check the
target session, not unrelated editors. Composer commands and permission replies use shared monotonic
submission IDs; the one polling loop drains edit acknowledgements once and
routes them to each exact retained binding. The shell's editable-focus Escape
binding exists only while a dismissible
overlay is open, every pin is clear and no terminal process-close decision owns
Escape. Hiding or changing appearance does not replace native inputs. This is
source composition, not live-window acceptance: exact pixels, accessibility,
IME, selection, overlay focus return and real terminal interaction remain the
independent native/browser/multimodal gate.

## Window-global UI services

`ui/dock/confirmation.rs` is the root native close-confirmation `nsh_base::dialog()` presenter. It
selects one topmost exact retained close capture (queue bound eight), or the
retained terminal's external confirmation; it never mounts a fullscreen View
per queued request. Native Dialog owns focus trapping/return and cancellation.
Confirming/Failed requests may cancel; Pending/Unknown stay visible and cannot
be dismissed as success. `Pane::confirm_close` still only admits Pending and
returns the exact capture: the resource backend integration below remains open.
`TerminalLeaf::with_external_confirmation` suppresses its local sheet and routes
its existing generation/IME/retirement-guarded actions through this same host.

`ui/shell/naming.rs` mounts the shared Modern project, workspace and session
Rename dialog in the desktop window's content. NSH GPUI 0.7 otherwise attaches
`ViewKind::Modal` to the invisible app root.
`window/rename.rs` owns bounded reusable form signals, composition, focus return
and the retained ticket; a transient menu never owns the form lifetime. Old-form
callbacks cannot act on a replacement. Input selects all once on opening, remains
editable during IME composition, and distinguishes invalid and duplicate names.
`runtime/rename.rs` captures the full target/naming fence, executes one prepared
original off the coordination worker and validates the exact committed receipt.
Pending/Unknown may hide without cancellation or a new mutation; the header status
action resumes receipt observation. Hidden late completion never steals focus.
Source/headless coverage is not native focus/IME/accessibility acceptance, and
session/terminal aliases are not mounted by this slice.

`ui/notifications.rs` provides one root ToastStack with at most three five-second
transient messages. It does not consume Escape or replace persistent actionable
close failure/unknown state. The root connection error projection publishes here;
source-mounted semantics/geometry are not native visual or keyboard acceptance.
`app/preferences/fonts.rs` dispatches typed AppKit font enumeration to the main thread and
copies only family-name strings back to the settings catalog injection seam.

## Tiling resource integration seam

The shell and retained resource owners use these seams rather than call
structural `Tiling::retire` directly.

Each retained session host uses
[`hosts/model.rs`](window/session/hosts/model.rs) to borrow the published model,
filter its exact workspace/key/incarnation, and clone only matching rows plus
composer authority/error facts. It does not retain registry, Files/Git or other
session payloads. Retirement stays reactive during row absence; the composer
retains its original IME/edit/ACK custody and error bridge. This shared NSH path
is used by AppKit and GPUI, not a platform-specific cache or generic virtualizer.

- `ViewState::place_resource(ResourcePlacementId, LeafId) -> bool` admits an
  observed identity only into an open, unlocked dock with all composition pins
  clear. Retained hosts resolve rectangles from each resource's exact leaf in
  the current projection; the test-only `Placements::resource_rect` helper checks
  the same placement invariant. Multiple identities do not share
  one terminal slot. Compatibility canonical rectangles are **not** workspace
  ownership. File and terminal navigation transfer only the exact requested
  logical resource, retaining sibling placements and native inputs. Both guard
  source/target close locks before publishing without remounting native bodies.
  Session revision/file incarnation replacement uses the same workspace-local
  logical equivalence for both the preflight lock set and registry deduplication.
  Confirming, Pending, Unknown **and Failed** captures block replacement. Explicit
  cancellation releases Confirming/Failed; only an exact authoritative completion
  releases Pending/Unknown. A later revision must be freshly admitted, not inferred
  from cancellation or a newer model, and never loosens close receipt identity.
- Manual selection, ordinary session creation and the production agent receipt
  drain share private `ViewState::admit_session`. It requires an open, unlocked
  originating leaf, resolves an existing owner, guards all equivalent owners and
  captures before focus/selection, and registers the destination persistently.
  Original agent receipts are observed even if navigation cannot be admitted.
  Close-locked/retired origin navigation is discarded, not deferred or replayed;
  other rejected placement admissions also consume navigation only. Composition
  may defer the already-observed navigation until its original identity fences
  validate again. No backend mutation is retried by this navigation policy.
- Production Files callbacks and File tab selection use private
  `window/files.rs`, never `Editor::open` followed by best-effort
  placement. A pure `Pane::plan_navigation` checks all source/target owners and
  captures before any actor command. The additive `Editor::prepare_open` ticket
  correlates original scope/token/requested alias to the canonical file and exact
  document incarnation; it resolves/loads without selecting. On observation the
  App rechecks the original leaf, navigation revision, workspace/request, editor
  scope, topology and every close lock. An already-owned canonical alias focuses
  its owner instead of stealing it. Fresh activation is identity-acknowledged by
  the actor after publishing its view; only that acknowledgement publishes the
  atomic placement, including first asynchronous opens without a second click.
  A short activation reservation blocks navigation/close/retirement until ACK;
  mailbox admission alone is not completion. Pending preparations superseded by
  another navigation, a close decision, retirement or scope change are discarded,
  not replayed after cancellation. Dropping a unique ticket abandons navigation,
  not shared buffers or admitted source writes. Resolution/admission failures are
  explicit; load failures remain the exact document's retryable error surface.
  Legacy `Editor::open` retains its existing auto-activation contract for callers
  outside this App-owned path. Native editor parents are never remounted.
- `Pane::close(&PaneItem)` and `Pane::close_leaf()` enqueue `CloseCapture`:
  origin leaf, workspace, connection request, service, exact per-resource
  identity, whole-leaf intent, and parked-workspace `background` identities.
  Missing identity refuses admission without removing anything. Both capture and
  confirmation require every exact active/background identity to remain owned by
  the captured leaf (`Placements::owns_capture`), not merely the global host RECT.
- `Pane::confirm_close(id) -> Option<CloseCapture>` revalidates the capture and
  transitions it to Pending exactly once. Empty captures can retire immediately
  because they have no resource; populated captures must wait for actual results.
  `window/closing.rs` owns the window-retained job ledger and dispatches each
  backend mutation once, preserving custody independently of active navigation.
  Files retain an exact buffer-incarnation receipt through draft retirement and
  offer save/discard/keep-open decisions in the modal. Sessions prepare and
  commit the captured incarnation/lease through the retained workspace owner;
  terminals await the exact controller generation and close receipt. Observation
  uncertainty is shown as Unknown, never retried as another backend mutation.
- `Pane::fail_close(id, &capture, error, unknown) -> bool` records only the exact
  pending receipt. Unknown cannot be cancelled or resubmitted. Definitive failure
  can dismiss the decision but does not remove the failed resource. Already
  completed siblings retire incrementally, so a fresh intent cannot close them
  again after an aggregate failure.
- `Pane::resolve_close(id, &capture) -> bool` is for authoritative completion of
  **all** captured resources, including parked workspaces. It rejects stale IDs,
  captures and active composition. If composition blocks it, retain the already
  completed receipt and retry this local result application after composition;
  never replay the backend operation. Only then are destinations removed and a
  closed dock collapsed. The last dock becomes a fresh, empty, monotonic leaf.

The leaf signal root has explicit window cleanup. Closed shells stay mounted
but hidden until window teardown to retain draft/ACK custody; their submission
polling is skipped, while the one ACK drain still broadcasts to retained
bindings. `tiles::retained` is shared by App and the headless Core regression:
its keyed native inputs retain node identity and drafts through mixed splits,
resize, compact/wide and neighboring retirement, then dispose on root teardown.
This is not native OS IME, selection/scroll, focus-return, AX or pixel acceptance.
No GUI was launched for this stage. Real backend resource close orchestration
is integrated. Independent terminal bodies and logical-ID layout restore are
integrated; full-window exit policy remains with the resource/platform owners.
Client and daemon have no terminal-count cap, and terminal panels do not consume
the non-terminal tab-count budget. Structural layout and payload byte guards remain.

## File-create runtime custody

`runtime/files/create.rs` owns a shared bounded admission fence outside BackendOwner.
A captured Files scope, workspace observation service and live acquired workspace
must still match before background preparation starts. The daemon control epoch
comes from that acquired lane, not the workspace observation epoch. Navigation
advances the shared atomic fence before publishing a new request; stop closes it
without waiting for the registration gate. Final dispatch admission competes on
the same atomic order. Explicit ticket withdrawal affects only that preparation.
False withdrawal never proves that Execute happened or that it completed.

Queued receiver destruction definitively refuses unsent work. Preparation failures
and panic reclaim waiting capacity without requiring navigation. An admission
winner retains its acquired workspace and original receipt observer independently
of foreground navigation, Connection/Worker teardown or a future dialog dismissal.
The background `crate::file_create::Coordinator` durably saves the original and
dispatch marker before its one Execute. Progress separates confirmed durable
facts from unpersisted observations and errors; executor completion is not success.
`runtime/files/create.rs` exposes explicit asynchronous local Discover by
BackendId and Inspect by the full original key. Discovery works offline; inspection
captures a control for the same backend, allowing a new daemon epoch but never a
foreign backend. Neither depends on foreground selection or a reconstructed grant,
and neither has an Execute path. Both share the bounded coordinator admission;
Busy or corrupt storage stays an error rather than an empty discovery. Queue drop
and shutdown settle unstarted recovery; admitted observation results survive
runtime teardown. There is no automatic discovery, inspection or retry.
Its preparation path adds captured-parent-before-name tickets.
The public Files toolbar freezes the clicked directory or clicked file’s lexical
parent; only no selection means root. Stale selections refuse without fallback.
The runtime revalidates the acquired workspace before the separate eight-slot
preparation pool captures that actual parent. A Ready ticket retains the same grant
and conservative deadline across invalid names or execution Busy.
Confirmation never accepts a replacement path, captures again or retries itself;
expiry requires a new explicit interaction. The coordinator reserves an executor
slot before consuming the grant. Queued teardown and per-form withdrawal remain
unsent when they win final admission.
`window/files/create.rs` now retains one naming form and its original ticket.
`octarium_ui_surface::naming` is the presentation-only Modern recipe shared with
Workspace Rename; each owner keeps its own validation, custody and effects.
The file form is mounted by the public New file toolbar action.
Ready requires the captured grant and deadline; confirmation never trims names.
Revocation disables confirmation but lets the same native marked-text owner end
composition. Target changes hide an unsent form without restoring stale focus.
Explicitly reopening an original keeps its receipt display across navigation,
without Inspect or Execute. Close confirmation waits behind the visible form;
dismissal withdraws only its own unsent preparation and never cancels an original.
Hidden-to-visible resume rotates a presentation-only token, and the shared recipe
keys the mounted subtree by that token. Old callbacks cannot regain permission;
a batched hide/resume still mounts working controls without replacing custody.
`window/files/create/receipts.rs` owns explicit original receipt inspection. It
waits for execution to finish and allows one query at a time against the matching
backend. Polling, reopening and navigation never query or resend. The original
and receipt stay in memory; transient results cannot erase a terminal receipt.
A Completed receipt schedules one best-effort read refresh of the captured parent
only if its browser scope is still current; it never refreshes a later selection
or retries on return. New folder stays disabled with a bilingual Unsupported
reason; directory creation remains durably Unsupported.

## Terminal agent observation

The daemon owns foreground agent identity for ordinary shell terminals, including
while a panel is hidden or disconnected. NSH consumes the existing `pty.read`
agent snapshot on empty as well as nonempty byte reads, fences it to the acquired
workspace service and logical terminal, and publishes metadata independently of
emulator frames. The header shows the recognized product and any native session
name, with work/coverage stated explicitly. Manual launches without configured
native adapters show unknown activity, not guessed readiness. Returning to the
shell clears the agent projection; replacing the foreground agent uses a fresh
run identity. Managed native adapters remain the authority for work/wait/turn
semantics; the client never infers them from text or output silence.

## Files/Subagents integration during UI recovery

The directory actor is `octarium_ui_files::browser::FileBrowser`, over the
shared `FilesTreeModel`/projection and a `WorkspaceService` that
`ipc/files/tree.rs` builds from the acquired `RemoteFiles` (Wire listing plus the
daemon directory watch). `runtime/workspace.rs` attaches it during workspace
acquisition; `runtime/files.rs` withdraws it, and `runtime/projection.rs`
publishes `Model.files`. Scoped admission errors stay with the runtime. Child
facts remain in `SessionRow.subagents`.

After the reference migration, the user requested work in the **current
structure**, without restoring old UI. The Files pane
(`octarium_ui_files::view::files`) and the Subagents pane are mounted by
`ui/pages/workspace/inspector.rs`, retaining the Modern pane shells while consuming reactive shared
projections. Files shows loading/errors,
exact disclosure and manual refresh; Subagents delegates ordering/filtering to
shared `inventory_rows`, retains exact scoped disclosure and now offers explicit
Inspect/Refresh. The retained child `Reader` now renders canonical/live child
rows when available through the shared message projection; bounded returned
evidence remains separately labelled, not a fabricated conversation. Steering,
workspace browser and Agent Dock controls are not mounted. Former client UI
snapshots are historical input, not production imports. See the
[integration handoff](../../../../docs/plans/11-06-nsh-ui-migration/history/handoffs/files-subagents-handoff.md)
for source/test boundaries. The source map below follows the current grouped
controller owners and UI surface facades; do not recreate the old flat tree.

## Workspace file editor

Editor is workspace content alongside Sessions, not a session composer. The
pane tabs select those peers; activating a Files row resolves its
canonical identity before opening or focusing one retained buffer. Session
selection does not own or clear file tabs. Ordinary workspace navigation retains
buffers, while request/incarnation checks fence stale file actions.

`octarium_ui_files::editor` owns the workspace actor; its `Document` reuses the
existing `FileResource` load/save/conflict/recreate/close transitions. An editor
retains the workspace’s acquired lane (`Arc<RemoteWorkspace>`, adapted to
`SourceFiles` in `ipc/files/source.rs`) so an admitted source operation outlives
the foreground session observation. Revisiting the same workspace reuses a
healthy lane while a retained resource still owns it. Source IO and ordered draft writes stay off the native
thread. Drafts use the detached client's captured generation and scoped
`FilesClientPersistence`, separate from composer storage. Startup enumerates
retained drafts, including deleted source files, and close waits for the exact
retirement receipt. An uncertain write is never automatically replayed.

`octarium_ui_files::view::editor` mounts NSH's multiline native input, explicit
Save/Check disk and close/conflict/recreate choices; `app/preferences.rs` gives it the
selected workspace's editor and the file composition pin. File composition has its own navigation guard;
committed edits are acknowledged independently of session drafts. Current
coverage includes controller races, same-namespace draft restore and mounted
Core input/IME/action dispatch from earlier source checkpoints. The current
editor additionally mounts a universal Source/Preview switch with internal
Plain/Markdown/Code projections from the same local pending text, keeping its
native input and inactive links. These are internal projection kinds, not three
user-facing mode buttons. This is not the target product model: the adopted
[file-presentation contract](../../../../docs/spec/ui/file-presentation-contract.md)
requires normal highlighted source reading/editing for code and a rendered
preview switch only for documents such as Markdown. The normal highlighted
input and conditional switch remain [UI-FIL-02/03/06](../../../../docs/plans/11-06-nsh-ui-migration/ui-development-backlog.md#files)
work. Preview code actions do not imply a confirmed clipboard write. Scoped regression tests run
through nextest; native input continuity/focus/selection, configured syntax, Cmd-S, image preview
and window-exit/crash durability remain open, not full editor acceptance.
Legacy host-generation file drafts are not silently imported into the detached
client namespace.

## Ownership and source map

The module tree separates native presentation from worker-owned client coordination:

```text
runtime.rs                     # Worker state and typed coordination, beside IPC
runtime/
  lifecycle.rs                 # Startup, polling and bounded shutdown
  workspace.rs, workspace/     # Acquisition, backend connection policy and registry reads
  session.rs, session/         # Session mailbox, creation, history publication and close receipts
  terminal.rs                  # Retained terminal bindings and identity
  projection.rs, snapshot.rs   # Domain readings and the published runtime snapshot
  dispatch.rs                  # Shared bounded mailbox routing and unsent shutdown receipts
  rename.rs, rename/tests.rs   # Project/workspace and session rename ticket and original receipts
  files.rs, files/             # Files/Git routing, editor withdrawal and file-create custody
nsh.rs                         # CLI/native launch; exports App and run
nsh/
  launch.rs                    # Parse CLI plans before profile setup
  launch/daemons.rs            # Shared daemon registration commands
  diagnostics.rs               # Opt-in measurement harnesses; absent from the startup path
  diagnostics/scroll_memory.rs # Explicit --scroll-memory synthetic native S1 canary
  diagnostics/scroll_memory/   # Bounded driver, fixture, metrics and scoped tests
  app.rs, app/                 # Root composition, platform capability injection and page registry
  window.rs                    # Retained window state shared by UI layouts
  window/
    lifecycle.rs, workspace.rs # Initialization, snapshot adoption and navigation
    model.rs, selection.rs     # Window projection and request-fenced workspace selection
    tab_activity.rs, tab_activity/ # Focused reads, unread receipts, and flash lifetime
    pane.rs, pane/             # Leaf selection plus BSP topology, placement, identity, projection and terminal pins
    files.rs, files/           # File navigation, create custody and restart recovery
    session.rs, session/       # Session selection, creation, history intents and retained host custody
    closing.rs, closing/queue.rs # Window-retained close jobs and exact close captures/stages
    rename.rs                  # Window-owned naming fields, ticket and focus return
    provisioning.rs            # Window-facing first-send handle and settings receipt
    focus.rs, drag.rs, persistence.rs # Focus, gestures and dock snapshots
  ui.rs                        # Native presentation modules
  ui/
    shell/                     # Window chrome: layout, material, menu, sidebar, titlebar, inspector, naming, local draft status
    dock/                      # Pane tabs, mounted projection and confirmation UI
    conversation_view.rs       # Selected session transcript and composer; mounted by the workspace page
    pages/                     # Workspace and workspace draft composition
    hosts/{session,file,terminal}.rs # Retained native host mounts
    notifications.rs           # Window toast overlay
preferences.rs, preferences/tests.rs # App store bootstrap and document codec
ipc/                           # Headless Wire adapters and transport
  control/{daemon,permission}.rs # Local daemon and permission lease custody
  control/import.rs              # Migration envelope validation, opaque bytes
  dial/                        # Native local endpoint, startup and connector
  framed_connection.rs         # Transport-independent handshake and bounded frame exchange
  control/registry.rs          # Prepared original registry mutation and captured-lane receipt probe
  remote/{reader,subscription,tests}.rs # Reader and bounded stream delivery
```

Feature owners outside the client: session worker logic (edit FIFO,
dispatch, watermarks, row projection) is `octarium_ui_sessions::controller::mailbox`;
Files tree/editor/Git and panes are `octarium-ui-files`; the Settings worker,
per-category custody and page are `octarium-ui-settings`; the syntax service and
NSH highlighter are `octarium-ui-syntax` (consumed by the Files editor); the
terminal controller, PTY seam and leaf are `octarium-ui-terminal`.

`src/runtime/` sits beside `src/ipc/`. It coordinates the worker lifecycle,
workspace acquisition and feature assembly through typed IPC, without depending
on `nsh` or owning native controls. `nsh/window` owns retained view state,
selection, resource custody and cross-feature editor handoff; `nsh/ui` mounts
those owners and renders the shell and Dock. Tests stay beside their owner.
The grouped modules are responsibility owners, not mandatory facade layers.
UI/model consumers may use their immutable View/Intent records; mutable worker
state remains with its owner. The runtime composes feature owners without
replaying uncertain business requests. Backend command discovery and inventory
remain in the session feature controller, separate from native menu selection
and insertion.
`Observation` holds one `ui-sessions::SessionController` per acquired workspace,
with no host generic. That controller owns observation, permissions and the one
custody allocation for drafts/IO/Open/Send, Stop/recovery and settings/agent/
discovery originals. Connection holds a single weak `SessionHandle`, the
`SessionMailbox` (the composer's `SessionPort`) and, on its worker, the
`SessionInbox`; it supplies the request fence, Backend, snapshots and project
lookup and publishes the inbox's watermarks. Retained opening,
close and restore are not mounted; see the
[ui-sessions README](../../../../ui/ui-sessions/README.md#not-mounted).

| Module | Owner |
| --- | --- |
| `../main.rs`, `../nsh.rs` | Official thin entry, CLI and macOS native launch |
| `app.rs`, `app/` | Native composition root: `surfaces` registers and mounts retained pages, `preferences` injects platform services, `bindings` installs window key/focus policies, and `feedback` connects feature feedback to the window toast queue |
| `ui/shell/titlebar.rs` | Modern C01/C02: brand area as wide as the sidebar; desktop sidebar collapse/reveal or Back in narrower modes; quiet `project / workspace` breadcrumb (the Settings title while Settings is open); icon actions for Sessions, Editor, the inspector toggle and — only while the sidebar is hidden — Settings |
| `ui/shell/inspector.rs` | Modern C09/C10: one inspector card (geometry and surface) with a segmented Files / Subagents / Git header; the bodies are the `ui-files` and `ui-subagents` panes, which no longer own width or surface. Choosing a segment never closes the card; the titlebar toggle does and reopens the last segment |
| `window.rs` | App half of view state: page, workspace/session selection, published model, created-session navigation and the 16 ms worker poll. The window-owned session host registry retains each Composer; lifecycle, workspace, pane and session implementations live in their corresponding child modules |
| `window/pane.rs`, `window/pane/` | Leaf selection plus BSP topology, resource placement, pane identity, pane projection and terminal pins; `ui/dock` renders them without owning their state |
| `window/files.rs`, `window/files/` | File navigation, retained New-file custody/receipts and explicit restart recovery |
| `window/closing.rs`, `window/closing/queue.rs` | Window-retained close jobs and exact close captures/stages |
| `../nsh.rs` (`register_components`) | Registers the `octarium_ui_sessions::composer::macos` NSTextView host (the panel mounts it by `macos::NAME`) and the `octarium_ui_terminal::view` grid (mounted through the retained terminal owner). Native OS acceptance remains open |
| `window/selection.rs` | Selected workspace and request fence; publication accepted only for the admitted request and target |
| `ui/shell/layout.rs`, `layout/projection.rs` | Safe-area-local width modes, one principal plus at most one auxiliary slot, pane visibility and measured reading/editor height budgets |
| `ui/shell/material.rs` | App-local native material and accessibility fallback |
| `ui/shell/sidebar.rs`, `sidebar/binding.rs`, `sidebar/model.rs` | Modern C04–C06 sidebar: project rows (folder icon, chevron disclosure) and workspace rows (branch icon; selected = text color, semibold, hover fill and a reserved 2px accent inset bar); footer with the connection status, explicit Reconnect and Settings. Project disclosure/selection by identity; actual registry/control authority and request-fenced exact selection |
| `ui/conversation.rs` | Admits the reading source and adapts rows, history and navigation to the `ui-message` transcript and `ui-sessions` paging feedback. Mounts the composer panel under its retained session host |
| `window/provisioning.rs` | Window-facing first-send handle and project-settings receipt; the UI never imports `runtime` |
| `ui/pages/workspace_draft.rs`, `ui/pages/workspace_draft/` | Standalone pre-workspace draft page; `page` mounts the keyless `ui-sessions::composer::local_draft` editor, `document` owns payload assembly, `target` and `choices` own selection, and `first_send` keeps explicit admission and navigation |
| `runtime.rs`, `runtime/` | Shared runtime state stays in the parent; `lifecycle`, `workspace`, `terminal`, `session`, `files`, `projection`, `dispatch` and `rename` modules own the corresponding implementations. Feature intents still go to their `ui-*` owners |
| `runtime/files/create.rs`, `runtime/files/create/` | Admission/lifetime adapter over the headless file-create coordinator: no BackendOwner or foreground dependence, bounded waiting, original-only recovery queries |
| `window/rename.rs`, `window/files/create.rs`, `ui/shell/naming.rs`, `octarium_ui_surface::naming` | Separate operation owners share the Modern input/dialog recipe; Workspace Rename has captured sidebar/header actions and original status, while public New file freezes the selected lexical parent before capture, with original-only receipts and a one-shot exact-parent read refresh |
| `window/tab_activity.rs`, `window/tab_activity/ledger.rs` | Window-owned focused reads, unread results and flash expiration; generic marks are rendered by `ui-surface::dock::marks` |
| `window/session/agent.rs`, `window/session.rs` | Guarded Conversation navigation for explicit agent-creation receipts. The composer’s Agent chip uses same-session settings instead and does not navigate. |
| `app/preferences.rs` (`SettingsPanel::new`) | Starts `octarium_ui_settings::preferences::Preferences` with the store opener and fans its effective locale/font projection out; selection, custody, scheduling and the page are in `ui-settings` |
| `app/preferences/`, `app/surfaces.rs` | AppKit font catalog and syntax resource picker adapters; Settings page, catalog and previews are owned by `ui-settings` |
| `../preferences.rs` | App-owned worker-only preference/store bootstrap and document decoding; `open_profile_preferences` is the Settings opener. Typed IPC methods own remote registry, file identity and migration envelope adaptation |
| `runtime/files/create/coordinator.rs`, `runtime/session.rs` | Bounded file-create admission and receipts; first session creation and ordinary first-prompt delivery |
| `ui/pages/workspace/inspector.rs::register_git`, `../ipc/git/service.rs` | Mounts the `ui-files` Git pane (both composition pins block reads) over the `GitReader` the connection attaches with `RemoteGit` as its `GitService`; no Git mutations |
| `runtime/session/history.rs`, `runtime/session/history/navigation.rs`, `runtime/projection.rs` | Publishes the ui-sessions `HistoryPager` status/join/navigation into the NSH model; saved-history pages, viewport anchors, Follow and JumpLatest are owned by `SessionInbox`/`HistoryPager`, and rows publish through `octarium_ui_message::transcripts` |
| `ui/pages/workspace/inspector.rs::register_subagents` | Registers the `ui-subagents` drawer page with the selected session source, visibility, composition state and locale. Inspect routes to `SessionHandle::inspect_child` through the connection. Request custody is in `ui-sessions`. |
| `ui/pages/workspace/inspector.rs`, `ui/hosts/file.rs`, `../ipc/files/` | Mount the `ui-files` tree and editor panes: the App owns file opening (composition guard, editor lookup, Editor page) and the selected workspace's editor; the connection starts `FileBrowser`/`Editor` over the IPC seams |
| `window/model.rs`, `../runtime/snapshot.rs` | Runtime publishes backend facts; the window projects those facts together with local navigation and editor state for the UI |

Socket IO, bridge shutdown and workspace release run off the NSH engine thread.
The UI drains a bounded latest-state mailbox; no NSH signal crosses threads.
Owner cleanup asks the worker to stop without joining it. The worker retains the
RemoteWorkspace until it can release it. Selected rows use exact typed keys, not
paths or display labels. The mounted workspace list groups by actual ProjectId,
keeps registry order and empty projects, and retains project-owned disclosure;
equal display names never merge identities. Exact selection changes reveal only
the selected workspace's parent. Disclosure/hydration now calls the original
local `ui/shell/sidebar/model.rs` `NavigationModel`; the duplicate local
`ProjectDisclosure` policy has been removed. The adapter scopes backend-local IDs,
resets retained state on Backend replacement and rejects mixed authority without
hiding diagnostic rows. Project virtual keys include the Backend scope; workspace
keys remain complete. Both ordinary and directly injected callbacks revalidate
current composition/connection/scope before emitting selection. Mounted Core
controls and independent source review pass; native disclosure/focus/accessibility
acceptance remains open. Stale session revisions and foreign service events are not adopted;
overflow replaces both snapshot and subscription.

## Appearance, fonts and retained session input

The App header opens a retained System/Light/Dark settings destination without
replacing the conversation/editor tree. Opening is guarded while either editor
is composing; workspace subtrees are hidden, not reconstructed. Visual layout
follows `docs/previews/modern.html`: full scrolling surface, centered 48rem inner
column, preview theme choices and selected checkmarks, with narrower padding and
preview height on small windows. It uses the original neutral `ui-settings::SettingsState`
and domain preferences. The original `ClientPreferenceStore` and coordinator load,
validate and atomically patch `client-state-v4.json` on background workers;
`preferences.rs` first reads a bounded, read-only local global-preference
projection without RPC. `Preferences::start_with_local` keeps its online opener
blocked while Settings applies appearance, preset, locale, fonts, syntax and
materials. The shell releases that opener and the runtime connection gate only
after the following answer commit; queued reconnects cannot race local startup.
Local projection does not authorize scoped navigation/layout or writes: those
still require validated online hydration. Missing local data uses memory defaults;
invalid bytes surface an error and remain untouched. `preferences.rs` also owns
the missing-only import bootstrap and document codec;
`ipc/control/import.rs` validates the remote schema, backend, format and size before
returning opaque document bytes. Corrupt or
foreign documents do not authorize replacing data with defaults. Early explicit
choices, including System, merge into validated hydration; unrelated fonts, syntax,
locale, navigation and snapshots remain with their existing owners. Only a matching
Persisted event clears unsaved state. Failed revision correlation is retained so
an explicit Flush can confirm the original retry; old success cannot confirm a
newer unsaved choice. Explicit Retry save flushes an admitted failed revision,
whereas an unadmitted choice submits its current payload; neither operation alone
is durable-save proof. Cleanup uses an off-thread absolute deadline and remains
BEST EFFORT, not a native pre-close flush barrier.

The composer Agent control renders Backend-advertised choices. Selecting another
agent issues one `CreateSessionWithProjectAgent`: it creates a NEW session and
updates the project default atomically, never changes the original session's agent,
text, images or runtime. Original handles survive observation changes; unknown
outcomes block replay. A correlated result waits for its exact destination snapshot
and still-current source selection/connection/project/IME guards. Focus queue
backpressure retains the result until admission succeeds; navigation away and back
does not regain eligibility or steal focus. Source tests include the actual mounted
ViewState/Connection/Worker/Composers focus chain, not a second controller.

The earlier 173-control evidence belongs to the pre-recovery consumer snapshot;
it does not establish current UI parity. The current appearance hookup has a
production-only binary check and active source diagnostics. The operator paused
test work: newly written pre-pause scaffolding is left unverified, no test-target
checks or test repairs are part of this step. Native AppKit appearance, IME,
keyboard, focus, accessibility and full daemon/provider acceptance remain open.
The current composer also mounts exact Backend-advertised Model/Thinking choices through
`ui-sessions` settings records and its `composer::view` selectors. Original
Pending/Uncertain receipts retain no-replay custody. RuntimeAttached success and
unlock share full service/session/nonzero-generation validation; legal Applied
revision zero is not rejected. Advertised group, aria and tooltip metadata are
consumed without rebuilding actions; Thinking descriptions remain hover-only.
Settings now mounts Appearance, Fonts, Syntax and Language pages; this does not
establish every settings category or full parity.

The current font group accepts Unified/Ui/File/Terminal requested families,
per-target inherit and fonts-only reset. The terminal is mounted and receives
its resolved font family through the retained terminal leaf.
It does not fabricate installed-font discovery. Typed font updates use the same
preference worker/coordinator's `schedule_fonts`, with appearance/font submission
and durability evidence kept separate. Root UI and File subtrees independently
resolve their domain overrides. A raw resolved Ui family is also passed through
App/conversation/panel to the existing native composer's `fontFamily` prop; no
CSS fallback list is parsed. The native host defers font replacement during IME.
Actual rendered face, glyph fallback and native redraw are not verified by
source-level font fan-out alone.

The recovered session composer mounts one registered app-local NSTextView.
Complete source/authority/request and real native readback gate adoption and the
original Bound acknowledgement; reactive value scheduling is not proof. Stale
revocation can retry from confirmed custody, while post-setter mismatch disables
and quarantines that mount without attributing failed bytes to a draft. Original
edit FIFO, frozen explicit Send and exact Stop lease ownership remain unchanged.
Modern buttons and measured height/reading budgets bound this retained subtree.
The current composer mounts safe advertised slash completion and the existing-image
metadata/remove-one tray; attachment import remains unavailable. See
[the Composer/Git handoff](../../../../docs/plans/11-06-nsh-ui-migration/history/handoffs/composer-git-current-handoff.md)
for the current 25-path source combination, production-only checks and open native
gates. The earlier [parallel handoff](../../../../docs/plans/11-06-nsh-ui-migration/history/handoffs/parallel-current-handoff.md)
retains the original native, navigation and font evidence.

## Unified style and responsive boundary

The design source is the plan's [Modern contract](../../../../docs/plans/11-06-nsh-ui-migration/design.md)
and [modern preview](../../../../docs/previews/modern.html), not the earlier Quiet
preview or framework defaults. `octarium-ui-theme` owns the single shared `design`
token table and the NSH adapter; its NSH dependencies are unconditional, and
`design::weight` uses NSH `FontWeight`. `octarium_ui_theme::style` maps
opaque RGB fallback roles, background-only material fills and shared metrics into
NSH and standard controls. `ui/shell/material.rs` uses NSH's window backdrop
attributes to install one macOS BehindWindow material beneath the entire shell,
not a simulated wallpaper or a whole-subtree opacity. Appearance settings expose a
Transparent shell switch and a live 0–100% tint-coverage slider (default 72%). Each
drag change repaints the shell and workspace immediately. The workspace uses one
Pane tint across split panes, from a 70% dark / 78% light floor to solid. Text,
inputs and controls remain opaque; native blur radius remains platform-owned. Full screen uses the
solid Shell role instead of depending on the background of a separate Space;
leaving full screen restores material when accessibility permits it. The background
is pinned to every root edge, including safe-area margins, while foreground layout
keeps its safe-area padding. Reduce Transparency is sampled on AppKit's main thread
every 500 ms by an owner-scoped task, with a solid fallback before the first result
or on read failure. NSH owns clearing/restoring native window and host backgrounds.
The same policy applies to both macOS hosts. The settings panel owns the requested
material preferences; the existing client preference writer persists them as an
independent patch and coalesces drag updates. Turning the switch off, entering
full screen or enabling Reduce Transparency uses solid Shell without erasing the
selected intensity. Reset this page restores enabled/72%; foreground entities stay
mounted during changes.
Unmigrated GPUI modules are not a compatibility promise or an alternative runnable
application. Their behavior must be transferred before those modules are retired.

Layout, state and appearance are separate modules so later `ui-*` renderer
replacement can move the appropriate adapter without copying tokens or Backend
logic. Workspace content uses retained Dock leaves projected from the BSP tree.
Compact mode projects the active leaf without rewriting desktop topology.
Files/Subagents/Git inspectors remain separate optional auxiliary surfaces;
composition pins guard navigation and structural changes. Subagents reads its own `subagents_visible` directly; no temporary
Layout alias remains. The
transcript scrolls as one pane with a 760pt inner reading maximum. The bordered
composer and explicit primary Send share the same ink, spacing and control
recipes; primary emphasis does not make Send an Enter-key default or an approval.
The editor is never recreated by a breakpoint. Its bounded scroll region retains
full status/error text and a native input line; Send sits outside that region.
Permission content uses the remaining measured height, not a fixed desktop claim.
Native focus, extreme window sizes, dynamic text and mobile keyboard/safe-area
behavior remain unaccepted; compilation does not close those gates.

## Text draft and delivery boundary

Slot/mode availability uses the shared pure `octarium_api::session_delivery`
policy, formerly also used by the retired GPUI wrapper. Backend still owns execution admission,
queueing, input validation and receipts. Draft payloads and retained import proofs
use the existing `SessionDraftPersistence`/`SessionDraftStore` protocol in the
same client-local `session-drafts-v1` namespace as GPUI (`OCTARIUM_CLIENT_DATA_DIR`
overrides the client data directory). Hydration blocks editing; immutable writes
retain their original handles and retry the same payload after uncertain disk
errors. Revision conflicts block sending rather than overwriting another owner.

Only a confirmed saved text/image draft revision can be sent. The original
frozen delivery handle and ordered encoded payload survive navigation/reconnect;
a matching accepted receipt clears only still-present submitted image occurrences
and clears the caption separately only if its exact submitted text remains,
preserving subsequent edits and newly returned equal images. Acceptance is not agent
completion. Unknown or unreadable outcomes retain the draft and block resending.
The UI's click acknowledgment only releases its admission latch, never proves
delivery. Composition pins the editor's session and slot; acknowledged model
updates do not replace its native marked text. This protection is implemented,
not native IME acceptance evidence.

Hydrated persisted image drafts now expose an ordered metadata tray and explicit
remove-one controls in the actual composer. Duplicate equal images retain distinct
occurrence IDs; removal captures the exact session/slot/binding/restoration and
runs through the existing worker and asynchronous persistence pipeline. Image-only
and caption/image Send obey the original delivery/input policy, including required
capability discovery. Send freezes the confirmed durable revision, original caption,
ordered occurrence IDs and original encoded bytes; it does not decode or reencode
images. Unknown or malformed outcomes retain the same original and block resending,
including InvalidInput errors that may arise after a successful wire response;
explicit Rejected still permits a later manual action.

This source slice passes independent review and combined scoped controls, not
native tray/Send, accessibility, IME or geometry acceptance. Native file/clipboard
import, thumbnails and full attachment-viewer workflows remain open; there is no
GPUI fallback for missing interaction. Other application slash actions, attachment
import, unported settings categories, menus and complete accessibility parity
remain subsequent slices. Terminal has since been mounted as described above. Model/Thinking choices and Files now have current NSH
consumers; retained transcript images already use the native bounded reader.

## Native selection and adoption boundary

The one retained AppKit editor reports actual caret/nonempty selection as UTF-8
byte ranges and converts AppKit UTF-16 offsets at scalar boundaries. Invalid
explicit ranges are rejected before mutation; optional requested selection is
adopted atomically with text, editability and source. Selection-only movement
advances the native sequence without generating draft edits, persistence writes
or proposal loops. Normal refresh preserves the native caret rather than moving
it to the end. IME defers the entire proposal, including requested selection.

Exact post-setter verification precedes Adopted. Any mismatch terminally
quarantines that mount before callback suppression lifts: untrusted candidate
bytes cannot be captured as the previous source's user edits. The last confirmed
source/text/selection remains authoritative, editing/selection are disabled and
future capture/retry paths remain fenced; no automatic recovery or replay occurs.
This source slice passed independent review and current-main scoped checks plus
70 combined controls after the UI/controller regrouping and registry alignment.
Actual AppKit selection notifications, IME, focus, undo and disabled-state native
acceptance remain open. The native editor now also exposes an opt-in completion
policy and immutable completion-key events; the mounted slash consumer enables
that policy only for an actionable current menu, otherwise keeping it off.
A policy must match the adopted request, source, text, selection and native
sequence, and only explicitly enabled unmodified keys outside IME may be captured.
Accept/Dismiss retire the policy before asynchronous delivery; all other keys keep
the original native behavior. The latest-adopted-snapshot accessor reports actual
validated observations rather than stale proposal text. The original provider
passed independent review and 81 controls; the mounted consumer described below
has since passed separate behavior/input reviews and 128 combined main controls.
These scoped controls are not native keyboard/IME acceptance.

## Agent slash completion — current bounded mount

The current composer mounts one completion-enabled native editor and a bounded
slash-command list. The current production-source and compilation
acceptance is separate from the historical control counts above: tests remain
paused and native keyboard/IME/accessibility/painted-scroll acceptance is open.
`/compact` is the only application slash command in this composer. No `@` file
completion is provided.

The current adapter reuses the original discovery and command owners. `DiscoverSessionCommands` retains one original through
startup/discovery; pending/unknown originals keep no-replay custody even when
startup changes opening incarnation. Catalog adoption remains exact-scope, with
current versioned live inventory independent of original admission state. A
receipt without transition lineage cannot grant inventory to a changed opening.
UI discovery latches are scoped by request/session and retire only on exact
submission watermarks; another session is not a window-global lock.

Completion uses the actual UTF-8 caret, replaces the full leading slash token
and preserves the suffix. Metadata and hints are display-only. The menu offers
`/compact` at the start of the draft for an attached session that advertises
compaction, independently of the Agent inventory. The application reserves that
name; a same-named Agent entry is not offered. Send routes the command and any
instructions to `CompactSession`, never to the prompt path. An unsupported or
refused compaction keeps the draft; attachments must be removed before sending.
Routine discovery (pending, completed, or no matches) is silent; failures remain
visible. Agent/Model/Thinking controls do not route through slash completion.
Live catalog updates preserve query/selection/dismissal; current versioned inventory
remains independently usable during original Pending/Refused/Uncertain outcomes,
without dropping their status or replaying discovery. Unknown and known-empty
inventories remain distinct. Selected rows expose selected accessibility state;
public geometry measurement reveals the actual row and revalidates the current
source/snapshot/catalog/menu claim after asynchronous measurement.

Up/Down select, Escape dismisses, and Tab/Return accepts without Send. Explicit
acceptance freezes the original source intent. Native text/caret adoption is
conditional on the captured source, adoption, text, selection, sequence, focus
and composition state before setters. Only matching actual Adopted creates one
pinned local edit; FIFO plus exact worker ACK and published model watermark
release Bound/Send. Valid recovery append/slot settlement may rebase the text;
raw-text equality is not application proof. Rejection creates no completion
write or compensating rollback. Later navigation/catalog updates do not relabel
an already accepted A edit as B. Actual AppKit menu focus, keyboard/IME,
accessibility, geometry and physical persistence remain unaccepted.

## Read-only Git auxiliary

`octarium_ui_files::git::reader::GitReader` retains the already acquired
`RemoteGit` (as its `GitService`) on a bounded worker;
`octarium_ui_files::view::git` consumes status/history and immutable commit/file
diff facts. The pane
uses the existing one-auxiliary layout and both composition guards. Only Observe,
CommitChanges and CommitDiff are admitted: there are no stage/unstage/commit,
checkout, branch/worktree or network actions in this mount.

History/file row identity captures full typed scope and semantic target, not the
per-read generation. At callback activation, current scope/repository/commit/file,
availability and IME are revalidated before one current-generation immutable
intent is queued. The controller rejects stale intents/results. This does not
claim a public physical-press-time token or native queued-event timing acceptance.
Current source and production checks do not establish actual Git/backend outcomes.

## Stop and returned queue work

The native **Stop active work** button submits one `StopWork { lease }` through
Backend; it never sends raw Abort, kills a process, or cancels startup. Visibility
uses runtime `blocks_archive` excluding Starting, not transcript streaming or draft
validity. Stopping, transitions, absent exact targets, pending originals and
uncertain outcomes disable activation. Stop has its own click ACK/latch, not Send
or permission acknowledgment. There is no Enter binding and unmount never stops
runtime work. Target validation includes full service/session/generation, opening
incarnation and the connection request fence; retained original handles survive
navigation and reconnect. Poll contention rereads the same handle. Malformed,
unreadable, unknown and deadline outcomes are not replayed. Conclusive terminal
phase results permit a later explicit action against a still-eligible runtime;
there is no requirement to observe Idle first.

A validated `QueueControlled` result inspects clear and abort separately. Successful
`ControlClear` payload is restored even when abort fails; deduplication uses stable
operation and full lease, never observer equality, caption equality or image
identity. `QueueItem` custody leaves the original item receipt canonical and does
not import Stop.clear a second time. `StopAfterQueueReconciliation` discovers the
observed old key instead of inventing ownership for the new Stop operation.
Returned lane captions join with two newlines, all image occurrences stay ordered,
and running slots or settled Prompt follow the original restoration policy.

Recovery snapshots/events discover keys only. One asynchronous consumer per
workspace claims authoritative payload/token; hydration and mailbox flushing
precede import. Payload and proof freeze in one immutable FIFO local document
before later live writes. Only a confirmed commit containing that proof permits a
matching claim/token ACK. Sending/clearing drafts retains proofs; a fresh consumer
with an already-durable proof skips append and still ACKs its own claim. Unknown
claim/ACK receipts retain original observers without replay; known Busy/NotFound
refusals use 100ms–3.2s retry scheduling. Withdrawal revokes custody but retains
admitted observers, separately from the five-second off-thread shutdown grace.

Composer bindings have explicit generations and restoration revisions. Local
draft bindings outlive observation service/generation/incarnation changes: these
changes fence runtime actions, not already captured native edits or their append
provenance. Only the matching stale source binding may rebase a delayed queue-slot
callback into Prompt; only recorded append provenance may preserve returned
suffixes after a delayed same-binding edit. New-binding/revision ACKs clear that history, not global
edit-version acknowledgment. Append provenance is bounded at 32 outstanding
revisions; excess imports remain claimed/unacknowledged rather than overwriting
input. Composition stays pinned. Unresolved Send ownership defers slot adoption
and import so accepted source bytes cannot be copied into a duplicate Prompt.

This slice is integrated in the current main worktree. The scoped client test
build and library Clippy pass; 37 focused Stop/recovery/binding/native-protocol
controls pass. An official pinned-NSH fixture-only native test also passes: it
clicks Stop on observed running work with two queue items, sees the correlated
abort feedback and saved-return status, and independently confirms the exact
session clear plus Backend Idle/empty queue. This is not a live-provider,
complete native input or full-session acceptance claim. Native attachment
acceptance, full file/clipboard import, crash durability across independent client namespaces and native
IME/accessibility/geometry acceptance remain separate gates.

## Structured transcript boundary

Saved-history paging is owned by `octarium_ui_sessions::controller::history`:
`HistoryPager` holds each session's opaque `next_older`, bounded prefix and
in-flight page query, and `SessionMailbox::load_older` is the only UI entry
point. `SessionInbox::project` joins that prefix to the live snapshot through
`octarium_ui_message::Transcripts` and publishes immutable rows as
`SessionRow.transcript`; NSH reads those rows instead of issuing history reads
through `runtime/session/history.rs`.
`runtime/session/history.rs` publishes the viewport, follow, JumpLatest and
navigation anchors from `SessionInbox`. The retained live window (entries, custody,
pins, observed proofs, reader continuity, viewport), its entry-count bound and
its typed admission check live in `octarium_ui_sessions::controller::history`.
Failed pages, reader expiry and an unconfirmed reconnect cannot erase
already published rows.
`runtime/session/history/navigation.rs` separates viewport/follow/JumpLatest intents from
native input custody. Visible native records plus a finite neighbourhood survive
recent-suffix changes; far JumpLatest fences old pages, releases that historical
window and follows the current observed tail. Stream revision is observed
independently, so a retained prefix cannot freeze live tokens. SEND runtime/opening epochs fence
operations, not display ownership. Failed reads, transport cache expiry and an
unconfirmed reconnect cannot erase admitted messages. Reading subtrees retain
logical session identity while native composers retain their complete host IDs. The previous native matching algorithm
has been removed. The native surface does not append deltas or reconstruct
message authority. Older pages join this same reading through exact native parent
IDs; append-order siblings never become the active branch. There is no separate
“saved history” entry or panel. Only explicit older-message demand submits reads;
metadata and daemon updates remain independent of focus. See
[windowed history](../../../../docs/plans/11-14-scroll-memory/windowed-history.md)
for cache bounds, rollover gaps and remaining acceptance limits.
Visible messages retain role, individual text/thinking/tool-input sections, tool
result metadata and actual sparse block slots. Notifications, diagnostics,
markers, compaction and work durations have explicit row kinds. Hidden messages
are filtered before display metadata is created; unknown payloads remain opaque
rather than being interpreted as ordinary prose.

Retained row IDs follow unambiguous source/provenance correspondence, not text
hashes, display labels or virtual-cell positions. Matching recorded stream epochs
and slot identities permit a verified preview-to-committed handoff, including
anonymous producers; equal text alone does not. Conflicting known identities and
ambiguous occurrences do not inherit another row's ID. Assembled previews use
observation sequence to merge with canonical source order. Service or confirmed
native-source replacement resets the managed display scope; SEND's opening epoch
only fences operations. JumpLatest explicitly creates a fresh display namespace. The namespace is
published with every row from the first observation (`SessionRow.reading_namespace`),
so an empty reading that receives its first message keeps its mounted subtree.

The original projection supplies exact tool pairing, source/handoff identity,
Thinking/execution classification and reported outcome/timing. User messages
remain plain text; assistant Markdown, code, tables and ANSI-bearing payloads use
native `ui-text` equivalents. Fragment definition context remains separate from
the exact Copy source. Disclosure starts collapsed and survives source-owned row
replacement; settled details retain Output-before-Input reading order. Readable
JSON never replaces original bytes. Retained images use admitted, oriented static
thumbnails and an explicit native full-image modal, not raw-source URI decoding.

Current Source Copy captures immutable canonical SectionKey plus raw value,
not formatted bytes or Arc allocation. Raw updates replace only the action
owner; old callbacks revalidate key/value before submitting. Installed public
clipboard APIs return void, so the current UI says write result is unconfirmed,
with no Copied/check acknowledgment. Newly mounted rich reading/preview code
paths disable the built-in void-write success check. Historical copy-feedback
controls are not current acceptance; tests remain paused and actual clipboard
receipt/native geometry/accessibility remain open.
The original `ActivityGroups` owner supplies
secondary action chains, their factual summaries and canonical operation counts.
Group expansion reveals unchanged child rows without expanding child payloads;
group and child disclosures retain independent source-owned state. Ordinary
workspace navigation keeps inactive workspaces' projectors; resync only prunes
the observed workspace. Full service/opening changes still reset identity.

Official native checks have exercised group/child expansion, resize, workspace
navigation and exact Source Copy using the test-owned clipboard. Full source
selection/anchor/prepend behavior, mounted timer/geometry controls, image
zoom/save/copy workflows and system keyboard/clipboard/resource-lifetime
acceptance remain open. Remaining behavior is migration work, not an authorized
feature deletion.

## Permission response boundary

The worker retains one asynchronous `PermissionConsumerRequest` and then its
confirmed guard for the responding workspace controller, independent of selected
tabs and subscription resync. Workspace replacement, reconnect, observation loss
and cleanup withdraw pending/ready custody before releasing the observation.
No pending registration is treated as permission to respond; no approval is automatic.

Cards show the tool, request, runtime generation, advertised scope and exact option
labels. Cancel comes first, with no default approval or Enter-to-approve binding.
Native composition, transitions and pending/uncertain responses disable activation;
disconnected cards remain visible but disabled. Registration failure requires an
explicit workspace selection or reconnect, not an implicit retry loop.

Each action captures the service, session, generation, opening incarnation,
permission ID and full advertised request/options. The worker revalidates these
against the latest observation and submits `DecidePermission` once. It retains the
original handle across navigation and connection replacement. Only its correlated
`Applied` result confirms acceptance; UI admission acknowledgment is not success.
Polling contention rereads the same handle; terminal Busy, unknown, malformed or
unreadable outcomes never cause resubmission. Confirmed refusals require a new
explicit action against the current request. Authoritative request removal or
lease replacement clears obsolete feedback. The shutdown grace period continues
observing admitted decisions, but process exit is not a receipt guarantee.

The current composer shelf mounts actual explicit choices and status through
this original controller. Read-only permission_source requires real native
adoption and complete current source/authority/row context. Proposal carries
observed generation/incarnation so epoch-only updates request a fresh real
adoption rather than leave choices permanently disabled. One retained ordered
submission owner treats Model.permission_submission as processing only; original
Permissions retains unknown receipts/no-replay custody. Recovery/timeout/Stop
presentation adds no new queue mutation. This is production source integration,
not daemon/window/keyboard/IME/focus/accessibility acceptance. See
[the six-module handoff](../../../../docs/plans/11-06-nsh-ui-migration/history/handoffs/six-module-current-handoff.md)
for scoped review, current checks and open gates.

Cleanup makes a bounded off-thread attempt to finish local saves; neither window
close nor process exit is a confirmed flush barrier. Unsaved/error status must
not be interpreted as durable storage. Accepted store writes outlive observers,
but abrupt process termination can still lose edits not yet committed.

## Validation

The mounted Core session round-trip test starts an isolated real daemon and
uses the production ViewState, Connection, session mailbox and remote Backend:
CreateSession → OpenSession → durable local edit → PromptWithImages → observed
transcript reply. Its editor readback events are test inputs; this test does not
exercise AppKit or an external provider. Run it with daemon artifacts supplied:

```sh
python3 scripts/test_client_daemon.py -- cargo test -p octarium-client --lib daemon_session_create_open_edit_send_and_observe_reply --locked --offline -- --nocapture --test-threads=1
```

```sh
cargo ck -p octarium-client --locked --offline
cargo clippy -p octarium-client --bin octarium-ui --locked --offline -- -D warnings
```

Expanded regression and performance work is paused by the operator. Compile
success does not establish native input, GPU, layout, performance or cross-platform
acceptance. Official pinned NSH tooling has opened an actual retained session and
captured light/dark and wide/narrow/short layouts. Separate native checks pass
for group/child details and for exact test-clipboard Source Copy plus retained
reading state across resize/workspace navigation. The latter first exposed an
unconditional projector-cache clear; workspace-local retention fixed it without
weakening service/opening fences. Original projection controls, five group
boundary/semantic-label controls, three source-map assertions and eight bounded
image assertions pass. These do not constitute a complete system clipboard,
image-modal, live-provider streaming or full native interaction acceptance. See the [migration plan](../../../../docs/plans/11-06-nsh-ui-migration/implement.md).

## New workspace

Adding a project folder registers only the project and opens the configurable
composer with that project selected. Opening the composer from the sidebar
creates no resources. Send captures the chosen project, session agent, model, thinking
level, text and supported image attachments. `window/workspace.rs` registers
and selects the new workspace, then uses normal session creation and Dock
selection for the first Session Tab. The workspace starts with the session’s
initial title, with a suffix if the project already uses that name. The first
prompt is sent once through the new session; opening its tab does not depend
on delivery confirmation.
