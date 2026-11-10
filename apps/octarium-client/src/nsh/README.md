# NSH implementation of octarium-ui

The existing `octarium-client` package now starts NSH from its official
`octarium-ui` binary. These modules were moved out of the isolated migration
scaffold; there is no separate NSH product or workspace. Retained-session
observation, structured transcript rows, local text drafts, explicit delivery and
permission responses reuse the existing Backend. There is no GPUI rollback
executable. GPUI-specific rendering is replaced by NSH equivalents, while the
production behavior owners are retained; this is not yet a claim of complete
feature parity or native acceptance.

## Run

macOS is the first compiled target. NSH uses crates.io `0.4.0` through the root
`[workspace.dependencies]`; client and `ui-text` inherit the same dependency
source and versions. The normal workspace lockfile records exact resolutions.
The earlier git revision is historical validation evidence, not the current source. The default `nsh` feature does not enable GPUI;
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

## Files/Subagents integration during UI recovery

The compiled `controller/files.rs` owns a dedicated read-only directory actor
using the existing acquired `RemoteFiles` and the shared `FilesTreeModel` and
projection. `connection.rs` attaches/withdraws it with workspace observation,
retains scoped admission errors, and publishes `Model.files`. Child facts remain
in `SessionRow.subagents` through `controller/session/subagents.rs`.

After the reference migration, the user requested work in the **current
structure**, without restoring old UI. `ui/files/panel.rs` and
`ui/subagents/panel.rs` are mounted by the current App, retaining its Modern pane
shells while consuming reactive shared projections. Files shows loading/errors,
exact disclosure and manual refresh; Subagents delegates ordering/filtering to
shared `inventory_rows`, retains exact scoped disclosure and now offers explicit
Inspect/Refresh with bounded returned evidence, not steering or full canonical
child-conversation rendering. Former client UI
snapshots are historical input, not production imports. See the
[integration handoff](../../../../docs/plans/11-06-nsh-ui-migration/files-subagents-handoff.md)
for source/test boundaries. The source map below follows the current grouped
controller owners and UI surface facades; do not recreate the old flat tree.

## Workspace file editor

Editor is workspace content alongside Sessions, not a session composer. The
header switches between those peers; activating a Files row resolves its
canonical identity before opening or focusing one retained buffer. Session
selection does not own or clear file tabs. Ordinary workspace navigation retains
buffers, while request/incarnation checks fence stale file actions.

`controller/editor.rs` owns a workspace actor; `editor/document.rs` reuses the
existing `FileResource` load/save/conflict/recreate/close transitions. An editor
has a separate acquired workspace lane so an admitted source operation outlives
the session observation. Source IO and ordered draft writes stay off the native
thread. Drafts use the detached client's captured generation and scoped
`FilesClientPersistence`, separate from composer storage. Startup enumerates
retained drafts, including deleted source files, and close waits for the exact
retirement receipt. An uncertain write is never automatically replayed.

`ui/editor.rs` mounts NSH's multiline native input, explicit Save/Check disk and
close/conflict/recreate choices. File composition has its own navigation guard;
committed edits are acknowledged independently of session drafts. Current
coverage includes controller races, same-namespace draft restore and mounted
Core input/IME/action dispatch from earlier source checkpoints. The current
editor additionally mounts Plain/Markdown/Code read-only preview from the same
local pending text, keeping its native input and inactive links. Preview code
actions do not imply a confirmed clipboard write. Tests are currently paused;
native input continuity/focus/selection, configured syntax, Cmd-S, image preview
and window-exit/crash durability remain open, not full editor acceptance.
Legacy host-generation file drafts are not silently imported into the detached
client namespace.

## Ownership and source map

The module tree separates native presentation from worker-owned client coordination:

```text
nsh.rs                         # Entry, CLI and native component registration
nsh/
  model.rs                     # Shared immutable view projection
  controller.rs                # Worker/client coordination module declarations
  controller/
    agent.rs, agent/picker.rs
    completion.rs              # Backend command discovery, not the UI menu
    connection.rs              # Worker composition, dispatch and Model publication
    connection/support.rs      # Test-only worker fixture shared by feature tests
    draft.rs
    draft/composer.rs          # Injected persistence, local drafts and delivery
    draft/attachment_draft.rs
    editor.rs, editor/         # Retained workspace file buffers, IO and drafts
    files.rs                   # Independent read-only directory actor
    permissions.rs
    preferences.rs             # Background preference loading and saving only
    queue.rs, queue/control.rs, queue/recovery.rs
    session.rs, session/transcript.rs, session/subagents.rs
    session/child_inspection.rs # Original exact inspection requests and bounded evidence
  ui.rs                        # Native presentation module declarations
  ui/
    app.rs, state.rs
    editor.rs, editor/preview.rs # Workspace input plus same-local-text preview
    shell.rs, shell/           # Layout, style, native material and navigation
    sessions.rs
    sessions/list.rs, sessions/conversation.rs, sessions/message.rs
    sessions/composer.rs
    sessions/composer/binding.rs, sessions/composer/native.rs
    sessions/composer/native/host.rs, sessions/composer/panel.rs
    sessions/composer/controls.rs, sessions/composer/permissions.rs
    sessions/composer/queue.rs # Recovery/timeout/Stop status, not new mutations
    sessions/composer/completion.rs, sessions/composer/completion/menu.rs
    files.rs, files/panel.rs
    subagents.rs, subagents/panel.rs, subagents/details.rs
    settings.rs, settings/panel.rs, settings/fonts.rs, settings/agent_picker.rs
    settings/selection.rs      # Frontend SettingsState and correlated save feedback
```

`controller` means client coordination, not daemon execution or an NSH view
controller. It owns no native controls or reactive signals. `ui` owns native
presentation, including view state and editor handoff; it calls the existing
worker rather than taking over connection, draft persistence or command policy.
`model.rs` remains shared between those owners. Tests stay beside their owner.
The grouped modules are responsibility owners, not a mandatory facade layer.
UI/model consumers may use their immutable View/Intent records; mutable worker
state remains with its owner. `connection` is the application coordinator, not
just a socket connector. It composes feature owners without replaying uncertain
business requests. `completion` keeps its name aligned with UI completion, but
only owns Backend command discovery and inventory, not menu selection/insertion.
`session` currently owns display projections, not the complete session lifecycle.

| Module | Owner |
| --- | --- |
| `../main.rs`, `../nsh.rs` | Official thin entry, CLI and macOS native launch |
| `ui/app.rs` | Thin native root composition and window chrome |
| `ui/state.rs` | UI selection, temporary edit overlays, composition pin and existing worker bindings |
| `ui/sessions/composer/binding.rs` | Bounded editor handoff and correlated adoption, not draft or transport authority |
| `ui/sessions/composer/native.rs`, `native/host.rs` | Registered retained NSTextView host and source-aware readback protocol; native OS acceptance remains open |
| `ui/shell/layout.rs` | Safe-area-local width modes, pane visibility and measured reading/editor height budgets |
| `ui/shell/style.rs` | NSH adapter for shared `octarium_ui_theme::design`; no second palette or business state |
| `ui/shell/material.rs` | App-local native material and accessibility fallback |
| `ui/shell/navigation.rs`, `navigation/binding.rs` | Shared NavigationModel adapter; actual registry/control authority and request-fenced exact selection/disclosure |
| `ui/sessions/conversation.rs`, `ui/sessions/message.rs`, `ui/sessions/composer/panel.rs` | Reading column and production transcript rows plus one retained native input, bounded status and explicit Send/Stop |
| `controller/connection.rs` | Worker composition, captured draft-store policy, connection/observation intake, intent dispatch and immutable Model publication |
| `controller/draft/composer.rs` | Local text/image drafts, injected persistence, exact frozen delivery and original Open/delivery observers; no execution authority |
| `controller/agent/picker.rs`, `ui/settings/agent_picker.rs` | Backend-advertised atomic new-agent-session intent, retained original outcome and guarded Conversation selection; immutable source-session ownership |
| `controller/agent/settings.rs`, `ui/settings/session_controls.rs` | Exact advertised Model/Thinking actions and original result custody; full runtime lease validation, no replay or invented option policy |
| `controller/preferences.rs` | Background preference bootstrap and original store/coordinator; no frontend SettingsState |
| `ui/settings/selection.rs`, `ui/settings/panel.rs`, `ui/settings/fonts.rs` | Neutral SettingsState, category-correlated save/retry, appearance and per-area inherit/reset; actual Ui/File/native-composer fan-out, Terminal not mounted |
| `../ipc/preferences.rs` | Worker-only preference import/store bootstrap, preserving exact remote identity and document validation |
| `controller/completion.rs` | Retained original command discovery, admission custody and versioned inventory projection |
| `ui/sessions/composer/completion.rs`, `completion/` | Mounted advertised-agent slash menu, exact native source/snapshot claims, UTF16-safe insertion and measured selected-row reveal |
| `controller/draft/attachment_draft.rs`, `ui/sessions/composer/attachments.rs` | Ordered per-occurrence image custody and mounted metadata/remove-one tray; no file import or image decode |
| `controller/git.rs`, `ui/git.rs` | Acquired RemoteGit read-only actor and one auxiliary status/history/immutable commit-diff pane; no Git mutations |
| `controller/queue/control.rs` | Exact Stop targets, retained compound observers and canonical clear restoration |
| `controller/queue/recovery.rs` | Recovery discovery, correlated claim, local durable proof and matching ACK; draft owner handles the local import transaction |
| `controller/permissions.rs`, `ui/sessions/composer/permissions.rs` | Original responding custody/receipts plus explicit current-source permission choices; processing watermark is not approval |
| `controller/session/transcript.rs` | Original ui-message Presentation and native row transport; no duplicate matching algorithm |
| `controller/session/subagents.rs`, `controller/session/child_inspection.rs`, `ui/subagents/` | Shared inventory plus exact original Inspect/Refresh and bounded evidence; no steering or runtime authority |
| `controller/files.rs`, `ui/files/panel.rs` | Read-only directory actor, scoped tree presentation and explicit file-open intents |
| `controller/editor.rs`, `controller/editor/` | Workspace-owned canonical buffers, original IO, FileResource transitions and ordered local draft persistence |
| `ui/editor.rs`, `ui/editor/preview.rs` | Retained native file input and same-local-text read-only previews; original save/close/conflict owners, independent of session/composer state |
| `model.rs` | Immutable view projection, not another business-state store |

Socket IO, bridge shutdown and workspace release run off the NSH engine thread.
The UI drains a bounded latest-state mailbox; no NSH signal crosses threads.
Owner cleanup asks the worker to stop without joining it. The worker retains the
RemoteWorkspace until it can release it. Selected rows use exact typed keys, not
paths or display labels. The mounted workspace list groups by actual ProjectId,
keeps registry order and empty projects, and retains project-owned disclosure;
equal display names never merge identities. Exact selection changes reveal only
the selected workspace's parent. Disclosure/hydration now calls the original
neutral `octarium_ui_workspace::navigation::NavigationModel`; the duplicate local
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
`ipc/preferences.rs` holds the existing missing-only import bootstrap. Corrupt or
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
`controller/agent/settings.rs` and `ui/settings/session_controls.rs`. Original
Pending/Uncertain receipts retain no-replay custody. RuntimeAttached success and
unlock share full service/session/nonzero-generation validation; legal Applied
revision zero is not rejected. Advertised group, aria and tooltip metadata are
consumed without rebuilding actions; Thinking descriptions remain hover-only.
Remaining settings categories and Terminal are still separate.

The current font group accepts Unified/Ui/File/Terminal requested families,
per-target inherit and fonts-only reset; Terminal is explicitly not mounted.
It does not fabricate installed-font discovery. Typed font updates use the same
preference worker/coordinator's `schedule_fonts`, with appearance/font submission
and durability evidence kept separate. Root UI and File subtrees independently
resolve their domain overrides. A raw resolved Ui family is also passed through
App/conversation/panel to the existing native composer's `fontFamily` prop; no
CSS fallback list is parsed. The native host defers font replacement during IME.
Actual rendered face, glyph fallback, native redraw and terminal fan-out are not
verified by this production source integration.

The recovered session composer mounts one registered app-local NSTextView.
Complete source/authority/request and real native readback gate adoption and the
original Bound acknowledgement; reactive value scheduling is not proof. Stale
revocation can retry from confirmed custody, while post-setter mismatch disables
and quarantines that mount without attributing failed bytes to a draft. Original
edit FIFO, frozen explicit Send and exact Stop lease ownership remain unchanged.
Modern buttons and measured height/reading budgets bound this retained subtree.
The current composer mounts safe advertised slash completion and the existing-image
metadata/remove-one tray; attachment import remains unavailable. See
[the Composer/Git handoff](../../../../docs/plans/11-06-nsh-ui-migration/composer-git-current-handoff.md)
for the current 25-path source combination, production-only checks and open native
gates. The earlier [parallel handoff](../../../../docs/plans/11-06-nsh-ui-migration/parallel-current-handoff.md)
retains the original native, navigation and font evidence.

## Unified style and responsive boundary

The design source is the plan's [Modern contract](../../../../docs/plans/11-06-nsh-ui-migration/design.md)
and [modern preview](../../../../docs/previews/modern.html), not the earlier Quiet
preview or framework defaults. `octarium-ui-theme` with default features disabled
provides the single toolkit-independent `design` token table. `ui/shell/style.rs` maps
opaque RGB fallback roles, background-only material fills and shared metrics into
NSH and standard controls. `ui/shell/material.rs` installs a real macOS BehindWindow
`NSVisualEffectView`, not a simulated wallpaper or a whole-subtree opacity.
The shell tint is 0.72; pane fills are 0.94 light / 0.92 dark. Text, input and
controls remain opaque. Reduce Transparency switches the native backing to solid
live; there is no material preference UI or preference persistence in this slice.
Unmigrated GPUI modules are not a compatibility promise or an alternative runnable
application. Their behavior must be transferred before those modules are retired.

Layout, state and appearance are separate modules so later `ui-*` renderer
replacement can move the appropriate adapter without copying tokens or Backend
logic. Expanded and Wide (at least 900pt) present a workspace rail and a reading
pane with a keyed reactive session list; narrower modes keep one principal
destination and expose Files/Subagents with explicit auxiliary/Back controls.
Layout budgets at most one optional auxiliary, with both composing editors
pinned visible. Subagents reads its own `subagents_visible` directly; no temporary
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
policy, also used by the GPUI wrapper. Backend still owns execution admission,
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
GPUI fallback for missing interaction. Application slash actions, attachment import,
Terminal, remaining settings categories, menus and complete accessibility parity
remain subsequent slices. Model/Thinking choices and Files now have current NSH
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
advertised-agent command list. The current production-source and compilation
acceptance is separate from the historical control counts above: tests remain
paused and native keyboard/IME/accessibility/painted-scroll acceptance is open.
No application slash or `@` file completion is provided.

The current adapter reuses the original discovery and command owners. `DiscoverSessionCommands` retains one original through
startup/discovery; pending/unknown originals keep no-replay custody even when
startup changes opening incarnation. Catalog adoption remains exact-scope, with
current versioned live inventory independent of original admission state. A
receipt without transition lineage cannot grant inventory to a changed opening.
UI discovery latches are scoped by request/session and retire only on exact
submission watermarks; another session is not a window-global lock.

Completion uses the actual UTF-8 caret, replaces the full leading slash token
and preserves the suffix. Metadata and hints are display-only. Only advertised
agent commands appear; application-name collisions require supported explicit
`/agent:` routing, otherwise those suggestions are hidden. Application commands,
`@` files are not implemented by this slice. Agent/Model/Thinking controls have
separate current consumers and do not route through slash completion.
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

`controller/git.rs` retains the already acquired `RemoteGit` on a bounded worker;
`ui/git.rs` consumes status/history and immutable commit/file diff facts. The pane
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

The worker feeds assembled snapshots to the original production
`octarium_ui_message::Presentation::update_read(TranscriptRead::from_snapshot(...))`
and transports immutable rows to NSH. The previous native matching algorithm
has been removed. The native surface does not append deltas or reconstruct
message authority.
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
observation sequence to merge with canonical source order. A full service or
opening-incarnation change resets that retained presentation scope.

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
[the six-module handoff](../../../../docs/plans/11-06-nsh-ui-migration/six-module-current-handoff.md)
for scoped review, current checks and open gates.

Cleanup makes a bounded off-thread attempt to finish local saves; neither window
close nor process exit is a confirmed flush barrier. Unsaved/error status must
not be interpreted as durable storage. Accepted store writes outlive observers,
but abrupt process termination can still lose edits not yet committed.

## Validation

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
