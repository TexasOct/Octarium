# UI module guidelines

[UI contracts](README.md) · [Spec index](../README.md)

## Scope and public boundary

Use this guide when adding or reorganizing GPUI application UI code. The UI
module renders typed state and dispatches commands. Pi process/protocol work
belongs to `crates/pi/src/`; replayable projections and workspace identities
belong to `crates/domain/src/`; file policy, retained sessions, persistence
and neutral workspace contracts belong to `crates/backend/src/`. Theme
definitions and tokens belong to `crates/ui-theme/src/`; feature-independent
widgets belong to `crates/ui-component/src/`. The retained editor highlight
adapter and its resource service belong to `crates/ui-syntax/src/editor.rs` and
`editor/`, and docking/hosting belongs to `crates/ui-framework/src/`.
See [Directory Structure](../architecture/directory-structure.md) for current package owners and
[Workspace Dock Snapshot](../workspace/workspace-dock-snapshot-contract.md) for GPUI dock
conversions and panel construction.

Feature crates own their application entry points and GPUI state. Each consumer
depends on `octarium-ui-theme` and `octarium-component` directly and keeps any local
`theme` alias; there is no shared facade crate to import through, and the
implementations live only in `octarium-ui-theme` and `octarium-component`. Keep child
modules private by default. Add `pub(super)` or `pub(crate)` only when a real
sibling or crate-level caller requires it. Do not expose nested UI paths as
public API unless they are an intentional shared capability with real callers.

## Shared UI ownership

The shared implementation roots are below. Feature-internal module trees and
their package owners are listed in [Directory Structure](../architecture/directory-structure.md).

```text
crates/
├── ui-theme/src/
│   ├── lib.rs                    # theme definitions, tokens and registration
│   ├── apply.rs                  # theme application
│   ├── fonts.rs                  # retained font resolution
│   ├── palette.rs                # palette derivation
│   └── preset.rs                 # theme presets
└── ui-component/src/
    ├── lib.rs                    # shared component module declarations
    ├── controls.rs               # compact outline and icon actions
    ├── dialog.rs                 # dialog surfaces and confirmations
    ├── input.rs                  # shared Input and Textarea presentation
    ├── menu.rs                   # command-menu bounds and attachment traits
    ├── overlay.rs                # Tooltip, HoverCard and Popover presentation
    ├── pane_tabs.rs              # pane headers and tabs
    ├── selection.rs              # selection registration and probes
    ├── selector.rs               # retained selectors
    ├── settings.rs               # shared settings action and value controls
    └── test_support.rs           # cfg(test) themed setup for component tests
```

App, controller and panel tests stay beside their implementation in their owning
feature crates. Keep fixtures in the lowest actual reuse scope described by
[Testing Guidelines](../engineering/testing-guidelines.md). Use `foo.rs` module roots with
`foo/` children throughout owned
source. Create a submodule when it isolates a cohesive concern, has meaningful
callers, or enables focused tests. Avoid empty placeholder modules or moving code
solely to hit a file-size target.

## Module responsibilities and dependency direction

- `app` composes feature and shell surfaces. It owns top-level GPUI state and routes interactions through typed methods.
- `shell` owns the application frame, platform chrome, global background events, close sequencing, and UI persistence orchestration. It does not decode raw Pi protocol or own filesystem containment.
- `workspace` coordinates workspace navigation, dock state, and file surfaces. It consumes identities from `domain::workspace`, validated snapshots from `workspaces::dock`, open-tab registration from `workspaces::registry`, and file operations from `files`.
- `sessions` coordinates session presentation and lifecycle. It consumes typed runtime/projection contracts from `pi` and `domain`; it must not duplicate protocol decoding.
- `settings` owns appearance preference UI. Theme definitions and token ownership stay in `octarium-ui-theme`.
- `octarium-component` contains feature-agnostic widgets with multiple real call sites. A single-use widget stays with its feature until reuse is demonstrated. Session status and shell notice chrome stay in their feature modules; `component/src/controls.rs` owns shared compact outline and icon actions.
- A Rust descendant may access its ancestor's private items; a sibling cannot. Moving `AppView` to `app.rs` changes that relationship. Keep fields private and define narrow accessors or grouped state contracts for cross-feature coordination. Methods defined in a child module need an explicit restricted visibility when called from its parent. Do not expose every field or add a forwarding method solely to mask a wrong boundary.
- `test_support` exists only under test configuration and is not a production API.

Dependencies point from app/features to shared UI components and existing service/domain contracts. `components` must not depend on `app`, `workspace`, or `sessions`. Avoid sibling-module cycles. Use narrow methods, callbacks, or sink traits at integration seams instead of widening field visibility.

## Application shortcuts

All Octarium-owned shortcut definitions and registration live in
`crates/ui-component/src/shortcuts.rs`. Its catalog owns stable command IDs,
macOS/other-platform keystrokes, contexts and display hints; the private
`shortcuts/actions.rs` module declares neutral Action types. Feature crates
consume those types rather than introducing another application keymap. Existing
Settings, Workspace and Files action paths are compatibility re-exports of the
same types, preserving serialized action names.

Call `octarium_component::shortcuts::init(cx)` before native menu/window creation.
`octarium_ui_app::init` delegates to it, and embedded hosts/legacy feature init
functions may safely do the same: a GPUI Global makes registration idempotent
per App, not per process or window. UI shortcut hints come from
`shortcuts::Shortcut::hint()`, not separate platform strings.

The catalog also owns `NewAgent` (Cmd/Ctrl+N), `NewTerminal`
(Cmd/Ctrl+Shift+T) and `OpenSubagents` (Cmd/Ctrl+Shift+A). AppView routes creation
through the selected owner's captured callback and live focused Dock group;
closing/switching roots reject it. Outside a panel, the single center group or
empty root is preferred, then the first visible split group. Creation entries
use the fixed, locale-independent names `Agent` and `Terminal`.

Features retain `.on_action` handlers, focus paths, enabled/closing checks,
IME guards, resource identity and side effects. Global search/settings/save and
scoped retained-text SelectAll/terminal Copy/Paste share this registry. Terminal
clipboard commands apply only in `TERMINAL_CONTEXT`; ordinary Ctrl+C/V continue
to the PTY. Kit-owned text editing, menu/list navigation, composer completion
handling and terminal protocol key encoding remain their owners' input semantics,
not application shortcut settings to register globally. This consolidation does
not add a user-remapping settings page or persisted keymap schema.

Add new commands to this catalog, attach their handlers in the owning feature,
and verify both platform definitions and actual focused dispatch. The
`production_shortcut_bindings_have_one_shared_owner` architecture test rejects
production `KeyBinding`/`bind_keys` use elsewhere; test-only fixture bindings are
excluded. The shared module must not depend on feature crates to discover actions.

## Shared components

Font settings live in workspace UI's `settings/fonts.rs`, with the optional
family model in `octarium-domain::settings::fonts` and live font resolution in
`octarium_ui_theme::fonts`. Keep all four choices optional and use the retained
searchable Select for the installed font catalogue. UI font changes apply to
the theme, composer and Markdown; Terminal/File each resolve their own area.
`theme::fonts::reading_family` shares the existing macOS Helvetica Neue
compatibility fallback between composer and Markdown for the virtual
`.SystemUIFont` default. The pinned Kit wraps by per-character measurement,
which undermeasures contextual CoreText system-font runs: clipping or extra
fixed padding alone does not correct that discrepancy. Preserve explicit
installed font choices. Markdown chunk layout keys include the resolved body
family so a font change retires old heights to estimates. The
`native_input_width` test uses real CoreText with TestWindow, verifies original
source and horizontal containment after live font/width changes, and retains a
raw-system-font control that reproduces the problem; it is not a desktop
screenshot acceptance test.

Before extracting a component, search for existing implementations and callers. Promote a widget into `components` when at least two feature areas use the same presentation/interaction contract and its API can stay independent of their internal state. Keep feature-specific styling, state transitions, and callbacks at the feature boundary.

Current examples:

- `components::controls::compact_outline(id: &'static str) -> Button` is used by shell notices, workspace navigation, and session composer controls. It applies the project's compact outlined action style; each caller owns its label and callback.
- `sessions::panel::SessionPanel::tab_status` stays with its feature. It renders the Dock status indicator from retained runtime/phase state and uses the pinned opacity animation's reduced-motion behavior.
- `shell/notices.rs::notice_bar` stays private to that module; only the derived background-input notice renders it now.

The shell's notice surface is a floating toast stack, not an inline bar. `ShellState::notices` keeps entries oldest first; `push_banner` records an error and collapses a duplicate message already on the stack. `push_notice(NoticeKind::Info, ...)` records nonblocking reminders, including explicit file opens outside the current workspace. `AppView::render_toasts` renders the stack as the last child of the app root, absolutely anchored `bottom(spacing::LG)`/`right(spacing::LG)` at `px(380.)` wide (capped at `relative(0.92)`) with a `shape::PANEL` radius over `surface_container_high`, so no pane's `overflow_hidden` can clip it. Error toasts carry an error accent/CircleX; information toasts use primary/Info. Each has a compact ghost Close button that calls `ShellState::dismiss_notice`. An outstanding project-removal decision renders as the bottom card of the same stack with Retry/Cancel. `render_background_notice` and `render_session_close_decision` stay inline because they are state projections or blocking decisions, not accumulated errors. Do not reintroduce a single `banner: Option<String>`; that field is gone and the shell owns the stack.
- `crates/ui-component/src/test_support.rs::init_themed_app` is reused by controls and pane-tab tests. It stays under `#[cfg(test)]` and is not a cross-crate fixture API. Feature and backend tests own their own fixtures at their actual reuse scope.

Do not add fake consumers to justify a shared module or create generic wrappers without repeated, meaningful project behavior.

### Style tuning entry points

| Change | Source owner | Consumers and limits |
| --- | --- | --- |
| Preset identity and Quiet color roles | `crates/ui-theme/src/palette.rs`, `MaterialTokens::current` in `lib.rs` | Preserve the compatibility API name and eight persisted primary/seed identities; resolve active semantic colors each render. |
| Spacing, shape, typography and dimensions | `crates/ui-theme/src/lib.rs::{spacing,shape,typography,sizing}` | Reuse named roles. `VALUE_CONTROL_HEIGHT` retains the existing 40 px frame; `FIELD_LABEL` retains 13/16 field typography. |
| Compact icon commands and outlined actions | `crates/ui-component/src/controls.rs` | Shell and feature consumers share `icon_action`; callers supply IDs, labels, state and callbacks. |
| Standard and content-shaped buttons | `controls::{button,content_button}` in the same module | Features construct buttons here before choosing meaningful variants and sizes. |
| Resource/list toolbar commands | `controls::{action,quiet_action}` | Shared semantic density and default/ghost treatment; use stock icon/label content instead of a local button skin. |
| Preview and swatch choices | `controls::selection_tile` | Shared neutral surface and selected/toggled state; features retain preview geometry, values and callbacks. |
| Input and Textarea | `crates/ui-component/src/input.rs` | Shared field defaults; callers retain entities and established embedded/transparent layouts. |
| Tooltip, HoverCard and Popover | `crates/ui-component/src/overlay.rs` | Shared overlay boundary; Kit owns behavior and themed surfaces. |
| Popup, dropdown and context menus | `crates/ui-component/src/menu.rs` | Bounded, scrollable menus; app attachment traits preserve stock focus and dismissal. |
| Value selector defaults | `crates/ui-component/src/selector.rs::select` | Stock Kit Select with shared frame, inset, radius and semantic colors; compact contexts may override dimensions. |
| Settings form selectors | `crates/ui-component/src/settings.rs::value_select` | Fonts, Language and syntax themes share the neutral container fill and focused/open border without an outer ring. |
| Dialog and confirmation surfaces | `crates/ui-component/src/dialog.rs` | Shared surface chrome; feature owners retain callbacks, modal state, focus and dismissal. |
| Dock tab/strip presentation | `crates/ui-component/src/pane_tabs.rs::{dock_tab,dock_tabs}` | Framework and Workspace share styles while their renderers retain scrolling, dragging, close and toolbar behavior. |
| Registered sidebar pane recipes | `crates/ui-component/src/pane_tabs.rs` | No current production callers; source presence and fixtures do not establish adoption. |
| Font families | `crates/ui-theme/src/fonts.rs` | Preserve inherited preferences and retained text/editor ownership. |
| Product icon family | `crates/ui-theme/src/icons.rs` and `crates/ui-theme/resources/icons/` | One 24-unit outline family at a 1.65 stroke installed at the executable boundary; Files tree Atom Material artwork stays in `ui-files`, and a new Kit icon needs a drawing here. |

Put repeated presentation in these owners and keep page-specific layout next to
its feature. Recipes return stock controls; they do not own commands, focus,
selection or overlays. New layout should use rem helpers or component sizes.
Framework and Message depend on the shared component layer for these constructors.
Production common-control construction and menu trait imports must pass through
this layer; `ui_architecture` checks the boundary. Kit types remain legal in
signatures. `MenuTrigger` is a stateless adapter for Kit's private dropdown type.
Quiet updates shared shape roles, not every consumer override or pixel-based
layout. Preserve font fallback, rem and zoom paths; verify wrapping and containment
for actual adopters. The current roles, staged adoption and immutable Kit/input
limits are defined in the [style system](ui-style-system.md), not in the browser
preview's temporary accent picker or layout behavior.

The [production component inventory](ui-component-inventory.md) records actual
source sites, indirect uses and duplicate-count exclusions. Short presentation
recipes use inline hints; no measured runtime speedup is implied by that choice.

The user-approved foundation stage may register the six source-backed interfaces
in [UI Component Foundations](ui-component-foundations-contract.md) before
consumer migration. Their focused tests and narrow documented `dead_code`
allowances do not establish production adoption. Keep the separate migration
confirmation and remove allowances when real callers adopt them.

## Workspace dock appearance

The production renderer in `crates/ui-framework/src/dock/skin.rs` installs
app-owned `DockAreaRenderer` and `TabGroupRenderer` implementations through the
locked Kit's public seam. Delegate stock group actions, active-panel caching,
drop indicators, side-dock resizing and unknown-panel construction to `DockSkin`.
Keep layout mutations and snapshot ownership in the existing dock engine and
workspace coordinator. Registry source and global border tokens stay unchanged.
The compatibility renderer in `crates/ui-workspace/src/dock/material.rs` still
has its own legacy card insets; do not infer production geometry from it.

To reduce nested framing, `crates/ui-shell/src/view.rs::pane_surface` now fills
each resizable slot without outer gutters or rounded pane cards. Production Dock
split/group frames likewise add no card inset; content frames are square and
in-pane tab headings are flat with a fine lower boundary. Resize handles paint
an `outline_variant` hairline (`focus` while active), retaining the engine's hit
area. Do not add flex gaps between slots or rewrite persisted split sizes for
visual spacing. Tabs retain `shape::CONTROL`, neutral raised selection with
`on_surface` and a separate hover fill, not `primary_container` selection.

The Shell owns one 42 px window-wide native band with the Octarium brand and real
project/workspace context. Dock tabs and the drawer heading sit below it. Keep the
88 px macOS drag minimum and 280/480/180 px navigator/center/drawer minima. Native placement, restoration,
controls and window dragging remain governed by
[window chrome](gpui-window-chrome.md); no browser-style automatic single-column
rule is adopted. The right drawer is one continuous region below its heading,
not sibling menu/content cards. Its inset choice uses `surface_container`, a
fine boundary and nested `SEGMENTED_CONTAINER` (8 px) / `SEGMENTED_ITEM` (5 px)
radii. Stock small, compact Buttons retain focus, keyboard activation, labels
and controlled selected/toggled state. Files/Subagents switching keeps retained
views and existing placement authority.

`crates/ui-workspace/src/navigation.rs` and `navigation/rows.rs` render project
headings without a card, count or accent fill. Projects expand/collapse through
standard content Buttons; disclosure survives projection hydration. Workspace
rows share the inset search field's outer edges, with the child hierarchy
expressed inside the row. The smaller `NAVIGATION_LABEL`/`NAVIGATION_ICON` roles
leave Dock/drawer typography unchanged. Workspace selection and active rename
surfaces retain accent colors, including on hover. Primary add actions stay
visible; secondary menus reveal on row hover, menu keyboard focus or while open,
without losing Tab/Enter access. The fixed footer has an inset separator, labeled
Settings action and platform shortcut hint.

Cmd/Ctrl+K and the inset search trigger open the application-owned standard
Command palette. It filters registered workspace names and actually mounted
session/file tab labels in visited workspaces, including project/workspace
context; it does not claim an all-history index. Selecting a result uses normal
navigation then selects the captured panel identity. Escape closes immediately
and restores focus even with a query. Cmd/Ctrl+, opens the retained Settings
surface, also when the sidebar is hidden. Native bootstrap registers these
bindings through `octarium_component::shortcuts` before window/menu creation;
AppView also initializes that idempotent registry for embedded hosts. Production Dock creation controls keep `controls::quiet_action`, the
original target NodeId, creation menu items and callbacks.

This adoption does not remove legacy `shape::PANEL` (8 px),
`shape::APPEARANCE_PANEL` or feature-owned child surfaces. In particular,
`crates/ui-framework/src/dock/empty.rs::center_placeholder_card` still owns its
padded `shape::PANEL` empty-state surface; it no longer defines the mounted
production Dock's frame geometry. `shape::MAJOR_SURFACE` follows `WINDOW`
(12 px), while `MESSAGE` (10) and `DIALOG` (12) remain separate roles.

An empty selected workspace centers a compact column of the currently registered
Dock actions (Agent, Terminal, Subagents). Use the same labels
and callbacks as the tab toolbar, with 48 px rows, semantic icons, quiet container
fills and trailing chevrons. Keep the column within 360 px and the available pane
width. Opening the first page hides the launcher; closing the final page restores
it. `DockHost::mount_surface` observes the retained area through its surface view. The
empty center root is accepted as a creation target only while empty; Kit creates
the first tab group on insertion. Other targets retain tab-group validation.
With no workspace selected, the shared placeholder offers Add project through
the existing navigation admission path.

For remaining feature-owned cards, the element that paints the bottom strip owns
the bottom corners; this is not a requirement to round the production Dock frame.
GPUI's `ContentMask` carries only `bounds`, so `overflow_hidden` clips with a
rectangle and never with a rounded path; a rounded ancestor background cannot
round a child that paints over it. `SessionPanel` retains its own
`rounded_b(shape::PANEL)` root. This remaining feature override does not restore
an outer Shell card or imply that every panel root needs a radius.

Nothing inside a panel may overflow the card's bottom edge either, or it covers
that radius the same way. GPUI's default `display` is `Display::Block` and its
default `position` is `Relative`, so a child with `.size_full()` resolves its
100% height against the parent's content box while any margin pushes the result
past the parent. `FilePanel`'s editor viewport is positioned by
`.absolute()` with `top`/`left`/`right`/`bottom` set to `spacing::XS` for exactly
this reason: the earlier `.m_1().size_full()` combination overflowed the body by
4 px, and the enclosing rectangular clip sliced the card's bottom into square
corners. Inset fills by position, not by margin, and use padding on the parent
when a fill needs a margin-free inset.

Do not rely on the `content_frame` radius to reach through a child, and prefer
the radius over adding `overflow_hidden` to a panel root, which would clip
dialogs and popovers for no gain. `ElementSnapshot` exposes no style fields, so
verify these corners by source inspection and native review.

The legacy detached `files-panel-heading` composition below is not the current
Shell-owned drawer choice. Its earlier menu uses `surface_container_low`, full
`shape::PANEL` corners and a 32 px row with `spacing::SM` horizontal padding
and no vertical padding. Its `files-panel-actions` tab list
starts with the selected `files-panel-files` entry (`FilesText::PanelHeading`),
using the Dock's 32 px control height, `shape::CONTROL`, label typography and
`primary_container`/`on_primary_container` colors. Adjacent capabilities share
this menu. `files-tree-navigator` is a separate `surface_container_low` card
with the same width and radius. Verify their separation and dock top/bottom
alignment through `navigator_fills_surface_without_a_lower_editor_placeholder`,
`file_panel_heading_matches_the_pane_title_row`,
`opening_and_closing_the_files_pane_reallocates_the_card` and
`shared_files_sidebar_switches_sources_without_recreating_either_view`.
Localized navigation and composer labels carry leading Lucide icons in their
renderers: FolderKanban for Projects, Files for the file tabs, Bot for model and
Subagents controls, Brain for thinking level, and ListTodo for queue-mode labels.
Use the existing Kit icon catalog, 14 px tab glyphs and 16 px heading glyphs,
with spacing tokens and inherited semantic foregrounds. Keep the translated
strings and accessible names separate from the decorative icons. The image
viewer's Close control is icon-only; SessionImageClose supplies its tooltip and
accessible label in the current locale.
Use base `Tabs`/`Tab` for collection/tab semantics, scroll the displayed visible
tab into view, and map filtered visible positions to original panel indexes in
selection and drop callbacks. A group with no visible panels draws no tab bar.

Workspace groups always draw tabs, including a single panel. Resource-aware
close buttons remain in `presentation.rs`; stock closable-tab and side-dock
toggle controls are not enabled for this center-only workspace. Preserve the
draggable/droppable and collapsed-group checks, both panel and host-owned drag
payloads, and trailing-space reorder/append behavior. Toolbar zoom/restore and
menu actions use the stock action path with typed application translations.
Run `ui::workspace::dock::skin::tests` for real virtual-window tab activation,
drag reorder, menu zoom and restore, plus the existing app close/switch tests.

## Settings secondary windows

One gear opens the stock Root-hosted settings dialog from the rail or, when
collapsed, the conversation header. Cmd+, / Ctrl+, opens the same surface.
`crates/ui-settings/src/view.rs` retains the selected section and syntax preview; its registered
builder resolves current appearance, locale and resource state on every render.
Appearance, Code highlighting and Language use existing setters and the activated
preference writer. Reset affects only the selected page. Scheduling is not durable
save success; existing save errors remain visible through the shell notice owner.

Keep category navigation and footer fixed while the content column scrolls. The
Appearance category mounts Theme colors, Code highlighting and Fonts together
as a continuous list. Its child labels jump to section anchors without hiding
other sections; selection continues to define the scope of Reset. Search filters
the navigation labels only. Collapsing navigation does not collapse content.
Each newly opened dialog starts at the top of Appearance. The dialog uses the
920 × 800 cap and viewport constraints from stock Dialog; the
appearance sample is 240 px tall and its two columns stretch to that height.
Mode tiles share a 500 px maximum row, with 64 px scenes inside 108 px controls.
The highlighting sample retains an EditorState
and EditorSyntax as its parsing owner against the accepted registry, but paints
five fixed StyledText lines without mounting an interactive Editor. There are no
line numbers, indent guides or inner scroll region; wheel input over the sample
belongs to the Settings content column. Relative sample/line metrics keep all
five lines within the fixed preview when interface text grows. Theme/resource
refresh recolors through the existing adapter without replacing source text,
and an editor observation redraws the static styles after asynchronous parsing.
The caption uses application chrome while the code paints the selected/fallback
syntax palette's background. Close retires only its preview and observation.

Category navigation keeps neutral text and icons without a persistent selected
fill or accent. Pointer activation jumps without leaving a focus outline; keyboard
navigation retains a 1 px inset focus outline. Keep the explicit localized
accessible labels, selected semantics, roving tab stops and left-aligned rows. Appearance
controls use thin outlines and neutral surfaces, with the accent reserved for the
selected outline and label. Color swatches wrap into two columns in narrow windows.
The settings rail uses the opaque sidebar surface with one trailing separator;
search uses the opaque inset fill and INPUT radius. Appearance subsection labels
are neutral secondary text, and samples use flat Quiet surfaces instead of nested
perimeter outlines. The fixed footer has one quiet top separator.
The settings search uses a subdued filled field with a 13 px search icon, 10 px
horizontal insets and a thin border only while focused. Its height is 36 px on
desktop and 32 px in the stacked narrow navigation. Hover slightly lifts the
surface. Settings selectors share the neutral container surface and retain
the focused/open border without an outer ring; the Language trigger is capped
at 360 px and shrinks with the content column.
Font settings use a compact row: target and resolved family on the left, a
260 px selector on the right, and an unfilled 13 px sample below. Below a 900 px
window width, the selector stacks under its label. Samples keep the resolved
family and wrap naturally. The last Appearance section reserves at least the
content viewport's inner height so its heading can align near the top when
selected, without leaving the preceding section visible above it.
The footer contains Reset, an empty flexible spacer and Done, without the
immediate-application reminder.

Syntax resources use a padded themed surface with compact wrapping actions and
secondary path/status text. Keep the preview header in the application palette
while its editor area retains the selected syntax palette's background. Resource
status must be captured before synchronizing mutable Select state; holding a
resource read across that synchronization conflicts with the mutable App borrow.

`octarium_component::settings::value_select` is the common presentation for font,
syntax-theme and Language controls. It composes `selector::select`, using
`surface_container` with `on_surface`, an `outline_variant` border and the stock
focused/open border without an outer ring. The shared frame uses
`sizing::VALUE_CONTROL_HEIGHT` and `spacing::MD` insets; its Quiet radius belongs
to the shared selector recipe, not a page-local override.
The Language trigger remains capped at 360 px and font controls retain their
responsive 260 px parent. Callers own their retained `Selector` state, choices,
accessible names and commit callbacks; Kit Select owns keyboard navigation,
search, popup focus and dismissal. `Selector::sync` keeps the active query and
retained entity while reprojecting current values. Locale retains its existing
selection guard and deferred commit. Compact selectors elsewhere keep their
existing dimensions and presentation.

Tests must activate painted gear/page/selector/reset/Done controls under normal
Root initialization and cover locale/theme refresh, retained preview, Escape,
keyboard reopening and the collapsed rail. Resource tests traverse actual import
and reload, using real wheel input to reveal controls below the preview. Existing
locale selection-retention tests additionally isolate the production Language
page selector beside their text fixture; those are menu evidence, not modal pixel
evidence. See the active task's native evidence for actual passes, original reds,
baseline controls and remaining acceptance limits. Virtual windows do not establish
compositor screenshots or OS accessibility.

## Session stream presentation

Keep assistant prose and outer operational/information/diagnostic bodies unboxed on the shared transcript surface. A content-sized, right-aligned user question uses `MaterialTokens.surface_container_high`, `theme::shape::MESSAGE` (10 px), and the existing spacing tokens; its text remains left aligned. Cap the surface at 74% of the actual reading region, or 78% in the narrow tier (reading width at most 640 logical px). Short questions remain intrinsic. Use compact turn spacing from the shared row owner rather than a full body-line inset on every side. Expanded action chains use one opaque `surface_container_high` chrome inset with `shape::CONTROL` and single child separators, not nested filled payload cards. Standalone structured information can retain its own code surface. Keep assistant and operation content left-aligned, without avatars, tails, shadows or outer borders.

`information.rs` owns leading slots, text columns, disclosure and payload placement for every non-prose transcript kind. Tool/Terminal and actual Thinking bodies collapse through `InformationKind::supports_disclosure(&self) -> bool`, used by both projection and renderer dispatch. Keep `is_tool` as tool classification. Interactive headers use `DISCLOSURE_HEADER_HEIGHT` (36 px), one `SEMANTIC_ICON_SLOT` (20 px with a horizontally centered 16 px glyph), and `spacing::SM` before text. For tool rows with a known activity state, the leading slot shows the real status and keeps it visible on hover; its disclosure affordance remains available without replacing that status. Other expandable information uses the semantic icon at rest, replaced on hover by ChevronRight when collapsed or ChevronDown when expanded. Use a group name derived from the DisplayKey and overlay the arrow in the same slot, so neighbouring rows and text geometry stay unchanged. The header retains `aria_expanded`, the arrow slot retains its localized expand/collapse label, and the existing button retains keyboard activation. Tool names use `TOOL_TEXT` (12 px/20 px) with medium weight and `on_surface_variant`; commands, paths and summaries use the same size in monospace. Display the complete path with layout truncation and a full-path tooltip. Tool icons distinguish files, edits and terminals; Thinking uses Brain and a regular muted label without an excerpt. Failure preserves the readable tool name and uses the real failure-state glyph; a status change must not erase the tool's source or identity. Other information kinds share the same 20 px semantic slot, centered 16 px glyph and 8 px text gap; retain localized event status text and complete visible content, without disclosure or an extra arrow slot. Both glyphs and text columns align across direct information and operation rows. `tools_and_direct_information_share_icon_and_text_columns` verifies this alignment. Shared `information/sections.rs` preserves selection, section surfaces and stamped probes.

Expanded bodies use `information::BODY_INSET` on both sides (24 px from the reading frame: the shared 16 px text inset plus the preview's 8 px body margin). Their right edge aligns with the header's status slot. They use `spacing::XS` above, `spacing::MD` below and `spacing::SM` between sections. Direct information keeps its payload aligned with its existing text column. Structured payload text uses `spacing::MD` horizontal and `spacing::SM` vertical padding and `TOOL_TEXT` (12 px/20 px), without adding another filled card inside the shared chain. Resolve these insets against the actual nested tool frame once, not against the outer reading column a second time. Plain tool output uses `TOOL_PLAIN_LINE_HEIGHT` (20 px); literal Thinking remains 12 px with 20 px lines. Input/Output text uses `on_surface_variant`, while failed Output keeps the error role. Rich tool output goes through `markdown::render_tool_shared`; carry its TypeToken through MarkdownView, nested text roots and code blocks so MappedTextView does not restore the primary prose size. Assistant prose retains BODY_MEDIUM. The expanded margins sit inside the shared text boundary. Do not derive body placement from the disclosure/icon slot arithmetic or compensate with negative payload margins. Verify `semantic_icons_swap_to_disclosure_arrows_only_on_the_hovered_row` and `rich_tool_output_stays_secondary_to_prose_and_copies_its_source` alongside the existing disclosure, selection and Copy tests.

Labelled Input/Output payloads put the section label, format and Copy control in a 24 px heading above the content, separated by `spacing::XS`. The format stays beside Copy at the right; each control writes its own complete `Content::text`, including tabs and final newlines. Copy no longer consumes tool payload text width. Label-less Detail and Thinking retain the overlaid first-line copy control: reserve `PAYLOAD_COPY_SLOT` (28 px), use `PAYLOAD_COPY_CONTROL` (24 px) and offset it by the remaining 4 px. Use the base Button with explicit square dimensions and a 14 px copy glyph. Preserve selection and `SessionPanel::copy_details`. `expanded_tool_controls_sit_above_payload_and_thinking_reserves_copy_slot` verifies geometry across narrow/wide light/dark panes; `expanded_payload_copy_controls_write_their_own_source` and the production copy fixture activate the actual controls and check exact source bytes.

Tool/terminal headers place their 14 px real state glyph in the leading semantic slot, with localized tooltip and accessible label and no redundant state text. Success uses an unfilled green Check; failure uses an unfilled red CircleX; Running uses the existing reduced-motion-aware Spinner with the primary tint; Queued and WaitingForInput use Clock; Cancelled uses CircleMinus; Interrupted uses TriangleAlert. Other information kinds retain their existing status placement. Typed hook observations are standalone information rows, outside generic action groups, with a visible localized reported hook state, duration, details and Source. Hook Failed/Blocked/Stopped remain distinct from tool outcomes. Saved Running is explicitly last-observed. Exact run identity preserves disclosure on status-only updates; bounded observation loss has a separate notice, not an execution count. Failed Output text uses the error role. The tool-state regression covers all seven labels, persistent hover visibility and leading-slot containment in both locales, appearances and narrow/wide panes. Element snapshots establish geometry and labels, not native compositor pixels.

`TranscriptRead` borrows `activities: &BTreeMap<String, ActivityItem>` from the same conversation as timeline and phase in both snapshot and legacy constructors. `Presentation::refresh_tool_states` observes exact tool IDs from the existing activity owner for unique current tool rows. Concrete adapters supply explicit message/tool outcome states independently of transient activity retention; pairing propagates that supplied state. Streaming state is likewise adapter-reported. Result presence, error flags, absent results and conversation settlement do not authorize UI success/failure/interruption inference. An absent state remains unspecified. Result-owned payload remains authoritative even with an unspecified or Running state; activity progress must not overwrite it. The panel's synchronization guard includes `Presentation::tool_states_changed`, since ToolStart/ToolEnd may leave the text revision unchanged. State-only events update headers without reformatting history, rematching operations or changing keys. Apply the observed state before comparing a refreshed streaming row; otherwise a temporary unset state can falsely report a change during initial disclosure migration and splice duplicate scroller items. Stable observations skip history-header updates. Standalone BashExecution supplies adapter-validated command input before its original output. Concrete adapters own tool names, argument extraction, native exit/cancellation decoding and typed progress; `ui-message` consumes neutral `ToolPresentation` facts, categories and output blocks instead of maintaining tool lists or parsing native result JSON. Sidecar observations require an existing running activity with the exact tool ID and name; only actual lifecycle receipts settle it. Include name/kind, presentation, typed output and final-output status in cache identity. Preserve complete original messages and distinct uncovered Source metadata exactly once. Keep presentation evidence separate from command authorization and persistence. Verify `tool_activity_updates_headers_without_reformatting_history`, `real_tool_events_repaint_status_without_body_changes_or_disclosure_loss`, `restored_tool_results_supply_success_failure_and_terminal_input` and `standalone_terminal_status_uses_exit_code_and_cancellation_without_changing_source` alongside existing sparse-stream, pairing, legacy disclosure, selection and scroll tests.

`ContentBlock::Image` keeps Pi's base64 `data` next to the mime type, so an absent payload and a malformed one stay distinguishable. `content.rs` decodes it with the pinned `base64` version while preparing the payload and caches the `Arc<Image>` under the same source-revision identity as every other prepared payload, so wheel redraws never re-decode. `information/sections.rs` renders a bounded tile (`information::IMAGE_THUMBNAIL_WIDTH`/`HEIGHT`, 120 x 84, `ObjectFit::Cover`, `shape::ROW` corners and a one-pixel `outline_variant` border) with the picture's mime type beside it in `LABEL_SMALL`/`on_surface_variant`, all inside the existing filled surface, and clicking the tile opens the in-panel viewer from `image_viewer.rs`. Pinned GPUI has no object position, so the crop is centred rather than top-aligned; `ObjectFit::Contain` in a 240 x 180 box is what the accepted preview replaced. That viewer closes from its own control or a background click and is released with the panel; missing, malformed or unsupported image data falls back to the text placeholder. The payload keeps its copy control, which still writes the placeholder text because there is no image clipboard path. No headless native capture exists in this repository, so pixel output cannot be verified here: prove wire and domain retention, decode identity, the rendered element's bounds, the viewer's open and close state and the fallbacks, then state the pixel gap explicitly.

The overlay from `image_viewer.rs` follows the accepted preview: `min(1000 px, 92% of the panel)` wide with no fixed height, capped at 90% of the panel, `shape::APPEARANCE_PANEL` corners, one-pixel `outline_variant` border on `surface_container_high`, and a 75% black backdrop. Because the card takes the picture's shape, the picture area carries the decoded aspect ratio (`ViewerImage::aspect`) so the card is as tall as the picture at the card's width. A width-only image element otherwise resolves to the picture's own pixel height, which collapses a small payload into a one-pixel box; do not go back to a fixed-height card, because that is what letterboxed every picture inside an empty 80% frame. A payload whose header cannot be read keeps `VIEWER_UNKNOWN_PICTURE_HEIGHT` (240 px) so its text fallback stays readable, and the 90% cap has to hold a picture taller than the card is wide. `image_viewer::metadata` runs the `image::ImageReader` header probe once from `SessionPanel::open_image_viewer`, never per frame, and prints `{width} × {height} · {size} · {mime}` in `LABEL_SMALL`/`on_surface_variant` under a `TITLE_SMALL` title, the prototype's own field order and separator. Pi's image block carries no filename, so the overlay prints no name either: a name would exist only before sending, and a line that disappears once a saved session is reopened is worse than no line.

User messages composed entirely of text and image blocks share the existing right-aligned bubble; the Quiet foundation stage does not redesign this feature composition. The cached `ProseBlock` retains each actual block index and its prepared image; consecutive image blocks form rows of two bounded tiles. Image-only source keys use the actual Image block identity. Reuse the existing image viewer and keep missing/invalid image data as a readable fallback. Assistant images continue through the information-section renderer. Prepare image bytes under the existing source revision; gallery paint must not decode them again.

A bubble that holds images takes `rows::GALLERY_BUBBLE_WIDTH` (440 px), capped by the available row width, and its prompt text sits `theme::spacing::MD` (12 px) above the image group; a bubble without images keeps the tighter block gap. A tile is `rows::GALLERY_TILE_HEIGHT` (152 px) tall, or `rows::GALLERY_SINGLE_TILE_HEIGHT` (208 px) when the message's only image is that one tile, so a lone image is not read from a letterboxed cell. Tiles use `surface_container_low`, `shape::ROW` corners and a one-pixel `outline_variant` border that turns `primary` under the pointer. Pi's image block carries only a mime type and base64 data, so a received image has no filename or dimensions and the message gallery draws no caption. Restoring the accepted preview's filename caption needs the wire format or a local name index to supply one, and the name has to survive reopening a saved session, or the caption appears only in the live pane.

`panel/attachments.rs` owns native file selection, clipboard/drop import jobs and cached pending previews. Encoded payloads live in the domain's `ConversationDrafts` independently for Prompt, Steer and Follow-up. Capture the slot before opening a picker or starting background work. Commit imports in selection order, invalidate removed jobs and let removal flush later completed jobs. Keep filenames, loading/error feedback and individual removal above the textarea. Incomplete imports in the current slot disable submission. Mixed clipboard text reaches the existing editor once.

Explicit queue-mode switches use `DraftBinding::rebind` and retain independent slots. Resource-driven queue-to-idle settlement uses `DraftBinding::reconcile`: carry the visible Steer/Follow-up input into Prompt, merge an existing Prompt through the shared restoration boundary, and consume only the exact transferred source text/images. Capture returned queue work before saving a dirty editor; otherwise that save can overwrite restoration delivered before the idle notification. Keep visible input first and rebase a verified returned suffix without repeating the old synchronized caption. Starting uses Prompt, as resolved by `SessionResource::uses_queue_drafts()`.

For that automatic transition only, `SessionPanel::transfer_pending_images` retargets current-session source-slot jobs with `retained.is_none()` to Prompt. Keep IDs, order, removal, errors and cancellation; resolve completion against the job's current slot. Explicit switches, retained preview jobs and sibling slots retain their original owner. The [Session Composer Transitions contract](../sessions/session-composer-transitions-contract.md) records signatures, error cases and evidence boundaries.

Preserve PNG/JPEG/WebP/GIF bytes and derive MIME from their actual format. Convert clipboard TIFF/BMP to PNG on the background executor. Files and converted payloads are limited to 20 MiB; original clipboard TIFF/BMP may use 64 MiB so a 4K raster capture can convert. Retain the 64 MiB decoder allocation bound, 16,384 dimension bound, 16,777,216 pixel bound and twelve-image limit per slot. Reject oversized clipboard entries before copying their bytes.

Submission, delayed intent identity and guarded clearing include both exact draft text and images. A later newline or whitespace edit remains a distinct draft. Restoration preserves new edits and merges returned image multiplicities; equal captions must not be repeated. Pi's `clear_queue` returns text arrays, so the runtime host retains accepted queue images until a correlated clear, applied matching user message or exit. Match Steer before Follow-up for equal queued payloads. Use a matched request ID across projection instead of cloning a full image-bearing message. The Pi writer enables a bounded 384 MiB JSONL record limit for a generation that sends a nonempty image prompt. Resumed generations start with that allowance because image history may arrive first; fresh generations without images retain 16 MiB. This covers about 320 MiB of base64 data from twelve 20 MiB sources.

Legacy `clear_queue` and typed `QueueControlled` restoration both use `ConversationDrafts::restore_payload`, including empty text-only replies. An empty queue is not authority to clear unsent input. Preserve local edits, exact visible whitespace and image multiplicity; accepted delivery clears only the matching submitted payload and refusal restores it without replacing newer work.

Run the importer, production picker/paste/drop, image-only/refusal, ordered/removal, gallery/viewer and controller/backend tests. The gallery checks use 400/1200 px in both appearances; `attachments::tests::user_gallery_tiles_take_the_accepted_height_and_step` pins the tile heights, the 440 px bubble and the 12 px text-to-gallery step at a pane wide enough that the bubble's own width binds rather than the Quiet question cap, and `tests/images.rs::viewer_takes_the_picture_shape_and_stays_inside_the_overlay` pins the metadata line, a square picture's square picture area with a card that hugs it, and the 90% cap on an `8 × 32` fixture taller than the card is wide. Virtual clipboard and pipe fixtures do not operate the system clipboard, installed Pi provider or desktop compositor.

`panel/layout.rs` resolves the shared frame and text areas against the actual pane content width. With pane width `P`, outer gutter `G = 16 px` and cap `760 px`, the reading frame is `C = min(max(P - 2G, 0), 760)`. The scroller and composer each own their region's outer gutter once. `layout::column()` delegates to `theme::sizing::session_content_box()`; `ReadingColumn::for_pane(P).width()` delegates to `session_content_width(P)`. Keep the viewport full width and center the capped frame without adding another reading-column gutter. Cover fractional widths, the 760..792 px transition, and collapsed panes with rendered geometry.

The shared body text inset is `layout::TEXT_INSET = sizing::STREAM_CONTENT_INSET = 16 px`. Assistant prose, working placeholders, information bodies and nested payloads resolve their available width inside that boundary. Align the user question's **surface** right edge with this boundary; its text ends one `rows::BUBBLE_PADDING` step inside the surface. Preserve intrinsic short questions, the 74%/78% long-question cap, and full source copying. `tests/row_layout.rs` checks inner text geometry in both appearances; the existing outer-bubble assertions remain separate checks.

The reading column does not clip prose. Give Markdown roots and their wrappers `w_full().min_w_0()` so layout receives the real inner width; retain normal whitespace and body typography on `MappedTextView` for both Base's ordinary `Inline`/`StyledText` path and mixed-content `InlineFlow`. `information/sections.rs` keeps the left hierarchy indent separate from the shared right text boundary: disclosure adds `information::BODY_INSET` on the left, while direct information starts inside a body that already carries the row inset. Account for padding, indentation and control slots once. Source, AST styles and selection must survive width changes without inserting source newlines or dropping fragments.

Resolve the composer with `layout::COMPOSER_SIZE = Size::Medium` and its public `input_px()`. `composer_input_padding()` subtracts that editor padding and the 1 px frame border from `TEXT_INSET`; apply the same size to the actual textarea. `composer_draft_start_uses_the_committed_editor_layout` observes the editor's `range_to_bounds(&(0..0))` at wide/narrow panes in both appearances. Matching outer frames or adding padding constants alone does not establish the draft text origin.

Verify that no row kind crosses the bubble's own right edge (`no_stream_content_crosses_the_user_bubble_right_boundary`) or the column right edge minus `sizing::STREAM_CONTENT_INSET` (`no_painted_transcript_content_crosses_the_shared_right_boundary`), keep a wide Markdown table inside the column (`wide_markdown_table_stays_inside_the_reading_column`), and check the column and the composer frame stay equal across widths, including the 760..792 px band (`transcript_and_input_share_a_centered_bounded_column`). `a_scrollable_stream_keeps_the_composer_column` runs a long, actually-scrolling stream at two widths, because a short fixture never paints a scrollbar and so never exercised the case a real conversation is in.

Reserving the boundary on the row is not enough on its own: the Markdown body must also be given a definite render area rather than a fit-content one. `rows::prose_row` fills the bounded row for a non-user message, so the renderer receives the exact width it may use and every block wraps inside it; without that the document measured its own natural width and a wide block could lay itself out past the row. `wide_markdown_table_stays_inside_the_reading_column` pins the render area to the bounded row width. Text, headings, inline code and fenced code blocks wrap to that area, and `production_theme_width_masks_and_table_scroll_remain_contained` pins that even long unbreakable tokens paint nothing outside the pane.

Tables retain Base's horizontal scroll renderer: `text_style` sets `table.overflow.x = Overflow::Scroll`, and Base owns the track at `max(viewport, sum of column floors)`, its viewport mask and source mapping. The product's internal `ui-text::markdown::text_style` owns Quiet cell/header padding and border presentation through the existing refinements; it must retain the track geometry and scrolling contract. The plain wrapping renderer can leave columns unreachable, so retain actual horizontal wheel and last-column checks. In pinned GPUI, each absolute cell width snaps separately to device pixels while the summed track width snaps once. Many narrow columns can exceed the scroll range even when their text fits each cell.

The public `with_table_cell` refinement supplies `div().mr(-px(1.))`. It retains Base's shared per-column minimum, flex basis, growth, padding and cell overflow. The negative trailing margin gives each flex row room to absorb independent device-pixel snapping. Each row uses the same column constraints, keeping header and body borders aligned while larger runs wrap. The table viewport retains its mask and horizontal scrolling. Validate both cell allocation and source reachability at the supported display scale; the margin must remain smaller than the cell's text padding.

`production_table_last_column_is_reachable_by_horizontal_wheel` starts an 80-column table at the left edge and uses real wheel input to reveal its complete last-column chip. `production_mixed_table_keeps_its_short_code_column_reachable` covers long prose beside short code. `table_graphemes.rs` covers a wide emoji cluster, a medium mixed row whose final body chip must remain present, and a wrapping code sentence. The code-sentence fixture also compares actual first-column border bounds in the header and body within 0.5 logical px. Deduplicate repeated border primitives using all four bounds so distinct rows remain distinct. Both appearances and fractional panes preserve complete Copy. Retain the controls: fixed 48 px minimum cuts the wide cluster, a 480 px maximum loses a medium mixed-row body chip, and automatic minima bounded by a 160 px size suggestion misalign the two rows by about 30 px. Stock shared floors pass the alignment fixture. A painted quad's `content_mask` is the intersection of ancestor masks, so its width cannot establish the cell's own width. Observe the cell's actual bounds when diagnosing a clipped fragment.

Settings failures use a typed `ModelDiscovery` Stream diagnostic whose Retry control dispatches `SettingsIntent::Refresh` for the originating session. The composer has no settings footer. Rendered retry tests preserve both locales, the Light/Dark and narrow/wide geometry matrix, compact button containment, zero submissions and complete drafts. During a pending operation, a click dispatches nothing and preserves the original failure identity without appending a diagnostic. Dock fixtures reset inherited shell visibility and pending restoration ids before manually seeding their own state.

Retain pane bounds from prepaint and coalesce the next-frame refresh; a dock divider can resize the pane without changing `window.viewport_size()`. Read list geometry outside its row-render borrow. On width changes, invalidate stale probe geometry and rebase queued restoration while retaining source keys and paused/tail state. Markdown chunk keys include width and resolved typography: retire old measured heights to estimates, and never submit a spacer as a fresh measurement. Visible/overscan chunks remeasure under the new key without reparsing unchanged source or traversing the full document on stable wheel frames. `tests/vertical_layout.rs`, `tests/markdown_chunk_layout.rs` and the queued-restore case in `tests/scroll_layout.rs` cover these transitions.

Use `TestAppContext` and its returned `VisualTestContext` for virtual production-window checks. Measure text inputs, rendered runs, source reachability and actual controls in addition to wrapper bounds. Equal frames, background masks and exact Copy each establish different parts of the contract. A passing fixture, including saved-history replay, does not prove that an unreplicated native screenshot defect is fixed; record that evidence limit explicitly.

If a marker's unmatched normalized detail remains as a plain body section, omit its repeated heading preview while retaining all distinct raw data. Direct information and markers keep localized activity text in their headers and accessible labels. Tool/terminal rows use the icon-only status slot with localized tooltip and accessible name. State stays out of the bounded summary preview.

A labelled Input/Output section names its payload's format (`information/sections.rs::payload_format`) beside the section label, in the same muted label role: `session-payload-json`, `session-payload-code`, `session-payload-terminal`, and `session-payload-incomplete-json` while tool arguments are still streaming. Plain text and literal Thinking payloads carry no format label. `shared_format` supplies one label only when every filled payload in the section agrees, so a mixed section stays unlabelled instead of naming one payload's format for the whole section.

`Content::marker_details(kind: MarkerKind, detail: Option<&str>, raw: Option<&Value>) -> Vec<Content>` presents ModelChange and ThinkingLevelChange as one complete plain value, with no raw JSON or disclosure. A nonempty normalized detail wins even when raw differs. Absent/whitespace detail uses only nonempty string `provider`/`modelId` or `thinkingLevel`; structured/unreadable values leave the meaningful heading alone. Preserve the original detail bytes and the raw resource value. Background/subagent records still omit a normalized detail only when an exact raw `detail` field represents it, retaining their full distinct JSON. Verify long readable values, missing/mismatched fallback, one text representation, raw-value equality and no disclosure in both themes/widths.

Shared section rendering must retain plain selectable text for actual Thinking
and ModelChange/ThinkingLevelChange values, even when they contain Markdown
headings or fences. Choose this behavior by `InformationKind`; a surrounding
Markdown renderer must not consume their literal markers or change copied text.
Verify the original full string through selection and `cmd-c`.

Use `MaterialTokens` semantic colors for operational/diagnostic icons and severity. Assistant prose and user bubbles have no role icon. Omit repeated visible generic role titles while retaining accessible role/severity labels. New tool/terminal and actual Thinking bodies start collapsed; other displayed information and user/assistant prose stay directly visible. Cached tool/marker summaries collapse whitespace and contain at most 60 Unicode characters plus an ellipsis; complete readable model/level bodies have no such bound. Tool-family adapters choose explicit target/scalar fields and render a filename once. Preserve punctuation in text/terminal previews. Selection and Copy recover original thought/terminal whitespace without toggling; only interactive headers own toggle handlers and keyboard activation.

After its ToolResult/Bash adaptation, `Presentation::item` uses adapter coverage for typed User/Assistant/System metadata. Preserve normalized blocks in order, including mixed prose/Thinking/tool blocks and literal JSON authored as text. Represented envelope fields need no duplicate body; distinct additional fields remain one Source section, and an opaque payload owner keeps its complete raw representation. Keep raw domain/resource data unchanged. Distinct ToolResult/Bash metadata and independent custom/unknown/raw records retain their conservative complete presentation: decompose only when correspondence proves coverage, otherwise use one full envelope. Source-only annotations do not obstruct exact tool pairing. Never replace a distinct raw value with normalized details.

Empty/whitespace Thinking uses cached `Atom.visible = false`. Preserve the atom and its Boundary in cached semantic order, so hiding it cannot pair tools across a source boundary or change real block indexes. Skip invisible atoms only when constructing displayed rows, with no empty controls or gap. Include visibility in streaming topology: a mixed stream can gain/lose thought text while its global placeholder remains disabled by prose. Empty-only Streaming keeps the existing noninteractive progress placeholder. Verify history/mixed content, raw retention, boundary pairs, both visibility transitions and rendered widths/themes.

`presentation.rs` produces one virtual row per prose block or information body. Pair original, non-empty exact tool IDs only when one visible call and one visible result exist with the same nonempty tool name and the call precedes the result within an uninterrupted operation segment. Duplicate calls on User/System/Custom/ToolResult boundary records also invalidate a pair. Prose, Thinking, images/raw blocks, markers, ordinary notices, diagnostics and standalone Bash executions are boundaries. Adapter-validated hook observations, retention notices and explicit context annotations are not execution boundaries: they must not sever an otherwise exact call/result presentation pair. Unknown opaque hook-like events retain the ordinary conservative raw boundary. A paired operation has Input then Output sections at the call position; its result source remains mapped to Output. Unmatched/ambiguous sources stay visible in source order. Every operation keeps independent disclosure and virtualization. Matching occurs in the cached projection, never in row paint.

The panel retains independent SourceKeys, DisplayKeys and source references. Store namespaced DisplayKey disclosure through the existing resource `set_expanded`; source indexes are navigation locations. Migrate valid legacy `session-row-{index}` keys once, prune retired tracked keys, and collapse unverifiable replacements. Actual sparse stream block indexes, generation/epoch and verified role/kind/tool-ID correspondence govern completion transfers. `crates/backend/src/sessions/resource/provenance.rs` supplies transient source/stream revisions and bounded completion stamps; it does not change decoding, the reducer, lifecycle or persistence. Phase/activity/no-op events preserve append-backed handoffs, while conservative mutable history access invalidates unverifiable provenance. Streaming token updates must not revisit/reformat committed history.

The locked stock MessageScroller hides precise list/viewport access. `scroller.rs` therefore owns a session-private compatibility adapter over the same public GPUI ListState, retaining the used mask/bar, overdraw, notifications, row gaps, localized Jump latest and tail-follow behavior. Keep a zero final-row gap and preserve the entity/list/cache across pane switching. Reconcile DisplayKeys with targeted splices and remeasure same-key content/disclosure changes. A paused reader retains a surviving source row's logical offset subject to shrink/reflow clamping. Do not reset or resume tail following to repair a paused anchor.

Production row/section probes carry frame, revision, width and disclosure stamps. Read probes and list geometry after the frame, outside child list borrows. While paused, defer valid group creation touching visible sources; stale/missing geometry delays creation across the pane. Apply revalidated pending groups after they leave view, explicit Jump latest or actual tail re-engagement. Split invalid pairs immediately. A measured Output target moves to its standalone header at zero; stale geometry uses the surviving primary source/header or next/previous source fallback. This is a source/header fallback, not a promise of exact subsection pixels. Cancel/rebase queued restores after user navigation, source revision, width or disclosure changes, and verify restoration after mounted layout.

The transcript and composer share `theme::sizing::SESSION_CONTENT_MAX_WIDTH` (760 px) and `theme::spacing::LG` side insets. Keep the scroll viewport full width and cap content, not row count. The composer outer wrapper supplies spacing only, while `composer_input_frame` owns an opaque `surface_container` inset and one opaque `outline_variant` border, recoloured with `focus` on focus or file drag. Use `shape::INPUT` (10 px), with no frame clipping or shadow. The local textarea minimum is now 4.5 rem rather than this caller's former 92 px; retain content growth, the 240 px cap, Medium editor metrics and the resolved reading font. Keep the actual draft origin at `layout::TEXT_INSET` (16 px), resolved through the unchanged public editor padding and wrap reserve. The shared legacy `sizing::TEXTAREA_HEIGHT` remains for other consumers. Retain both focus/blur subscriptions so the outer frame repaints when focus moves without a draft edit. Keep the inner textarea borderless. With notices or short windows, the transcript uses `flex_1().min_h_0()` and the composer stays visible. The localized noninteractive working placeholder uses `MessageId::SessionWorking` (`Working` / `处理中`) and three trailing dots that bounce in sequence through `Animation::repeat_synced()`. Its fixed dot slot keeps the label and row geometry stable; reduced motion leaves all three dots on their baseline without scheduling frames. Keep `SessionThinking` for actual reasoning content. Empty/whitespace-only streaming thoughts keep the working placeholder; nonempty thought content replaces it with its collapsed interactive Thinking body. Hidden streams expose neither body nor placeholder; settled phase removes the placeholder. Composer Send/Stop follows `ConversationPhase`: settled empty drafts disable Send, sendable drafts enable it, and Streaming/Retrying/Compacting show Stop. Send and Stop are localized icon-only controls: Send and Stop use compact neutral frames with semantic enabled/disabled states; Stop uses the Square glyph, not Close. Keep the command and real availability conditions rather than inferring emphasis from frequency. The composer no longer offers End; sessions close through the workspace tab close control. Queue actions keep their localized icon-only controls and callbacks. Render only the queue-mode labels; the plain Prompt mode label is omitted. Show the context-window ring and rounded percent in the toolbar's trailing action lane before Send/Stop only when real occupancy and matching-model capacity are known: `session-context-usage` wraps a 16 px `ProgressCircle` colored `on_surface_variant` below 75%, `warning` from 75%, and `error` from 90%. Adapters provide absolute neutral usage facts: Pi may recover occupancy from actual assistant usage, while Codex reports latest `last.totalTokens` separately from cumulative usage. Never add overlapping cache/reasoning subsets or use cumulative consumption as context occupancy. Verified saved usage restores without a new turn; an unverified native boundary cannot regain occupancy. Unknown capacity or a changed model hides the ring but retains an information control when reported totals exist. The feature-owned rich tooltip keeps the one-decimal percentage and context detail where known, plus reported latest and cumulative counts. Every displayed Pi/Codex token count, including context capacity, uses lowercase `k` and `m` (1,000 and 1,000,000); calculations and stored counters remain exact integers. Do not infer billing cost from token counts.

The model chooser shares the composer's input typography. Apply `.text_sm()` directly to model names with `typography::BODY_SMALL.line_height`; the locked Kit's `ListItem` applies `.text_base()` internally, so setting text size only on the popup does not size its names. Enabled names use `on_surface`; disabled names use `on_surface_variant`. Provider headers and model IDs use `typography::LABEL_SMALL` and `on_surface_variant`. Keep names and IDs in a full-width, minimum-zero vertical column with truncation, `spacing::MD` horizontal row/header insets, and `spacing::SM` row padding. Bound that column from the same popup-width helper, reserving the list gutters, row insets, and check slot; the Kit's inner full-width wrapper can otherwise push a long name's check marker into the row's right inset. Confirmed rows use `shape::ROW`, `primary_container`, and the existing check icon. Retain the searchable list entity, viewport bounds, and stock popover border and radius; use `spacing::XS` for popup padding and inner list gutters. Inspect the native popup beside the composer in both themes, including a long model name and its selection marker, and run the existing settings interaction tests.

The visible model trigger shows its real model name and a dropdown caret; provider/ID remain in the tooltip and full accessible label. The thinking trigger shows its localized label and caret instead of relying on a decorative Brain alone. Both triggers rest transparent, but their hover, pressed, and open states must stay legible in dark mode. The Kit's ghost variant paints `secondary_active` and `button_active`, which darken the already dark surface and hide the clicked trigger, so both triggers use a custom variant: transparent at rest with a primary tint (`primary.alpha(0.14)` on hover, `primary.alpha(0.28)` on press and while the popover is open) and `on_surface` text. Do not switch these triggers back to `.ghost()` without rechecking dark-mode contrast.

The Pi settings status footer shares the toolbar's `spacing::MD` inset and `spacing::SM` bottom spacing. Keep its message region flexible and Retry intrinsic-width, using `compact_outline`, a refresh icon and the existing `SettingsIntent::Retry` sink. A non-pending failure has `Role::Alert` and the semantic error icon/color; pending status is neutral. Do not render a Last Known fallback. Disable Retry during an operation. The locked Button omits a native disabled flag, so prove suppression by actual activation, not by interpreting a missing snapshot flag. Keep drafts and prompt submission unchanged.

### Executable projection contract

1. **Scope/trigger:** Changes to display grouping, disclosure identity or stream invalidation must use the existing presentation/provenance owners. Protocol/domain/persistence remain unchanged.
2. **Signatures:** `Presentation::update(&mut self, resource: &SessionResource, may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool) -> bool` controls cached projection; its predicate may delay valid pair formation but cannot retain an invalid pair. `InformationKind::supports_disclosure(&self) -> bool` allows Tool/Terminal/Thinking independently of tool classification. `Content::marker_details(kind: MarkerKind, detail: Option<&str>, raw: Option<&Value>) -> Vec<Content>` owns readable marker adaptation.
3. **Data contract:** `TranscriptRevision` contains `sources`, `stream`, `active`, `retained` and `completed`. A `StreamEpoch` records `epoch`, accepted `generation`, final-row semantics and operation identity. A `CompletionHandoff` contains that epoch, `timeline_index` and actual sparse `BTreeMap<usize, BlockIdentity>` correspondence. These are transient fields. A closed retained epoch never authorizes a later completion transfer.
4. **Validation/error behavior:**

   | Condition | Required result |
   | --- | --- |
   | One exact non-empty ID/name call/result, call first in one segment | One operation, Input then Output; retain both source references |
   | Duplicate visible ID, reversed result or a boundary | Keep independent source bodies; split an existing invalid pair immediately |
   | Token-only stream update | Rebuild the cached tail only; zero committed payload formatting |
   | Batched visible MessageEnd/TurnEnd/AgentSettled | Preserve verified append-backed handoffs |
   | Marker-only/hidden/empty/ambiguous completion, changed role/index/ID | Fresh or retired keys; no range-only transfer |
   | Model/level detail present, including raw mismatch | One complete plain normalized value; raw stays in resource |
   | Model/level detail absent or whitespace-only | Explicit nonempty string fields only; heading alone if unreadable |
   | Ordinary User/Assistant/System envelope or protocol metadata | Omit only represented envelope fields; preserve distinct Source data, normalized blocks and raw source |
   | Tool/custom/unknown envelope correspondence cannot be proved | One full envelope; retain distinct normalized details |
   | Nonempty streaming Thinking | Replace waiting placeholder with collapsed Thinking body |
   | Empty/whitespace Thinking, hidden stream or settled phase | Respect placeholder/visibility rules; no interactive waiting placeholder |
   | Valid grouping while paused with stale geometry | Defer creation across the pane; keep source content current |
   | Known Output target during invalidation | Standalone Output header fallback; no exact-pixel claim |

5. **Good/base/bad cases:** `call A, call B, result B, result A` produces two independent operations with source mappings. An unmatched call remains a collapsed input body. A duplicate ToolCall embedded on a User/System/Custom/ToolResult record forbids pairing even though that record is a segment boundary.
6. **Required assertions:** Cover duplicate roles/sparse updates, conflicting tool metadata, bounded stable headers, exact thought/terminal Copy, sparse/batched completion, source coverage, key uniqueness, zero committed visits on token updates, paused grouping and mandatory splits. Add ordinary-message metadata suppression with mixed blocks/authored JSON and unchanged raw source; full long model/level values and explicit missing/mismatched fallbacks; custom/unknown/tool metadata retention; Thinking mouse/keyboard reversal, inactive updates/completion/remount and empty/nonempty/hidden/settled placeholders. Render at 400/1200 px in both themes and verify native surfaces/content. Retry tests activate the actual button and prove originating intent, draft preservation and busy suppression.
7. **Wrong/correct:** Do not derive `shown` from expansion state, strip JSON delimiters from arbitrary text, classify disclosure by translated title, or scan back for matches during paint. Cache typed content and use the capability predicate; omit only the expressly hidden presentation while retaining source data. Do not transfer disclosure from a positive source index/range; require verified role, actual block index, semantic kind and exact unique tool ID.

Rendered tests should check the inner user bubble bounds, right alignment, short-message intrinsic width and long-message wrapping in narrow/wide light/dark views; both live and history messages share the same renderer. Check assistant left alignment, role accessibility labels, full content after expansion, virtualization, and pane-switch behavior. For composer styling, assert the spacing wrapper has no fill or border and the input frame has an opaque inset fill, `shape::INPUT` corners and one opaque `outline_variant` resting border recoloured by the focus role; at short window height with a multi-line notice, verify transcript height shrinks and the composer stays inside the pane. Observe the styled bubble with `.id(...).test_support()` instead of measuring only the full-width virtualized row. `ElementSnapshot` exposes bounds and labels but not background/border styling; verify surface colors, radius, and the unboxed exception through source/style inspection and native visual review when available.

## Window-bearing event callbacks

When a popup menu or dialog handler receives `&mut Window`, use that window when updating another entity. The historical `gpui-pre 0.3.5` reproduction showed `WeakEntity::update_in` resolving the entity's window through `App::with_window` and failing with `entity has no current window` while the same window was on the event update stack. Current Cargo locks `gpui-pre 0.3.7`; keep the supplied-window callback rule and its production interaction regressions. Ignoring an update error can make the menu dismiss without executing its command.

```rust
// Wrong inside a callback that already holds the window:
.on_click(move |_, _window, cx| {
    let _ = weak.update_in(cx, |view, window, cx| {
        view.begin_project_rename(&id, window, cx);
    });
})

// Correct: update the entity and use the provided window.
.on_click(move |_, window, cx| {
    let _ = weak.update(cx, |view, cx| {
        view.begin_project_rename(&id, window, cx);
    });
})
```

Apply the same rule to dialog `on_ok` callbacks. `update_in` remains useful in asynchronous contexts that do not already hold the window; do not replace every occurrence mechanically.

With Kit/Base0.7.0, ordinary `gpui_kit::init(cx)` registers the component `WindowState` RootPlugin before windows are constructed. `Root::new(view, window, cx)` captures those factories, and Root's own render mounts their sheet/dialog overlays above application content. `AppView::render` supplies app content; do not add the removed manual `Root::render_dialog_layer` call. Registration after Root construction does not add factories to that existing Root. `has_active_dialog` only proves registration, so integration tests must also assert painted dialog controls and activate them through the production callback path.

### Root overlay contract for 0.7

1. **Scope/trigger:** Use normal Root hosting for window dialogs, drawers and retained overlay interaction tests.
2. **Signatures:** `gpui_kit::init(cx)` registers component facilities; `Root::new(view, window, cx)` constructs the per-window host; `Root::register_plugin<V: RootPlugin>(cx, build)` registers a factory for future Roots.
3. **Contract:** Initialize/register before constructing Root. Each Root owns its plugin entities; application content and overlays are rendered by their existing owners. Window-bearing callbacks retain the supplied Window.
4. **Validation/error behavior:** Early registration is captured; late registration does not retrofit an existing Root. A registered dialog with no painted controls is incomplete interaction evidence.
5. **Good/base/bad cases:** Ordinary Kit initialization plus stock Root supplies component layers. Base-only Root has only its registered plugins. A custom content host that omits the component plugin cannot establish production dialog behavior.
6. **Tests required:** Mount production controls in stock Root, paint, assert visible dialog bounds/labels, activate Cancel/OK through simulated input, and verify retained state and callback effects. TestPlatform does not prove OS accessibility or compositor pixels.
7. **Wrong/correct:** Adding removed manual dialog layers follows the old API. Keep one normal Root/plugin host and test its visible controls; do not treat `has_active_dialog` alone as a pass.

For row Rename, prefill, focus, and select the existing name so immediate typing replaces it. Popup dismissal in the locked kit preserves focus transferred outside the menu; add delayed focus only if an interaction test demonstrates a failure. Tests must click the actual row menu and menu item, then type without clicking or programmatically refocusing the input. Calling `begin_*_rename` directly misses callback and focus regressions. Project removal tests must traverse the menu, assert the rendered confirmation controls, then activate Cancel/OK through the UI and verify the persisted cascade and resource-cancel behavior.

## File cohesion and naming

Use `snake_case` Rust module names that describe the responsibility, such as `chrome`, `sidebar`, and `composer`. Keep related types, impl blocks, direct helpers, and behavior tests together. Split when a file mixes independent responsibilities or when a cohesive area needs separate tests, not at an arbitrary line count. Facade modules such as `controller.rs` may coordinate submodules and expose a small internal API; they should not become a second implementation dumping ground.

## Tests

Test placement for new and relocated tests follows
[Test organization](../engineering/testing-guidelines.md): unit tests are external child
modules beside their owning implementation, package integration targets stay at
`tests/<contract>.rs`, and helpers sit at the reuse scope that needs them. Keep
app lifecycle, persistence ordering, workspace switching, native close, and
cross-feature interaction tests at the shell/app composition boundary; keep each
feature's public contract with that feature crate.

The sole `include!` exception remains the exact member-relative
`/tests/fixtures/session_performance_fixture.rs` expression, included under an
explicit `#[cfg(test)]` performance module in
`crates/ui-sessions/src/controller/tests.rs` and read from
`crates/ui-sessions/tests/fixtures/session_performance_fixture.rs`. It shares a
pre-existing measurement fixture with that controller harness; it is not a
production module or arbitrary test shard, and
[Test organization](../engineering/testing-guidelines.md) records it as the only named
exception. `crates/ui-framework/tests/ui_architecture.rs` scans all UI source
files and permits only that exact expression and test scope. Its lexical checks
do not substitute for Rust name resolution or native interaction tests. Cross-package
test configuration and deferred rename compatibility follow
[Directory Structure](../architecture/directory-structure.md).

Follow the GPUI testing rules in `quality-guidelines.md`: avoid `use super::*` under `gpui_kit::*` wildcard imports when Rust's `#[test]` could be shadowed; honor render/paint frame boundaries; scope workspace-shell selectors by named product region; drive background tasks to an observable result with bounded waits. Preserve assertions when moving tests.

## Forbidden patterns

- Reintroducing a catch-all UI facade crate, or a `theme`/`components` re-export
  shim, instead of depending on the owning crate.
- Making broad fields or nested modules public to bypass an unclear boundary.
- Importing raw Pi protocol or JSON decoding into presentation modules.
- Moving file containment, workspace identity, persistence schema, or theme ownership into UI modules.
- Adding a shared component after seeing only one call site.
- Creating cyclic dependencies between `shell`, `workspace`, `sessions`, and `components`.
- Moving tests without preserving their existing behavior assertions.
- Mixing structural extraction with user-visible behavior changes unless the behavior change is separately specified and tested.
- Replacing Rust submodules with `include!` fragments to make files appear smaller while sharing the same implementation scope.
- Leaving private-method forwarding failures, unresolved module declarations, or placeholder bodies between reported milestones.
- Changing the approved tree in documentation to match an incomplete implementation.

## Refactor verification

### Typed observer and the existing catalog consumer

The bounded typed observer/discovery seam has independent frozen-source PASS.
SessionController retains legacy execution/resources and adds only private bound
observation plus one original discovery handle/outcome. Startup verifies actual
host/workset/service agreement; intake and catalog publication recheck scope,
RequestId, generation and record/summary identity. Overflow atomically resyncs
without replay. Closed/drop ends observation without release. The real existing
consumer retains membership filtering and explicit saved-tab restoration.
Shared quota/budget, one reserved completion poll, capacity-one wakes and quiet
maintenance prevent event starvation and Empty/Pending/Busy frame spin. Preserve
entities, drafts, focus, disclosure and scroll. Follow
[the executable contract](../../../.archive/10-04-extract-backend-capabilities/research/typed-observer-discovery-contract.md).
Full typed panel/commands/opening/settings/composer/extension/close/switch adoption
remains open; frozen checks do not accept later concurrent presentation bytes.

Before moving code in a dirty checkout, capture the live source and existing diffs outside the worktree. A staged or HEAD version is not a rollback snapshot: overwriting from it can delete unrelated unstaged work. Revert only the exact task-owned edit, and preserve concurrent changes. Never describe an index restore as preserving the original implementation without comparing it to the pre-edit content.

For structural-only changes, preserve rendered output, event ordering, persistence semantics, close deadlines, workspace transition behavior, runtime generation checks, and the public `open_app` path. Run the focused tests after each extraction batch, then run:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
cargo test --workspace --all-targets --locked --offline -- --test-threads=1
```

Platform chrome changes also require the OS-specific checks in `gpui-window-chrome.md`. Record unavailable platform checks rather than treating another platform's build as proof.

## Accepted borrowed transcript reader

### 1. Scope and trigger

Use this contract when supplying immutable transcript input to the cached panel
projector. Independent committed PASS accepts current read compatibility with440
distinct tests. Both production callers still consume retained legacy resources.
Genuine public Backend snapshots in tests establish compatible observation;
typed owning resource/controller/opening/settings adoption remains open. Follow
[the accepted evidence](../../../.archive/10-04-extract-backend-capabilities/research/transcript-read-contract.md#independent-committed-reader-acceptance).
Existing projection and unrelated concurrent layout/Markdown prose above keep
their own scopes; this section updates only the borrowed-input boundary.

### 2. Signatures

The `resource/read.rs` type, fields and constructors use
`pub(in crate::ui::sessions)` visibility:

```rust
#[derive(Clone, Copy)]
struct TranscriptRead<'a> {
    timeline: &'a [TimelineItem],
    streaming: Option<&'a StreamingMessage>,
    streaming_hidden: bool,
    phase: &'a ConversationPhase,
    sources: u64,
    stream: u64,
    active: Option<&'a StreamEpoch>,
    retained: Option<&'a StreamEpoch>,
    completed: &'a [CompletionHandoff],
}
// impl<'a> TranscriptRead<'a>; same restricted visibility:
fn from_snapshot(snapshot: &'a octarium_api::snapshots::SessionSnapshot) -> Self;
fn from_legacy(resource: &'a crate::sessions::SessionResource) -> Self;
// UI SessionResource facade; same restricted visibility:
fn transcript_read(&self) -> TranscriptRead<'_>;
// Presentation; pub(super):
fn update_read(&mut self, conversation: TranscriptRead<'_>,
    may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool) -> bool;
// Retained legacy test wrapper; #[cfg(test)], pub(super):
fn update(&mut self, resource: &SessionResource,
    may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool) -> bool;
// AppView; #[cfg(test)], pub(in crate::ui):
fn test_with_services(window: &mut Window, cx: &mut Context<Self>,
    services: AppServices) -> Self;
```

`from_snapshot` currently has `#[allow(dead_code)]` for later owning adoption.
The test wrapper delegates to `update_read(TranscriptRead::from_legacy(resource), may_form)`.
The AppView constructor delegates directly to `with_services(window, cx, services)`.
Production `panel.rs::SessionPanel::new` builds a projection with
`resource.read(cx).transcript_read()` and `|_, _| true`; `panel/transcript.rs`
refreshes its retained projection with the same facade and viewport predicate.

### 3. Contracts and ownership

Timeline/streaming/hidden/phase come from actual domain conversation owners;
sources/stream/active/retained/completed come from existing TranscriptRevision
provenance. The snapshot adapter borrows `snapshot.conversation` and
`snapshot.transcript`; the legacy adapter borrows `resource.conversation()` and
`resource.transcript_revision()`. Domain `StreamEpoch`, `CompletionHandoff` and
`BlockIdentity` remain shared semantic types. The reader lifetime cannot outlive
those owners. Copying this input copies references and scalar facts; it adds no
deep conversation clone, mutable reducer, DTO, persistence or environment field.

`update_read` keeps cached per-item projection and existing counters, sparse
block indexes, completion correspondence, pair/display/source keys and source
locations. Token-only refresh does not revisit/format committed history. Closed
retained epochs cannot authorize completion handoff. Hidden/empty/phase rules and
original Copy/source bytes remain governed by existing projection/render owners.
The viewport predicate may defer valid grouping; invalid pairs must split.

UI retains entities, disclosure, focus, selection/navigation, scroll anchors,
Markdown caches and unsubmitted drafts under existing ownership. This pure view
supplies neither draft authority nor runtime identity authority. Backend/controller
owners validate lifecycle, service/workspace/generation, admission, commands and
errors. Reading a phase, epoch or snapshot cannot authorize a mutation.

### 4. Validation and error matrix

| Condition | Required result and owner |
| --- | --- |
| Snapshot or legacy adapter | Borrow actual fields; no allocation of authority or fallible lifecycle admission |
| Stable read | Same rows; committed visits/formatted atoms unchanged |
| Sparse token-only update | Preserve actual source block indexes and cached matching; no committed reformat |
| Verified completion | Preserve only keys supported by actual provenance correspondence |
| Hidden stream | No body or waiting placeholder; source remains retained |
| Empty/whitespace stream | Existing noninteractive waiting policy depends on phase and visible content |
| Settled phase | No streaming waiting placeholder |
| Duplicate/boundary/ambiguous pair | Independent source bodies; invalid pairs split immediately |
| Paused viewport with stale geometry | Defer valid new grouping; keep source data current |
| Closed/foreign/stale service or command refusal | Existing Backend/controller typed validation/errors; reader returns no command result |
| Actual tab pointer mouse-down | Stock Root clears selection; retained entities/source/disclosure/anchor survive |

### 5. Good, base and bad cases

Good: feed a genuine SessionSnapshot to the same projector and compare rows and
completion keys with the retained legacy adapter after actual routed events.
Base: load saved history without starting runtime; repeat its read with identical
rows and unchanged cache counters and saved bytes. Bad: rebuild a mutable reducer
from snapshot clones, infer command eligibility from display phase, transfer keys
by source range alone or manufacture selection/list offsets to prove interaction.

### 6. Tests required and assertion points

All five existing `panel/tests/typed_read.rs` controls passed within panel309:

| Control | Required assertion points |
| --- | --- |
| `public_saved_snapshot_borrows_exact_history_and_reuses_cached_projection` | Pointer identity for borrowed timeline/phase/completed and present stream/epochs; exact summary path and Unicode/tab/newline source; second update false with equal rows/counters; zero starts/commands; unchanged saved bytes |
| `public_runtime_snapshots_match_legacy_sparse_tokens_and_completion_keys` | Genuine public Prompt Delivered/start1 and actual routed events; matching timeline/stream/rows; source block7; no committed token visits or rematching; verified completion key; hidden stream without placeholder; two-section pair; retained exit without active epoch; unchanged saved bytes |
| `root_read_route_keeps_entities_keys_and_exact_virtual_copy` | Retained composer/scroller IDs and rows through locale/inactive/active changes; real click/cmd-a/cmd-c equals original source; legacy pointer identity |
| `root_read_route_preserves_disclosure_and_wheel_pause_across_theme` | Actual disclosure click, real wheel pause, same scroller/navigation after theme change, disclosure retained and no tail resumption |
| `root_read_route_painted_tabs_preserve_retained_state` | Stock Root/production WorkspaceDock, real tab clicks and bounded active/mounted reconciliation; same panels/resources/composer/scroller/rows/keys/timeline; focus containment, retained disclosure and wheel-created logical offset/navigation; empty selection after away/return; exact virtual Copy before switching and after genuine reselection |

The tab fixture forwards isolated AppServices before AppView startup work and
checks unselected startup ownership. It does not assert pre-tab selection survives.
Public completion proves semantic results; physical join/retirement of internally
detached fixture workers remains UNVERIFIED. Virtual TestPlatform establishes no
native window/system clipboard/installed-SDK/provider execution. Retain79 original
identical test files, panel/tests.rs's original prefix, exact reversed Presentation
reconstruction and complete original four-control prefix separately from seven
current concurrent test-file deltas and retired/renamed diagnostic assertions.

### 7. Wrong versus correct

```rust
// Wrong: a cloned observation becomes a second mutable reducer/command owner.
let mut conversation = snapshot.conversation.clone();
// Wrong: read.phase or read.active is treated as command authorization.

// Correct: borrow an observation for projection only.
projection.update_read(TranscriptRead::from_snapshot(&snapshot), |_, _| true);
// Current production compatibility route:
projection.update_read(resource.read(cx).transcript_read(), |_, _| true);
```

Keep command/lifecycle admission with existing Backend/controller owners. Preserve
the stock tab selection-clearing behavior and verify Copy through real reselection.
Full typed owning UI integration, concurrent presentation contracts and task ACs
remain open.

## Accepted asynchronous dependency forwarding

The [composition contract](../architecture/runtime-dependency-composition-contract.md#3-contracts)
covers actual `AppServices -> with_services -> SavedUiState ->
apply_startup_metadata` forwarding. Capture dependencies before asynchronous
startup; adopt with `result.metadata_store`, raw root policy, and
`saved.runtime_dependencies.clone()` after the stale-request and active/pending
switch guards. Stock Root controls traverse the genuinely composed public
Backend catalog, including None with neither boundary invoked. Preserve client
draft Arc, persistence/preferences and original stores. Legacy controller
supervisor ownership, idle/coherent typed owning/controller/composer/close/switch,
native and whole-task acceptance remain open.

## Retained Subagents rows and legacy Material 3 preview

This feature-specific contract remains outside the first Quiet foundation stage;
its legacy preview reference is not the current shared visual target. Do not
claim that theme/recipe adoption has migrated these row overrides.

The native row renderer in `ui/subagents.rs` follows
the Subagents section of `docs/previews/workspace-m3.css` and its Dock
overrides in the `.sa-pane` rules. Keep style ownership separate from observation,
inspection admission, session liveness and placement. The same retained surface
continues to move between Dock and right drawer hosts.

- The rounded outer row owns a 4% `on_surface` hover fill and a 7% `primary`
  selected fill. Hovering a selected row preserves the selected fill.
- Its interior detail button uses the pinned Kit's `ButtonCustomVariant`, with
  transparent normal/hover/active colors. `.ghost()` is transparent only at rest;
  it adds another background on hover/press. Styling the outer row alone cannot
  remove that extra surface. Preserve the real Button callback, accessibility
  label, tooltip, keyboard tab stop and focus indication.
- Disclosure buttons have their own 6% foreground hover/press fill. Inspector
  tabs have their own 8% primary selection fill, including their custom active
  color; a default selected ghost style would replace that choice.
- The Dock/pane CSS has a 52 px minimum. Browser measurement gives 54 px rows:
  a 50 px detail selector plus 2 px top/bottom row padding. Use 8 px corners,
  a 20 px disclosure column and 4 px end padding. The label is normal-weight
  12/20; metadata is 10/16, with 2 px between those lines. Content gap is 8 px
  above the 1100 px viewport breakpoint and 4 px at/below it.
- Leave 4 px only between root groups; child rows are contiguous. A needs-attention
  hint uses localized warning text alongside the current tool; preserve both.
  Compact pane rules hide the long-running text hint while keeping its source state.
  Static metadata/hints expose real Label accessibility values, not test-only labels.
- Hierarchy advances 19 px per level: 10 px margin, a 1 px guide and 8 px padding.
  Paint guides in a separate gutter, outside rounded row backgrounds. Continue
  the guide through contiguous child rows. Do not put the guide on the rounded row
  border or extend it through the gap between different roots.
- Running uses a 10 px indicator with a one-second linear rotation and a stable
  key derived from the opaque row identity. The pinned GPUI animation machinery
  handles reduced motion. Keep a static status icon/text in that mode and verify
  no continuing animation frames are requested. Stock `Spinner` defaults to
  0.8 seconds/ease-in-out, which differs from this preview.

Status meaning remains readable through localized text, symbols and semantic
colors; it does not depend on movement or color alone. Animation cannot trigger
inspection, change selection or authorize keeping a backend runtime alive.

Verification must inspect the actual painted scene, not only stored selection
or style-builder values. `Window::painted_quads()` uses scaled coordinates;
compare against test-support logical bounds using `window.scale_factor()`.
Exercise hover, mouse-down and selected-with-hover in light/dark narrow/wide
windows to catch a nested button fill. Advance the virtual clock while a running
row is mounted and verify unchanged row geometry, then reduce motion and check
the frame queue. Existing tests must still traverse exact inspector correlation,
host selection, refresh, retraction, transcript and virtual Copy paths.

Virtual quads and frame scheduling establish GPUI behavior. Desktop compositor
pixels and actual system input require separate native evidence. Do not turn a
passing row fixture into a claim that the full all-run observer, protocol
consumer, historical restoration or native desktop acceptance is complete.
