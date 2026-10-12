# UI module guidelines

## Scope and public boundary

Use this guide when adding or reorganizing GPUI application UI code. The UI
module renders typed state and dispatches commands. Pi process/protocol work
belongs to `crates/minipi-pi/src/`; replayable projections and workspace identities
belong to `crates/minipi-domain/src/`; file policy, retained sessions, persistence
and neutral workspace contracts belong to `crates/minipi-backend/src/`. Theme
tokens and retained GPUI editor/controller code stay in `crates/minipi-ui/src/`.
See [Directory Structure](./directory-structure.md) for the six package owners.
GPUI dock conversions and panel construction live in
`crates/minipi-ui/src/ui/workspace/snapshot.rs`; follow
[Workspace Dock Snapshot](./workspace-dock-snapshot-contract.md) for that boundary.

Keep `minipi_ui::app::open_app(cx)` and its delegated `crate::ui::open_app(cx)`
entry point. `crates/minipi-ui/src/ui.rs` is the facade and should contain module
declarations and narrowly selected exports, not implementation. Keep child
modules private by default. Add `pub(super)` or `pub(crate)` only when a real
sibling or crate-level caller requires it. Do not expose nested UI paths as
public API.

## Target hierarchy

```text
crates/minipi-ui/src/
├── ui.rs                         # facade and public open_app boundary
└── ui/
    ├── app.rs                    # AppView state and composition
    ├── launch.rs                 # app startup, window options, close-handler setup
    ├── shell.rs                  # shell module root
    ├── shell/
    │   ├── layout.rs             # outer shell regions and render composition
    │   ├── chrome.rs             # title-bar placement, drag regions, native controls
    │   ├── background.rs         # background events, catalog load, foreground drain
    │   ├── close.rs              # file/session/window close sequencing and flush
    │   ├── persistence.rs        # snapshot capture, restore coordination, scheduling
    │   └── notices.rs            # floating error toasts, close decisions
    ├── workspace.rs              # workspace module root
    ├── workspace/
    │   ├── navigator.rs          # projects and workspace navigation UI
    │   ├── switch.rs             # prepare, confirm, commit, cancel transitions
    │   ├── dock.rs               # recursive dock restore and panel registration
    │   ├── dock/
    │   │   ├── presentation.rs   # panel titles and resource-aware close controls
    │   │   └── skin.rs           # Material dock/tab appearance over stock behavior
    │   ├── snapshot.rs           # neutral snapshot / GPUI conversion and panel encoding
    │   └── files.rs              # FilesSurface mounting and file panel coordination
    ├── files.rs                  # Files surface, retained editor and panel facade
    ├── files/
    │   ├── editor.rs             # retained GPUI editor facade
    │   ├── editor/
    │   │   ├── controller.rs     # input, background I/O and close coordination
    │   │   └── resource.rs       # retained input entity plus backend FileResource
    │   ├── navigator.rs          # tree presentation and interaction
    │   ├── panel.rs              # dock-facing editor panel
    │   └── surface.rs            # file resource and panel coordination
    ├── sessions.rs               # session UI module root
    ├── sessions/
    │   ├── catalog.rs            # session discovery and catalog presentation data
    │   ├── sidebar.rs            # session rows, reorder, status and age presentation
    │   ├── status.rs             # session-only chips and row badges
    │   ├── commands.rs           # shell-to-controller actions and panel sinks
    │   ├── controller.rs         # SessionId command/lifecycle facade
    │   ├── controller/
    │   │   ├── backend.rs        # injected runtime adapter and worker spawning
    │   │   ├── commands.rs       # command dispatch and feedback
    │   │   ├── opening.rs        # independent saved history/catalog loading
    │   │   ├── settings.rs       # model/thinking intent coordination
    │   │   ├── runtime.rs        # runtime polling and generation checks
    │   │   ├── lifecycle.rs      # stop, end, close and release transitions
    │   │   └── projection.rs     # typed response/event projection
    │   ├── resource.rs           # facade for backend's retained session state
    │   ├── panel.rs              # dock-facing retained session panel facade
    │   └── panel/
    │       ├── transcript.rs     # transcript composition and virtualization
    │       ├── presentation.rs   # cached display/source identities and exact-ID pairing
    │       ├── information.rs    # common header/disclosure and section geometry
    │       ├── content.rs        # typed detail payloads and selectable text
    │       ├── tool_summary.rs   # bounded tool-family summaries
    │       ├── scroller.rs       # feature-private adapter over the existing ListState
    │       ├── rows.rs           # message, marker, diagnostic and streaming rows
    │       ├── composer.rs       # draft, input and submission UI
    │       ├── activity.rs       # status, model, thinking and activity UI
    │       └── extensions.rs     # extension dialogs and replies
    ├── settings.rs               # appearance settings module root
    ├── settings/
    │   └── appearance.rs         # appearance selection and pending overrides
    ├── components.rs             # shared widget module root
    ├── components/
    │   └── controls.rs           # repeated feature-agnostic notice actions
    ├── test_support.rs           # test-only shared fixtures
    └── test_support/
        ├── app.rs                # themed app/window setup
        ├── pi.rs                 # session summary test fixture
        └── performance.rs        # GPUI-neutral performance counters/samples
```

This tree shows the main production boundaries and reused test support. App,
controller and panel tests stay with the UI implementation. Pure retained-session
resource tests live under `crates/minipi-backend/src/sessions/resource/tests/`.
File fixtures remain in UI's `app/tests.rs` because only the app integration tests
consume them. Use `foo.rs` module roots with `foo/` children throughout owned
source. Create a submodule when it isolates a cohesive concern, has meaningful
callers, or enables focused tests. Avoid empty placeholder modules or moving code
solely to hit a file-size target.

## Module responsibilities and dependency direction

- `app` composes feature and shell surfaces. It owns top-level GPUI state and routes interactions through typed methods.
- `shell` owns the application frame, platform chrome, global background events, close sequencing, and UI persistence orchestration. It does not decode raw Pi protocol or own filesystem containment.
- `workspace` coordinates workspace navigation, dock state, and file surfaces. It consumes identities from `domain::workspace`, validated snapshots from `workspaces::dock`, open-tab registration from `workspaces::registry`, and file operations from `files`.
- `sessions` coordinates session presentation and lifecycle. It consumes typed runtime/projection contracts from `pi` and `domain`; it must not duplicate protocol decoding.
- `settings` owns appearance preference UI. Theme definitions and token ownership stay in `theme`.
- `components` contains feature-agnostic widgets with multiple real call sites. A single-use widget stays with its feature until reuse is demonstrated. In the current tree, session status and shell notice chrome stay in their feature modules; `components/controls.rs` contains only a compact outline action with callers in shell, workspace, and sessions.
- A Rust descendant may access its ancestor's private items; a sibling cannot. Moving `AppView` to `app.rs` changes that relationship. Keep fields private and define narrow accessors or grouped state contracts for cross-feature coordination. Methods defined in a child module need an explicit restricted visibility when called from its parent. Do not expose every field or add a forwarding method solely to mask a wrong boundary.
- `test_support` exists only under test configuration and is not a production API.

Dependencies point from app/features to shared UI components and existing service/domain contracts. `components` must not depend on `app`, `workspace`, or `sessions`. Avoid sibling-module cycles. Use narrow methods, callbacks, or sink traits at integration seams instead of widening field visibility.

## Shared components

Before extracting a component, search for existing implementations and callers. Promote a widget into `components` when at least two feature areas use the same presentation/interaction contract and its API can stay independent of their internal state. Keep feature-specific styling, state transitions, and callbacks at the feature boundary.

Current examples:

- `components::controls::compact_outline(id: &'static str) -> Button` is used by shell notices, workspace navigation, and session composer controls. It applies the project's compact outlined action style; each caller owns its label and callback.
- `sessions::status::{chip, icon_status_badge}` stay private to sessions. Several session views consuming a helper do not make it a cross-feature component.
- `shell/notices.rs::notice_bar` stays private to that module; only the derived background-input notice renders it now.

The shell's error surface is a floating toast stack, not an inline bar. `ShellState::notices` keeps one entry per failure, oldest first; `push_banner` records an error and collapses a duplicate message already on the stack. `AppView::render_toasts` renders the stack as the last child of the app root, absolutely anchored `bottom(spacing::LG)`/`right(spacing::LG)` at `px(380.)` wide (capped at `relative(0.92)`) with a `shape::PANEL` radius over `surface_container_high`, so no pane's `overflow_hidden` can clip it. Each toast carries an `error` accent icon and a compact ghost Close button that calls `ShellState::dismiss_notice`. An outstanding project-removal decision renders as the bottom card of the same stack with Retry/Cancel. `render_background_notice` and `render_session_close_decision` stay inline because they are state projections or blocking decisions, not accumulated errors. Do not reintroduce a single `banner: Option<String>`; that field is gone and the shell owns the stack.
- `test_support::app::init_themed_app` is reused by app and dock tests. `test_support::pi::session_summary` supplies UI session fixtures, while `test_support::performance` supplies UI observations only in test builds. Backend resource tests own their independent neutral fixtures.

Do not add fake consumers to justify a shared module or create generic wrappers without repeated, meaningful project behavior.

The user-approved foundation stage may register the six source-backed interfaces
in [UI Component Foundations](./ui-component-foundations-contract.md) before
consumer migration. Their focused tests and narrow documented `dead_code`
allowances do not establish production adoption. Keep the separate migration
confirmation and remove allowances when real callers adopt them.

## Workspace dock appearance

`workspace/dock/skin.rs::dock_area(window, cx)` installs app-owned
`DockAreaRenderer` and `TabGroupRenderer` implementations through the locked
Kit's public renderer seam. Delegate stock group actions, active-panel caching,
drop indicators, side-dock resizing and unknown-panel construction to `DockSkin`.
Keep layout mutations and snapshot ownership in the existing dock engine and
workspace coordinator. Registry source and global border tokens stay unchanged.

Inset each tab group's frame with `spacing::XS` inside its resizable slot.
Resize-handle appearance only paints; it does not reserve a gutter. Do not add
flex gaps between resizable slots or rewrite persisted split sizes for visual
spacing. The tab bar and content form a `shape::PANEL` surface with rounded top
and bottom corners. Tabs retain `shape::CONTROL`; the selected tab uses
`primary_container` and `on_primary_container` without decorative side borders.

Keep the pane's inner cards identical and level. The conversation dock uses
`.p(spacing::XS)` on its container, which combines with the tab group's own
`spacing::XS` frame inset to place the dock card 8 px inside the pane on every
side. The file panel reaches the same 8 px with `p(spacing::SM)` on
`files-tree-panel` and `p(spacing::SM)` on the empty placeholder, so an unmounted
workspace keeps the mounted panel's frame and selecting a workspace does not
move any edge.

Every center placeholder uses one shared boundary too. `center_placeholder_card`
renders a `shape::PANEL` card, and each branch wraps it in `.p(spacing::SM)`, so
an empty workspace, a project with no selected workspace, and an unavailable
workspace all draw the card the mounted dock draws. Do not paint a placeholder
flat across the pane: the pane keeps the same container edge whether or not a
panel is mounted. Do not add a top-only inset to any of these cards either; the
pane header's own `pt(spacing::SM)` supplies the gap above and the card's bottom
inset must match it.

The element that paints the card's bottom strip owns the card's bottom corners.
GPUI's `ContentMask` carries only `bounds`, so `overflow_hidden` clips with a
rectangle and never with a rounded path; a rounded ancestor background cannot
round a child that paints over it. `SessionPanel` and `FilePanel` therefore put
`rounded_b(shape::PANEL)` on their own root, because their `bg(surface)` covers
the dock's `content_frame` background at the bottom edge. When adding a panel that
fills its tab group, give its root the bottom radius too, or the card grows
square corners.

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

The file panel's card is a `v_flex` holding a 32 px `files-panel-heading` bar
(`FilesText::PanelHeading`) above the tree, with `files-panel-actions` reserved
beside the heading for adjacent capabilities such as git. The tree keeps the
`spacing::SM` inset on the card's other three sides.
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

The rail's appearance and language controls are both hosted by
`gpui_kit::base::Popover`, so the two settings surfaces behave alike: each opens
below its trigger, closes on an outside click, and leaves the trigger in place
while open. `render_appearance_control` builds the appearance one from
`AppearanceCopy`, which resolves every localized string before the popover content
runs, because that closure has no `AppView` access. Its click handlers go through a
retained `WeakEntity<AppView>`.

Keep the appearance panel out of the rail's own layout. Rendering it inline made
the rail header and list heights depend on whether the panel was open. Do not style
the `Popover` element itself with padding or margins: `Styled` on a `Popover` styles
its trigger container, which sits in the header row, so `.p(spacing::SM)` there grows
the trigger from 32 to 48 and pushes the whole header down. Put the popup's padding
on its content root instead.

A selection inside the appearance popup leaves it open, so several modes or presets
can be compared before dismissing it. Assert the shared host through the popup's
ancestor path (`palette_control_opens_the_same_secondary_window_as_the_locale_selector`)
rather than through rail geometry.

## Session stream presentation

Keep assistant prose and outer operational/information/diagnostic bodies unboxed on the shared transcript surface. A content-sized, right-aligned user bubble uses `MaterialTokens.surface_container_high`, `theme::shape::APPEARANCE_PANEL`, and the existing spacing tokens. Cap it at 80% of the available row width and allow long text to wrap. Expanded JSON, incomplete JSON, source-code and terminal sections may use `surface_container_low` with `shape::ROW`; this fill encloses only its section payload. Ordinary text/thinking details and all information headers stay unfilled. Keep assistant and operation content left-aligned, without avatars, tails, shadows or outer borders.

`information.rs` owns leading slots, text columns, disclosure and payload placement for every non-prose transcript kind. Tool/Terminal and actual Thinking bodies collapse through `InformationKind::supports_disclosure(&self) -> bool`, used by both projection and renderer dispatch. Keep `is_tool` as tool classification. Interactive headers reserve one 16 px leading affordance, then `spacing::SM` before text. That single slot holds the semantic icon at rest and swaps to the disclosure arrow while the pointer is on that 16 px slot, pointing at the state a click would move to. Both glyphs stay mounted and the swap is a per-row `group_hover` style change, so the disclosure stays programmatically available: the header keeps `aria_expanded` and the affordance keeps the localized `SessionExpandRecord`/`SessionCollapseRecord` label. A record that carries an activity state ends its header with that localized state label, colored by `information::state_color`; the leading icon shares the color, and the label itself uses `information::label_color` (the error role on a failure, the muted variant for Thinking, otherwise `on_surface`) so the state reads from the icon and its label rather than from the record's name. Their single-line header stays unchanged during disclosure and has no trailing arrow. Thinking uses one localized heading, no thought excerpt or structured-data fallback, and one complete original unfilled text section when expanded. Other kinds show their displayed content beside the same semantic icon, without a disclosure button or empty slot. With only one leading slot, every information kind's text column starts at the same left offset (`spacing::XS` inset, 16 px affordance, `spacing::SM`); no kind reserves a second slot, and a row that cannot disclose never renders an arrow. Verify the resting icon, the arrow under the pointer in both collapse states, the icon returning when the pointer leaves, that a pointer on the header text does not reveal the arrow, and that one hovered row never reveals another row's arrow. Plain directly visible text has no repeated preview. Shared `information/sections.rs` preserves selection, section surfaces and stamped probes.

Expanded bodies sit at a compact `information::BODY_INSET` (12 px: the row's `spacing::XS` inset plus one full `spacing::SM` step below the header's own origin). The disclosure path indents away from the header's text column; direct information has no disclosure column, so its payload block stays aligned with the column that holds its label. Adjacent sections are `spacing::SM` apart, and a filled payload carries its own `spacing::MD`/`spacing::SM` padding rather than insetting its text separately. The retired 48 px inset and the negative payload margins that compensated for it are gone: do not reintroduce either, because they derived the body's left edge from the header's slot arithmetic instead of from a stable row inset.

Every expanded payload carries its own copy control on its first text line. Reserve `information::PAYLOAD_COPY_SLOT` (28 px) on the payload's right and place the `information::PAYLOAD_COPY_CONTROL` square (24 px) at `right(PAYLOAD_COPY_SLOT - PAYLOAD_COPY_CONTROL)`. The remaining 4 px stays inside that slot; applying the row's text inset again would move the button into the payload text. Keep the filled/plain vertical placement from `copy_top`. The button writes that payload's own `Content::text`, including label-less Detail payloads, so it cannot copy a sibling's source. Use `gpui_kit::base::Button` with explicit width and height; the higher-level Kit button's 32 px height adds an unwanted row to a one-line payload. Retain selection and `SessionPanel::copy_details` alongside the button.

`ContentBlock::Image` keeps Pi's base64 `data` next to the mime type, so an absent payload and a malformed one stay distinguishable. `content.rs` decodes it with the pinned `base64` version while preparing the payload and caches the `Arc<Image>` under the same source-revision identity as every other prepared payload, so wheel redraws never re-decode. `information/sections.rs` renders a bounded thumbnail (`information::IMAGE_THUMBNAIL_WIDTH`/`HEIGHT`, `ObjectFit::Contain`) inside the existing filled surface, and clicking it opens the in-panel viewer from `image_viewer.rs`. That viewer closes from its own control or a background click and is released with the panel; missing, malformed or unsupported image data falls back to the text placeholder. The payload keeps its copy control, which still writes the placeholder text because there is no image clipboard path. No headless native capture exists in this repository, so pixel output cannot be verified here: prove wire and domain retention, decode identity, the rendered element's bounds, the viewer's open and close state and the fallbacks, then state the pixel gap explicitly.

`panel/layout.rs` resolves the shared frame and text areas against the actual pane content width. With pane width `P`, outer gutter `G = 16 px` and cap `880 px`, the reading frame is `C = min(max(P - 2G, 0), 880)`. The scroller and composer each own their region's outer gutter once. `layout::column()` delegates to `theme::sizing::session_content_box()`; `ReadingColumn::for_pane(P).width()` delegates to `session_content_width(P)`. Keep the viewport full width and center the capped frame without adding another reading-column gutter. Cover fractional widths, the 880..912 px transition, and collapsed panes with rendered geometry.

The shared body text inset is `layout::TEXT_INSET = sizing::STREAM_CONTENT_INSET = 16 px`. Assistant prose, Thinking placeholders, information bodies and nested payloads resolve their available width inside that boundary. Compare the user bubble's **text** edge with this boundary: its 12 px internal padding leaves the bubble's outer right edge 4 px inside the frame, while its text right edge matches the frame's 16 px text inset. Preserve intrinsic short bubbles, the 80% long-bubble cap, and full source copying. `tests/row_layout.rs` checks inner text geometry in both appearances; the existing outer-bubble assertions remain separate checks.

The reading column does not clip prose. Give Markdown roots and their wrappers `w_full().min_w_0()` so layout receives the real inner width; retain normal whitespace and body typography on `MappedTextView` for both Base's ordinary `Inline`/`StyledText` path and mixed-content `InlineFlow`. `information/sections.rs` keeps the left hierarchy indent separate from the shared right text boundary: disclosure adds `information::BODY_INSET` on the left, while direct information starts inside a body that already carries the row inset. Account for padding, indentation and control slots once. Source, AST styles and selection must survive width changes without inserting source newlines or dropping fragments.

Resolve the composer with `layout::COMPOSER_SIZE = Size::Medium` and its public `input_px()`. `composer_input_padding()` subtracts that editor padding and the 1 px frame border from `TEXT_INSET`; apply the same size to the actual textarea. `composer_draft_start_uses_the_committed_editor_layout` observes the editor's `range_to_bounds(&(0..0))` at wide/narrow panes in both appearances. Matching outer frames or adding padding constants alone does not establish the draft text origin.

Verify that no row kind crosses the bubble's own right edge (`no_stream_content_crosses_the_user_bubble_right_boundary`) or the column right edge minus `sizing::STREAM_CONTENT_INSET` (`no_painted_transcript_content_crosses_the_shared_right_boundary`), keep a wide Markdown table inside the column (`wide_markdown_table_stays_inside_the_reading_column`), and check the column and the composer frame stay equal across widths, including the 880..912 px band (`transcript_and_input_share_a_centered_bounded_column`). `a_scrollable_stream_keeps_the_composer_column` runs a long, actually-scrolling stream at two widths, because a short fixture never paints a scrollbar and so never exercised the case a real conversation is in.

Reserving the boundary on the row is not enough on its own: the Markdown body must also be given a definite render area rather than a fit-content one. `rows::prose_row` fills the bounded row for a non-user message, so the renderer receives the exact width it may use and every block wraps inside it; without that the document measured its own natural width and a wide block could lay itself out past the row. `wide_markdown_table_stays_inside_the_reading_column` pins the render area to the bounded row width. Text, headings, inline code and fenced code blocks wrap to that area, and `production_theme_width_masks_and_table_scroll_remain_contained` pins that even long unbreakable tokens paint nothing outside the pane.

Tables retain Base's horizontal scroll renderer: `text_style` sets `table.overflow.x = Overflow::Scroll`, and Base owns the track at `max(viewport, sum of column floors)`, its viewport mask, cell padding, borders and source mapping. The plain wrapping renderer can leave columns unreachable, so retain actual horizontal wheel and last-column checks. In pinned GPUI, each absolute cell width snaps separately to device pixels while the summed track width snaps once. Many narrow columns can exceed the scroll range even when their text fits each cell.

The public `with_table_cell` refinement supplies `div().mr(-px(1.))`. It retains Base's shared per-column minimum, flex basis, growth, padding and cell overflow. The negative trailing margin gives each flex row room to absorb independent device-pixel snapping. Each row uses the same column constraints, keeping header and body borders aligned while larger runs wrap. The table viewport retains its mask and horizontal scrolling. Validate both cell allocation and source reachability at the supported display scale; the margin must remain smaller than the cell's text padding.

`production_table_last_column_is_reachable_by_horizontal_wheel` starts an 80-column table at the left edge and uses real wheel input to reveal its complete last-column chip. `production_mixed_table_keeps_its_short_code_column_reachable` covers long prose beside short code. `table_graphemes.rs` covers a wide emoji cluster, a medium mixed row whose final body chip must remain present, and a wrapping code sentence. The code-sentence fixture also compares actual first-column border bounds in the header and body within 0.5 logical px. Deduplicate repeated border primitives using all four bounds so distinct rows remain distinct. Both appearances and fractional panes preserve complete Copy. Retain the controls: fixed 48 px minimum cuts the wide cluster, a 480 px maximum loses a medium mixed-row body chip, and automatic minima bounded by a 160 px size suggestion misalign the two rows by about 30 px. Stock shared floors pass the alignment fixture. A painted quad's `content_mask` is the intersection of ancestor masks, so its width cannot establish the cell's own width. Observe the cell's actual bounds when diagnosing a clipped fragment.

Settings failures use a typed `ModelDiscovery` Stream diagnostic whose Retry control dispatches `SettingsIntent::Refresh` for the originating session. The composer has no settings footer. Rendered retry tests preserve both locales, the Light/Dark and narrow/wide geometry matrix, compact button containment, zero submissions and complete drafts. During a pending operation, a click dispatches nothing and preserves the original failure identity without appending a diagnostic. Dock fixtures reset inherited shell visibility and pending restoration ids before manually seeding their own state.

Retain pane bounds from prepaint and coalesce the next-frame refresh; a dock divider can resize the pane without changing `window.viewport_size()`. Read list geometry outside its row-render borrow. On width changes, invalidate stale probe geometry and rebase queued restoration while retaining source keys and paused/tail state. Markdown chunk keys include width and resolved typography: retire old measured heights to estimates, and never submit a spacer as a fresh measurement. Visible/overscan chunks remeasure under the new key without reparsing unchanged source or traversing the full document on stable wheel frames. `tests/vertical_layout.rs`, `tests/markdown_chunk_layout.rs` and the queued-restore case in `tests/scroll_layout.rs` cover these transitions.

Use `TestAppContext` and its returned `VisualTestContext` for virtual production-window checks. Measure text inputs, rendered runs, source reachability and actual controls in addition to wrapper bounds. Equal frames, background masks and exact Copy each establish different parts of the contract. A passing fixture, including saved-history replay, does not prove that an unreplicated native screenshot defect is fixed; record that evidence limit explicitly.

If a marker's unmatched normalized detail remains as a plain body section, omit its repeated heading preview while retaining all distinct raw data. Any information record that carries an activity state, markers included, keeps its localized queued/running/etc. text in the header and in the accessible label; color alone does not convey state, and the state stays out of the bounded summary preview.

A labelled Input/Output section names its payload's format (`information/sections.rs::payload_format`) beside the section label, in the same muted label role: `session-payload-json`, `session-payload-code`, `session-payload-terminal`, and `session-payload-incomplete-json` while tool arguments are still streaming. Plain text and literal Thinking payloads carry no format label. `shared_format` supplies one label only when every filled payload in the section agrees, so a mixed section stays unlabelled instead of naming one payload's format for the whole section.

`Content::marker_details(kind: MarkerKind, detail: Option<&str>, raw: Option<&Value>) -> Vec<Content>` presents ModelChange and ThinkingLevelChange as one complete plain value, with no raw JSON or disclosure. A nonempty normalized detail wins even when raw differs. Absent/whitespace detail uses only nonempty string `provider`/`modelId` or `thinkingLevel`; structured/unreadable values leave the meaningful heading alone. Preserve the original detail bytes and the raw resource value. Background/subagent records still omit a normalized detail only when an exact raw `detail` field represents it, retaining their full distinct JSON. Verify long readable values, missing/mismatched fallback, one text representation, raw-value equality and no disclosure in both themes/widths.

Shared section rendering must retain plain selectable text for actual Thinking
and ModelChange/ThinkingLevelChange values, even when they contain Markdown
headings or fences. Choose this behavior by `InformationKind`; a surrounding
Markdown renderer must not consume their literal markers or change copied text.
Verify the original full string through selection and `cmd-c`.

Use `MaterialTokens` semantic colors for operational/diagnostic icons and severity. Assistant prose and user bubbles have no role icon. Omit repeated visible generic role titles while retaining accessible role/severity labels. New tool/terminal and actual Thinking bodies start collapsed; other displayed information and user/assistant prose stay directly visible. Cached tool/marker summaries collapse whitespace and contain at most 60 Unicode characters plus an ellipsis; complete readable model/level bodies have no such bound. Tool-family adapters choose explicit target/scalar fields and render a filename once. Preserve punctuation in text/terminal previews. Selection and Copy recover original thought/terminal whitespace without toggling; only interactive headers own toggle handlers and keyboard activation.

After its ToolResult/Bash adaptation, `Presentation::item` suppresses separate protocol envelope/metadata projection for typed User/Assistant/System messages. Preserve their normalized blocks in order, including mixed prose/Thinking/tool blocks and literal JSON authored as text. Keep raw domain/resource data unchanged. Distinct ToolResult/Bash metadata and independent custom/unknown/raw records retain their conservative complete presentation: decompose only when correspondence proves coverage, otherwise use one full envelope. Never replace a distinct raw value with normalized details.

Empty/whitespace Thinking uses cached `Atom.visible = false`. Preserve the atom and its Boundary in cached semantic order, so hiding it cannot pair tools across a source boundary or change real block indexes. Skip invisible atoms only when constructing displayed rows, with no empty controls or gap. Include visibility in streaming topology: a mixed stream can gain/lose thought text while its global placeholder remains disabled by prose. Empty-only Streaming keeps the existing noninteractive progress placeholder. Verify history/mixed content, raw retention, boundary pairs, both visibility transitions and rendered widths/themes.

`presentation.rs` produces one virtual row per prose block or information body. Pair original, non-empty exact tool IDs only when one visible call and one visible result exist and the call precedes the result within an uninterrupted operation segment. Duplicate calls on User/System/Custom/ToolResult boundary records also invalidate a pair. Prose, Thinking, images/raw blocks, markers, notices, diagnostics and standalone Bash executions are boundaries. A paired operation has Input then Output sections at the call position; its result source remains mapped to Output. Unmatched/ambiguous sources stay visible in source order. Every operation keeps independent disclosure and virtualization. Matching occurs in the cached projection, never in row paint.

The panel retains independent SourceKeys, DisplayKeys and source references. Store namespaced DisplayKey disclosure through the existing resource `set_expanded`; source indexes are navigation locations. Migrate valid legacy `session-row-{index}` keys once, prune retired tracked keys, and collapse unverifiable replacements. Actual sparse stream block indexes, generation/epoch and verified role/kind/tool-ID correspondence govern completion transfers. `crates/minipi-backend/src/sessions/resource/provenance.rs` supplies transient source/stream revisions and bounded completion stamps; it does not change decoding, the reducer, lifecycle or persistence. Phase/activity/no-op events preserve append-backed handoffs, while conservative mutable history access invalidates unverifiable provenance. Streaming token updates must not revisit/reformat committed history.

The locked stock MessageScroller hides precise list/viewport access. `scroller.rs` therefore owns a session-private compatibility adapter over the same public GPUI ListState, retaining the used mask/bar, overdraw, notifications, row gaps, localized Jump latest and tail-follow behavior. Keep a zero final-row gap and preserve the entity/list/cache across pane switching. Reconcile DisplayKeys with targeted splices and remeasure same-key content/disclosure changes. A paused reader retains a surviving source row's logical offset subject to shrink/reflow clamping. Do not reset or resume tail following to repair a paused anchor.

Production row/section probes carry frame, revision, width and disclosure stamps. Read probes and list geometry after the frame, outside child list borrows. While paused, defer valid group creation touching visible sources; stale/missing geometry delays creation across the pane. Apply revalidated pending groups after they leave view, explicit Jump latest or actual tail re-engagement. Split invalid pairs immediately. A measured Output target moves to its standalone header at zero; stale geometry uses the surviving primary source/header or next/previous source fallback. This is a source/header fallback, not a promise of exact subsection pixels. Cancel/rebase queued restores after user navigation, source revision, width or disclosure changes, and verify restoration after mounted layout.

The transcript and composer share `theme::sizing::SESSION_CONTENT_MAX_WIDTH` (880 px) and `theme::spacing::LG` side insets. Keep the scroll viewport full width and cap content, not row count. The composer outer wrapper supplies spacing only, and `composer_input_frame` draws one border and no fill: `outline_variant.alpha(0.65)` at rest, with only the colour changing on focus. Keep its radius at `shape::ROW` and the actual draft origin at `layout::TEXT_INSET` (16 px), resolved through the public editor padding. Retain both focus/blur subscriptions so the outer frame repaints when focus moves without a draft edit. Keep the inner textarea borderless. With notices or short windows, the transcript uses `flex_1().min_h_0()` and the composer stays visible. The localized non-interactive Thinking placeholder uses GPUI Kit Spinner while no visible response content exists, honoring reduced motion. Empty/whitespace-only streaming thoughts keep that placeholder; nonempty thought content replaces it with its collapsed interactive Thinking body. Hidden streams expose neither body nor placeholder; settled phase removes the placeholder. Composer Send/Stop follows `ConversationPhase`: settled empty drafts disable Send, sendable drafts enable it, and Streaming/Retrying/Compacting show Stop. Send and Stop are localized icon-only controls: Send uses the primary outline variant and Stop the danger outline variant, so both carry a colored fill and border. The composer no longer offers End; sessions close through the workspace tab close control. Queue actions keep their localized icon-only controls and callbacks. Render only the queue-mode labels; the plain Prompt mode label is omitted. Show the context-window ring in the same toolbar row after the thinking control: `session-context-usage` wraps a 16 px `ProgressCircle` colored `primary` below 75%, `warning` from 75%, and `error` from 90%. The percent is `ConversationState::context_tokens` over the selected model's `contextWindow` metadata, resolved from the confirmed model or the live provider/model; the ring is hidden until both are known. History projection fills `context_tokens` from the last assistant message's `usage` (`input + cacheRead + cacheWrite`, or `totalTokens`), so reopening a saved session restores the ring, the model label, and the thinking label without a new turn. Hovering the ring opens a M3 rich tooltip (component `Tooltip` at 12 px corner and padding) with the one-decimal percent as a `title_small` medium-weight title and a `body_medium` `{ $used } of { $window } tokens` supporting line from `session-context-detail`, so the exact percentage and window size are reachable without widening the toolbar.

The model chooser shares the composer's input typography. Apply `.text_sm()` directly to model names with `typography::BODY_SMALL.line_height`; the locked Kit's `ListItem` applies `.text_base()` internally, so setting text size only on the popup does not size its names. Enabled names use `on_surface`; disabled names use `on_surface_variant`. Provider headers and model IDs use `typography::LABEL_SMALL` and `on_surface_variant`. Keep names and IDs in a full-width, minimum-zero vertical column with truncation, `spacing::MD` horizontal row/header insets, and `spacing::SM` row padding. Bound that column from the same popup-width helper, reserving the list gutters, row insets, and check slot; the Kit's inner full-width wrapper can otherwise push a long name's check marker into the row's right inset. Confirmed rows use `shape::ROW`, `primary_container`, and the existing check icon. Retain the searchable list entity, viewport bounds, and stock popover border and radius; use `spacing::XS` for popup padding and inner list gutters. Inspect the native popup beside the composer in both themes, including a long model name and its selection marker, and run the existing settings interaction tests.

The model and thinking triggers rest transparent, but their hover, pressed, and open states must stay legible in dark mode. The Kit's ghost variant paints `secondary_active` and `button_active`, which darken the already dark surface and hide the clicked trigger, so both triggers use a custom variant: transparent at rest with a primary tint (`primary.alpha(0.14)` on hover, `primary.alpha(0.28)` on press and while the popover is open) and `on_surface` text. Do not switch these triggers back to `.ghost()` without rechecking dark-mode contrast.

The Pi settings status footer shares the toolbar's `spacing::MD` inset and `spacing::SM` bottom spacing. Keep its message region flexible and Retry intrinsic-width, using `compact_outline`, a refresh icon and the existing `SettingsIntent::Retry` sink. A non-pending failure has `Role::Alert` and the semantic error icon/color; pending status is neutral. Do not render a Last Known fallback. Disable Retry during an operation. The locked Button omits a native disabled flag, so prove suppression by actual activation, not by interpreting a missing snapshot flag. Keep drafts and prompt submission unchanged.

### Executable projection contract

1. **Scope/trigger:** Changes to display grouping, disclosure identity or stream invalidation must use the existing presentation/provenance owners. Protocol/domain/persistence remain unchanged.
2. **Signatures:** `Presentation::update(&mut self, resource: &SessionResource, may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool) -> bool` controls cached projection; its predicate may delay valid pair formation but cannot retain an invalid pair. `InformationKind::supports_disclosure(&self) -> bool` allows Tool/Terminal/Thinking independently of tool classification. `Content::marker_details(kind: MarkerKind, detail: Option<&str>, raw: Option<&Value>) -> Vec<Content>` owns readable marker adaptation.
3. **Data contract:** `TranscriptRevision` contains `sources`, `stream`, `active`, `retained` and `completed`. A `StreamEpoch` records `epoch`, accepted `generation`, final-row semantics and operation identity. A `CompletionHandoff` contains that epoch, `timeline_index` and actual sparse `BTreeMap<usize, BlockIdentity>` correspondence. These are transient fields. A closed retained epoch never authorizes a later completion transfer.
4. **Validation/error behavior:**

   | Condition | Required result |
   | --- | --- |
   | One exact non-empty call/result, call first in one segment | One operation, Input then Output; retain both source references |
   | Duplicate visible ID, reversed result or a boundary | Keep independent source bodies; split an existing invalid pair immediately |
   | Token-only stream update | Rebuild the cached tail only; zero committed payload formatting |
   | Batched visible MessageEnd/TurnEnd/AgentSettled | Preserve verified append-backed handoffs |
   | Marker-only/hidden/empty/ambiguous completion, changed role/index/ID | Fresh or retired keys; no range-only transfer |
   | Model/level detail present, including raw mismatch | One complete plain normalized value; raw stays in resource |
   | Model/level detail absent or whitespace-only | Explicit nonempty string fields only; heading alone if unreadable |
   | Ordinary User/Assistant/System envelope or protocol metadata | Hide that representation; preserve normalized blocks and raw source |
   | Tool/custom/unknown envelope correspondence cannot be proved | One full envelope; retain distinct normalized details |
   | Nonempty streaming Thinking | Replace waiting placeholder with collapsed Thinking body |
   | Empty/whitespace Thinking, hidden stream or settled phase | Respect placeholder/visibility rules; no interactive waiting placeholder |
   | Valid grouping while paused with stale geometry | Defer creation across the pane; keep source content current |
   | Known Output target during invalidation | Standalone Output header fallback; no exact-pixel claim |

5. **Good/base/bad cases:** `call A, call B, result B, result A` produces two independent operations with source mappings. An unmatched call remains a collapsed input body. A duplicate ToolCall embedded on a User/System/Custom/ToolResult record forbids pairing even though that record is a segment boundary.
6. **Required assertions:** Cover duplicate roles/sparse updates, conflicting tool metadata, bounded stable headers, exact thought/terminal Copy, sparse/batched completion, source coverage, key uniqueness, zero committed visits on token updates, paused grouping and mandatory splits. Add ordinary-message metadata suppression with mixed blocks/authored JSON and unchanged raw source; full long model/level values and explicit missing/mismatched fallbacks; custom/unknown/tool metadata retention; Thinking mouse/keyboard reversal, inactive updates/completion/remount and empty/nonempty/hidden/settled placeholders. Render at 400/1200 px in both themes and verify native surfaces/content. Retry tests activate the actual button and prove originating intent, draft preservation and busy suppression.
7. **Wrong/correct:** Do not derive `shown` from expansion state, strip JSON delimiters from arbitrary text, classify disclosure by translated title, or scan back for matches during paint. Cache typed content and use the capability predicate; omit only the expressly hidden presentation while retaining source data. Do not transfer disclosure from a positive source index/range; require verified role, actual block index, semantic kind and exact unique tool ID.

Rendered tests should check the inner user bubble bounds, right alignment, short-message intrinsic width and long-message wrapping in narrow/wide light/dark views; both live and history messages share the same renderer. Check assistant left alignment, role accessibility labels, full content after expansion, virtualization, and pane-switch behavior. For composer styling, assert the spacing wrapper has no fill or border and the input frame has no fill and one `outline_variant` resting border that only the focus role recolours; at short window height with a multi-line notice, verify transcript height shrinks and the composer stays inside the pane. Observe the styled bubble with `.id(...).test_support()` instead of measuring only the full-width virtualized row. `ElementSnapshot` exposes bounds and labels but not background/border styling; verify surface colors, radius, and the unboxed exception through source/style inspection and native visual review when available.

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

Place focused model and rendering tests with the implementation they verify. Keep app lifecycle, persistence ordering, workspace switching, native close, and cross-feature interaction tests at the shell/app integration boundary. Put shared fixtures in `test_support` only when multiple test modules genuinely reuse them.

Tests use normal Rust submodules. The sole `include!` exception is the member-relative `/tests/fixtures/session_performance_fixture.rs`, now owned by `crates/minipi-ui/tests/fixtures/`, included under an explicit `#[cfg(test)]` performance module in `sessions/controller/tests.rs`. This shares a pre-existing measurement fixture with its controller harness; it is not a production module or arbitrary test shard. `crates/minipi-ui/tests/ui_architecture.rs` scans all UI source files and permits only that exact expression and test scope. Its lexical checks do not substitute for Rust name resolution or native interaction tests. Cross-package test configuration and deferred rename compatibility follow [Directory Structure](./directory-structure.md).

Follow the GPUI testing rules in `quality-guidelines.md`: avoid `use super::*` under `gpui_kit::*` wildcard imports when Rust's `#[test]` could be shadowed; honor render/paint frame boundaries; scope workspace-shell selectors by named product region; drive background tasks to an observable result with bounded waits. Preserve assertions when moving tests.

## Forbidden patterns

- Growing `crates/minipi-ui/src/ui.rs` with feature implementation. Keep it as facade.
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
[the executable contract](../../tasks/10-04-extract-backend-capabilities/research/typed-observer-discovery-contract.md).
Full typed panel/commands/opening/settings/composer/extension/close/switch adoption
remains open; frozen checks do not accept later concurrent presentation bytes.

Before moving code in a dirty checkout, capture the live source and existing diffs outside the worktree. A staged or HEAD version is not a rollback snapshot: overwriting from it can delete unrelated unstaged work. Revert only the exact task-owned edit, and preserve concurrent changes. Never describe an index restore as preserving the original implementation without comparing it to the pre-edit content.

For structural-only changes, preserve rendered output, event ordering, persistence semantics, close deadlines, workspace transition behavior, runtime generation checks, and the public `open_app` path. Run the focused tests after each extraction batch, then run:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline -j1
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test --workspace --all-targets --locked --offline -j1 -- --test-threads=1
```

Platform chrome changes also require the OS-specific checks in `gpui-window-chrome.md`. Record unavailable platform checks rather than treating another platform's build as proof.
