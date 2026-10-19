# Fine-grained UI ownership and editing plan

## 1. Purpose and planning status

The user requested finer UI decomposition and clearer responsibility after the
eleven-package proposal. This refinement targets seventeen packages, retaining
the current nine and proposing eight additions: syntax, Files UI, text UI,
Terminal UI, Subagents UI, settings UI, Shell UI and application UI. This is a
UI-focused plan; the separate parent proposal for logic/Agent-driver packages
does not become implementation scope. No product source changes follow from
writing this plan. B1–B4 behavior, existing tests and failed receipts remain
protected under the [complete B5 plan](./b5-complete-crate-decomposition-plan.md).

The objective is edit locality: a common UI change has one owning module and a
small relevant test target. Packages enforce independent feature interfaces;
private modules distinguish state, commands and rendering inside each feature.
Do not create a package per widget, a generic controller framework, or public
state fields merely to make file moves compile.

## 2. Source findings that determine the split

- Settings, Shell, workspace navigation, persistence, close and placement still
  contain inherent `impl AppView` blocks. Rust cannot move those implementations
  to crates that do not own `AppView`. Existing shared fields must become real
  feature-owned state with typed interfaces before extraction.
- `WorkspaceDock` currently imports Session/File/Terminal panel types and stores
  a concrete `DockPanel` enum. Its tab presentation retains `WeakEntity<AppView>`.
  Replace those composition dependencies with registered panel views and scoped
  close intents; keep real feature close policy outside the Dock.
- `SessionPanel` owns stream projection/geometry, composer/editor bindings,
  attachments, Model/Thinking popups, queue cards and extension widgets. Separate
  those retained state groups and private rendering modules; do not introduce
  another session runtime or draft authority.
- Markdown/retained plain-text code mostly depends on GPUI/theme rather than
  Session state. Its explicit coupling to `information::TOOL_TEXT` becomes a
  caller-supplied text style. This is a substantive text-rendering package with
  source mapping, selection, chunk layout and cache ownership.
- Subagents already uses typed domain observations and a Sessions inspection
  interface. Child stream rendering reuses `render_subagent_stream`; preserve a
  one-way Subagents-to-Sessions dependency through selected exports.
- Terminal UI mixes rendering with concrete Backend runtime access. Isolate a
  Terminal-owned runtime interface and desktop adapter before moving it.
- Global settings includes retained page/selector/preview state and persistence
  intent. Separate that state from application-wide preference application and
  the existing single writer. Composer Model/Thinking remains session-owned.

Source anchors:

| Finding | Current source |
| --- | --- |
| Shared application fields and startup | [AppView](../../../../crates/minipi-workspace-ui/src/ui/app.rs) |
| Shell layout calls feature/application methods | [layout](../../../../crates/minipi-workspace-ui/src/ui/shell/layout.rs), [notices](../../../../crates/minipi-workspace-ui/src/ui/shell/notices.rs) |
| Concrete Dock and AppView callbacks | [Dock](../../../../crates/minipi-workspace-ui/src/ui/workspace/dock.rs), [tab presentation](../../../../crates/minipi-workspace-ui/src/ui/workspace/dock/presentation.rs) |
| Settings state and direct AppView methods | [dialog](../../../../crates/minipi-workspace-ui/src/ui/settings/dialog.rs), [fonts](../../../../crates/minipi-workspace-ui/src/ui/settings/fonts.rs), [syntax](../../../../crates/minipi-workspace-ui/src/ui/settings/syntax.rs) |
| Session retained state and composer coupling | [panel](../../../../crates/minipi-sessions-ui/src/ui/sessions/panel.rs), [composer](../../../../crates/minipi-sessions-ui/src/ui/sessions/panel/composer.rs) |
| Standalone text implementation and remaining style coupling | [Markdown](../../../../crates/minipi-sessions-ui/src/ui/sessions/panel/markdown.rs), [plain text](../../../../crates/minipi-sessions-ui/src/ui/sessions/panel/retained_text.rs) |
| Subagent request ownership and shared child rendering | [inspection](../../../../crates/minipi-sessions-ui/src/ui/sessions/controller/inspection.rs), [child control](../../../../crates/minipi-workspace-ui/src/ui/subagents/control.rs) |
| Subagent view placement mixed with application coordination | [placement](../../../../crates/minipi-workspace-ui/src/ui/workspace/subagents.rs) |
| Terminal UI/runtime coupling | [panel](../../../../crates/minipi-workspace-ui/src/ui/terminal/panel.rs) |

These are current filesystem findings, not claims that old ownership specs or
historical package counts already describe this target.

## 3. Package responsibilities and state ownership

| UI package | Owns | Must remain outside |
| --- | --- | --- |
| `minipi-ui` | Theme/tokens/fonts, reusable controls, panel payload codec, shared GPUI syntax integration | AppView, feature state, Backend/Pi, arbitrary new single-use widgets |
| `minipi-text-ui` | Markdown and literal/plain text, source/selection mapping, chunk layout, retained text leases and caches | Session ordering/tool pairing, draft/model state, file access/authorization |
| `minipi-sessions-ui` | Session handle/client presentation, Stream, composer, messages/tools/extensions and session-scoped notices | Application shutdown, workspace selection, global settings and disk execution |
| `minipi-files-ui` | Tree/editor/panel, retained editor bindings, Files requests and client draft interface | Concrete file executor/store, workspace layout, backend containment |
| `minipi-terminal-ui` | Terminal panel, input/selection/paint/resize, retained terminal UI handles and runtime interface | PTY spawning implementation, login policy, window shutdown decisions |
| `minipi-subagents-ui` | Run tree, detail tabs, browser/child surfaces, local disclosure/selection/draft state | Parent runtime authority, canonical child identity creation, Dock placement persistence |
| `minipi-settings-ui` | Settings pages, selectors, previews, navigation, local pending choices and intent/result interface | Concrete writer, global locale/theme fan-out, session Model/Thinking policy |
| `minipi-shell-ui` | Window chrome, sidebar/header geometry, toolbar, placeholders, global toast rendering/state | Workspace acquisition, request polling, save/close/teardown decisions |
| `minipi-workspace-ui` | Project/workspace navigation widgets, Dock, tab placement, layout codec/restore slots | AppView, concrete feature classes, runtime/draft execution, global lifecycle |
| `minipi-app-ui` | Sole AppView, startup, feature bindings, foreground/resident workspace coordination, restoration, global dialog routing, persistence/shutdown coordination | Feature widget internals, concrete Backend/Pi implementation, duplicated feature state |

`minipi-syntax` owns resource/parser implementation; API/domain/Pi/Backend/i18n
retain the headless responsibilities in the complete plan. Desktop only wires
concrete adapters, initializes GPUI and launches application UI.

Ownership distinctions are strict:

- Backend owns authoritative work, generations, disk effects and receipts.
- Each feature owns its retained view state and entities. AppView holds handles,
  scoped bindings and coordination captures, not a second copy of that state.
- Application UI owns global transitions and their original deadlines/tokens.
- Workspace UI owns physical layout and navigation presentation, while typed
  intents request mutations and feature close decisions from application UI.
- Settings owns displayed choice/pending intent; application preference handling
  reconciles admitted changes and writer results without creating a second store.

## 4. Detailed target UI tree

All entries are intended ownership, not instructions to create empty files.
Create a private child module when existing cohesive code is actually moved
there. Module declaration roots such as `stream.rs` beside `stream/` are omitted
where only the children are relevant; use `foo.rs` plus `foo/`, never new
`mod.rs`. `tests.rs` and `tests/` follow the implementation owner.

```text
apps/minipi-desktop/src/
├── main.rs
├── composition.rs
└── composition/                     # concrete local adapters only
    ├── bootstrap.rs
    ├── workspaces.rs
    ├── persistence.rs
    └── terminal.rs
crates/
├── minipi-ui/src/
│   ├── theme/                       # tokens, typography, palette, fonts
│   ├── components/                  # existing reused controls/selectors
│   ├── panel.rs                     # neutral panel payload codec
│   └── syntax/                      # retained editor adapter, resource entity, jobs
├── minipi-text-ui/src/
│   ├── lib.rs
│   ├── style.rs                     # caller-provided body/tool typography
│   ├── markdown.rs
│   ├── markdown/
│   │   ├── document.rs              # source revisions and document state
│   │   ├── chunks.rs                # windowed block composition
│   │   ├── layout.rs                # width/font-sensitive height cache
│   │   ├── references.rs            # reference definitions and source mapping
│   │   ├── literals.rs              # HTML/unfinished-source preservation
│   │   └── links.rs                 # parse targets and emit open intent
│   ├── plain.rs
│   ├── plain/
│   │   ├── state.rs                 # scoped retained selection/lease slots
│   │   ├── viewport.rs              # visible glyph painting
│   │   └── index.rs                 # source/text indexing
│   ├── selection.rs                 # text-owned selection/Copy integration
│   └── tests/                       # source, reflow, selection and cache tests
├── minipi-sessions-ui/src/
│   ├── handle.rs                    # stable Sessions interface
│   ├── controller/                  # typed service admission/observation adapter
│   ├── resource/                    # one client presentation and draft owner
│   ├── panel.rs                     # retained child composition and Dock facade
│   ├── layout.rs                    # shared Stream/composer reading-column contract
│   ├── stream/
│   │   ├── state.rs                 # retained Stream state, not another transcript
│   │   ├── projection.rs            # display keys, pairing and incremental rows
│   │   ├── rows.rs                  # row dispatch/order
│   │   ├── scroller.rs              # existing virtual-list adapter
│   │   ├── anchors.rs               # follow/restore/reselection
│   │   └── geometry.rs              # pane constraints and measurement adoption
│   ├── composer/
│   │   ├── state.rs                 # existing input/menu/loading UI state
│   │   ├── view.rs                  # input frame and toolbar
│   │   ├── draft_binding.rs         # exact editor-to-slot reconciliation
│   │   ├── submit.rs                # submit intent and accepted/refused handling
│   │   ├── attachments.rs           # image jobs, picker/paste/drop and ownership
│   │   ├── models.rs                # session model list/menu
│   │   ├── thinking.rs              # session Thinking control
│   │   └── queue.rs                 # queue cards and edit/remove intents
│   ├── messages/
│   │   ├── user.rs                  # user bubble and gallery placement
│   │   ├── assistant.rs             # assistant message composition
│   │   ├── thinking.rs              # Thinking disclosure/Copy
│   │   ├── images.rs                # image tile/viewer rendering
│   │   └── content.rs               # prepared typed payloads; no repeat decoding
│   ├── tools/
│   │   ├── row.rs                   # tool icon/disclosure/status interaction
│   │   ├── summary.rs               # compact family-specific summary
│   │   └── sections.rs              # Input/Output/detail presentation
│   └── extensions/
│       ├── binding.rs               # exact request/version/unsent-answer binding
│       ├── input.rs
│       ├── editor.rs
│       └── view.rs                  # extension widgets and reply intent
├── minipi-files-ui/src/
│   ├── handle.rs
│   ├── client.rs                    # actual typed file requests/results
│   ├── persistence.rs               # injected client draft interface
│   ├── surface.rs                   # feature composition, retained resources
│   ├── panel.rs                     # feature Dock facade
│   ├── navigator/
│   │   ├── model.rs                 # pure tree state/generations
│   │   ├── load.rs                  # typed directory request correlation
│   │   ├── row.rs                   # tree row presentation
│   │   └── actions.rs               # expand/open/refresh intent
│   └── editor/
│       ├── resource.rs              # same EditorState, tasks and subscriptions
│       ├── controller.rs            # coordinate operations/close capture
│       ├── view.rs                  # editor region, status and toolbar
│       ├── decisions.rs             # conflict/recreate/close presentation
│       ├── language.rs              # retained language menu
│       └── controller/
│           ├── io.rs
│           ├── drafts.rs
│           ├── external_changes.rs
│           └── syntax.rs
├── minipi-terminal-ui/src/
│   ├── handle.rs                    # retain panels by scoped workspace/terminal
│   ├── runtime.rs                   # narrow local runtime/factory interface
│   ├── panel.rs
│   ├── input.rs                     # key/IME/paste dispatch
│   ├── selection.rs                 # terminal selection/clipboard
│   ├── paint.rs                     # Alacritty display/cursor drawing
│   └── lifecycle.rs                 # bind/change/exit/cleanup UI observation
├── minipi-subagents-ui/src/
│   ├── handle.rs
│   ├── source.rs                    # narrow Sessions observation/inspection client
│   ├── state.rs                     # collapse, selected row/tab, freshness
│   ├── tree.rs                      # ordered run tree
│   ├── details.rs                   # task/transcript/output/metadata tabs
│   ├── browser.rs                   # all-session/run browser
│   ├── agent.rs                     # child Stream/control UI
│   └── panel.rs                     # same surface in Dock/sidebar/float hosts
├── minipi-settings-ui/src/
│   ├── handle.rs
│   ├── state.rs                     # open page, selector and preview lifetime
│   ├── intents.rs                   # typed preference intents/results
│   ├── dialog.rs                    # body/navigation; app routes global Root
│   ├── appearance.rs
│   ├── syntax.rs
│   ├── fonts.rs
│   └── language.rs
├── minipi-shell-ui/src/
│   ├── handle.rs
│   ├── state.rs                     # widths/visibility, ephemeral toast state
│   ├── layout.rs                    # injected view slots and outer geometry
│   ├── chrome.rs                    # title bar/drag/native controls
│   ├── toolbar.rs                   # shell actions
│   ├── placeholders.rs              # loading/empty/unavailable presentation
│   └── notices.rs                   # global toasts and scoped action intents
├── minipi-workspace-ui/src/
│   ├── handle.rs
│   ├── navigator/
│   │   ├── state.rs                 # rename controls and expansion UI
│   │   ├── projects.rs
│   │   ├── workspaces.rs
│   │   ├── sessions.rs              # session list/navigation presentation
│   │   └── actions.rs               # scoped navigation/rename/remove intents
│   └── dock/
│       ├── state.rs                 # real DockArea and slots
│       ├── registry.rs              # neutral panel registration interface
│       ├── presentation.rs          # tab/title/close-intent wrappers
│       ├── snapshot.rs              # neutral persisted layout conversion
│       ├── restore.rs               # saved/pending/unavailable slots
│       └── skin.rs                  # existing public Kit renderer seam
└── minipi-app-ui/src/
    ├── lib.rs                       # application open_app facade
    ├── app.rs                       # sole AppView; feature handles and captures
    ├── startup.rs
    ├── ports/                       # startup/workspace/client persistence contracts
    ├── bindings/                    # translate feature intents; no widget layout
    │   ├── sessions.rs
    │   ├── files.rs
    │   ├── terminal.rs
    │   ├── subagents.rs
    │   ├── settings.rs
    │   └── workspace.rs
    ├── lifecycle/
    │   ├── residency.rs             # all retained workspace feature groups
    │   ├── selection.rs             # ordinary navigation; no implicit stop
    │   ├── removal.rs               # explicit captured removal operation
    │   └── shutdown.rs              # exact all-workspace finalization
    ├── persistence/
    │   ├── capture.rs
    │   ├── restore.rs
    │   └── preferences.rs           # one writer, fan-out and original deadline
    ├── dialogs.rs                   # global Root arbitration/focus/scoped routing
    ├── background.rs                # actual completion/wake coordination
    └── tests/                       # cross-feature/application acceptance
```

Domain/API/backend/syntax files follow the complete plan. The tree deliberately
keeps message/tool/composer widgets as private Sessions modules. They share one
session's draft/projection/selection identities; separate widget crates would
require large interfaces and spread those invariants across callers. The text
engine can be independent without moving session message semantics with it.

## 5. Required interfaces and dependency direction

| Module interface | Input and output | Invariants |
| --- | --- | --- |
| Text rendering | Stable document key, shared source, style, optional file-open intent sink -> retained selectable text | Source mapping/Copy exact; width/font invalidation scoped; no source copy per paint; no Session-specific type or tool style lookup |
| Shell | Small presentation model plus injected view slots -> scoped shell actions | Same retained child entities across render; no backend polling/persistence in layout; no AppView reference |
| Settings | Preference/catalog model plus admission/write results -> typed preference/resource intents | Pending choice wins over late hydration; instant visual application and save error behavior preserved; no second writer |
| Workspace/Dock | Neutral panel registration and snapshot -> select/place/close/layout intents | No concrete feature enum or AppView weak reference; close icon requests policy before actual removal; saved JSON unchanged |
| Terminal | Scoped terminal identity and runtime interface -> panel/exit/cleanup observations | Real PTY owner remains Backend; input/selection/resize work; hidden panels retained; view disappearance is not child reap |
| Subagents | Narrow Sessions read/inspection interface -> exact inspect/control/open/placement intents | Preserve canonical target, parent lease and request identity; one-way Sessions dependency; no mutable SessionResource access |
| Application | Typed feature handles and injected host adapters -> binding/lifecycle/persistence outcomes | Sole application coordinator; original scoped captures, pending handles and deadline; no copied feature widget state |

Use the existing Dock panel-view abstraction through the locked Kit's public
interface. New `PanelRegistration`/`PanelIntent` names denote project contracts,
not a new Dock engine. Preserve panel keys, actual entity identity, focus,
`set_active`/`on_removed`, close deferral and unknown saved-panel behavior.

Bind intents to their original workspace/panel/request scope. A late callback
must not reconstruct its target from whichever workspace is selected then.
Application UI checks the retained binding/capture before dispatching a real
operation; UI placement and display IDs do not confer execution authority.

Subagents can depend on selected Sessions exports. Narrow that interface from
`Entity<SessionResource>` and `WeakSessionsHandle` internals to the actual read/
inspection/control capabilities it needs, preserving the existing request owner.
Do not implement a second inspection state machine or duplicate the transcript
renderer. Application owns the choice of Dock/sidebar/float placement and saved
slots; Subagents owns its retained surface while it changes hosts.

All local production dependencies point downwards:

```text
desktop -> app-ui, Backend, shared-ui
app-ui -> shell-ui, settings-ui, workspace-ui,
          sessions-ui, files-ui, terminal-ui, subagents-ui, API/domain/i18n
subagents-ui -> sessions-ui, shared-ui, text-ui as used, API/domain/i18n
sessions-ui -> text-ui, shared-ui, API/domain/i18n
files-ui -> shared-ui, API/domain/i18n
terminal-ui -> shared-ui, API/domain/i18n as required for scoped runtime values
shell-ui/settings-ui/workspace-ui -> shared-ui, domain/i18n
text-ui -> shared-ui
shared-ui -> syntax, domain
Backend -> API/domain/Pi; API/Pi/i18n -> domain
```

These are allowlists; remove unused edges. Terminal runtime and Files draft ports
live with their consuming feature; startup/workspace/writer ports live in app UI.
Desktop adapters implement those interfaces. Leaf UI packages never depend on
app/workspace/desktop or concrete Backend/Pi. Workspace UI does not depend on a
concrete Session/File/Terminal/Subagents feature. No feature imports another
feature's private module, and no crate implements methods on foreign `AppView`.

## 6. Concrete source-to-owner migration

| Current implementation | Final owner |
| --- | --- |
| Workspace `ui/app.rs`, `ui/launch.rs`, startup and application test fixtures | app UI |
| Shell `background.rs`, `close.rs`, `persistence.rs` | app UI background/lifecycle/persistence; concrete effects behind desktop adapters |
| Shell `layout.rs`, `chrome.rs`, visual toast portions of `notices.rs` | Shell UI; application dialog/decision methods move to app UI |
| Workspace navigation/sidebar renderers and rename controls | Workspace UI navigator; registration/removal dispatch is app UI binding |
| `workspace/dock*`, snapshot conversion and placeholder slots | Workspace UI; feature-close routing and snapshot scheduling are app UI |
| `workspace/residency.rs`, `switch.rs`, `teardown*`, registration authority | app UI lifecycle/bindings, preserving actual Backend operations |
| `workspace/files.rs`, `session_commands.rs`, app file-opening logic | app UI bindings/restore; widget implementation remains feature-owned |
| Workspace session catalog state and rendering | Borrowed feature reads + Workspace navigator presentation + app coordination; no second execution/projection owner |
| Workspace `ui/settings/*` | Settings UI rendering/local state; app UI preference application, writer results and global Root routing |
| Workspace `ui/terminal*` | Terminal UI; app UI retains scoped feature group and coordinates final close |
| Workspace `ui/subagents*` and view wrappers from `workspace/subagents.rs` | Subagents UI; app UI keeps placement/restoration and feature bindings |
| Sessions `panel/markdown*` and `panel/retained_text*` | Text UI; tool/body typography becomes caller input |
| Sessions `panel/presentation*`, transcript/scroller/geometry | Sessions stream private modules |
| Sessions composer/attachments/draft binding/model/thinking/queue | Sessions composer private modules |
| Sessions content/information/rows/tool summaries | Sessions message/tool private modules, retaining prepared payload/cache identity |
| Sessions extension widgets and binding | Sessions extension private modules |

Do not move an entire mixed file without splitting its actual responsibilities.
Do not expose AppView's fields or a generic `with_app` callback to defeat the
new ownership. Keep application-only `impl AppView` blocks within app UI.

## 7. Implementation stages

This sequence supersedes the unexecuted P0–P7 proposal. Every stage has one writer,
one Cargo owner and a frozen path/test/interface record. Capture the current dirty
checkout and index before implementation; phase completion does not imply a commit.

| Stage | Deliverable | Required focused gate |
| --- | --- | --- |
| S0 | Inventory source/tests/resources, foreign-AppView dependencies and original receipts | All logical cases mapped; exact index and external resolution protected |
| S1 | Extract syntax core | Seven core cases and all thirteen current syntax identities accounted; corpus unchanged |
| S2 | Resolve neutral Files policy/drafts/version/encoding and host contracts | Actual typed save/recreate/re-open/error parity and serialized values pass |
| S3 | Activate typed Files and extract Files UI, after actual syntax scheduling seam works | Feature/control/integration consumers compile and actual retained editor/close/draft cases run |
| S4 | Isolate Text UI and its own retained source/selection/cache tests | Copy/source/reflow/reference/unfinished-source/virtualization controls; Session behavior preserved |
| S5 | Extract Terminal UI through actual runtime interface | Real PTY cleanup and retained UI input/selection/focus tests |
| S6 | Extract Subagents UI through narrow Sessions interface | Existing run identities, inspection/control, child rendering and same-surface rehosting |
| S7 | Extract Settings UI and application preference intent handling | Early choice/hydration, failure visibility, selector retention, live theme/locale/font behavior |
| S8 | Extract Shell UI with injected views and scoped actions | Geometry/chrome/toolbar/toast/focus and retained child identities |
| S9 | Move sole AppView to app UI, finish narrow Workspace/Dock and desktop wiring atomically | Acyclic graph, actual close-before-remove, saved Dock parity, startup/residency/shutdown and unchanged launch command |
| S10 | Refine Sessions internal Stream/composer/messages/tools/extensions ownership | Original causal draft/image/queue/extension and source/anchor/performance controls preserved |
| S11 | Final all-target/feature/test verification and source-bound review | Complete plan's structural/behavior/preservation gates plus edit-locality checks below |

S3 includes the original P4 scheduling requirement before any crossing parser
test fixture is moved. S5–S8 can be prepared through in-crate interfaces before
their physical relocation. S9 must move AppView and remove foreign inherent impls
as one coherent integration change. Keep a temporary workspace-owned application
host until then; intermediate success never establishes final ownership.

Existing compile/test failures are repaired only when needed to verify a changed
interface, with their original receipts and assertions retained. This plan does
not require a broad test-repair pass before the first extraction.

## 8. UI editing map

| Requested change | Primary owner | Expected extra owner only when behavior crosses a real interface |
| --- | --- | --- |
| Global color/radius/typography token | shared UI theme | relevant rendering consumers for visual verification |
| Markdown spacing/selection/reference/Copy/reflow | Text UI | Sessions/app controls that prove composition/focus |
| User bubble/gallery or assistant/Thinking appearance | Sessions messages | shared tokens if the design is global |
| Tool hover icon, disclosure and Input/Output spacing | Sessions tools | Text UI only when generic text behavior changes |
| Send/Enter/IME, attachment UI or Model/Thinking menu | Sessions composer | controller/API when actual command semantics change |
| Queue restoration/extension reply correctness | Sessions composer/extensions + original controller authority | Backend/API for admission/receipt behavior |
| File tree row, editor header/language/conflict presentation | Files navigator/editor | Backend only when canonical file behavior changes |
| Terminal cursor/selection/paste or rendering | Terminal UI | Backend terminal for real PTY/environment behavior |
| Subagent tree/detail tabs/child control presentation | Subagents UI | Sessions inspection interface if dispatch semantics change |
| Settings page layout/selector/preview | Settings UI | app preference binding for application/durability semantics |
| Outer sidebar width/title bar/toasts/loading placeholder | Shell UI | app binding when source/lifetime of the state changes |
| Dock tabs/splits/restore slots | Workspace Dock | app binding for policy, persistence or real feature closure |
| Project/workspace/session list row or rename field | Workspace navigator | app binding for actual registry mutation |
| Workspace selection/removal/window shutdown | app UI lifecycle | actual feature and Backend owner controls |
| Local startup config/storage/runtime construction | desktop composition | corresponding local port contract |

Small styling changes should stay in their primary owner unless a shared token
is intentionally changed. A feature should expose its intent/read interface;
the application should not reach into that feature to adjust row spacing.

## 9. Test and retention requirements

Move private renderer/selector/input tests with their implementations; move real
cross-feature fixtures to app UI. Workspace tests exercise registered panel views
and layout behavior without importing real feature internals. Application tests
compose real public features and actual headless fixtures. No headless crate
gains a GPUI dependency, including through dev/build graphs.

Track all existing tests, assertions, ignored reasons and instrumentation users.
Renderer cache/counter assertions belong at the text owner. Cross-feature tests
retain their actual source/focus/reflow/selection assertions through public
composition. If moving a private observation would lose an original check,
establish a meaningful owned fixture or actual performance observation interface
before relocation; do not hide the case, export every counter, or enable hidden
features to recover consumer `cfg(test)`.

Grouping state or adding retained child views must preserve the original editor,
selection handle, disclosure, scroll, image job and pending request identities.
Pass shared immutable values/borrowed reads; do not rebuild whole transcript or
clone document strings on each render. Keep Stream and composer on their existing
shared reading-column contract. Retain input/IME/focus routing and same-entity
search/undo behavior. A larger package count is not evidence that these hold.

Add architecture guards for the intended package graph, absence of AppView in
leaf UI, absence of concrete feature types in Workspace Dock, and owner-local
module exports. Verify structural behavior through source/metadata checks and
actual UI behavior through the existing Rust/GPUI controls. Do not replace either
with style-description tests. The full warning/failure/native qualifications in
the complete plan continue to apply.

The practical final gate is the editing map: each listed common UI change must
have an identifiable private module, owner-local test entry and narrow interface.
Independent reviewers must flag any feature change that still requires editing
unrelated AppView fields, adding a reverse dependency or sharing mutable UI state.
