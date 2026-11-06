# UI style system

[UI contracts](README.md) · [Spec index](../README.md)

Octarium's current style definitions have two shared owners:
`octarium-ui-theme` defines visual roles and `octarium-component` composes those roles
into controls. Feature crates compose the controls and own their state and
commands. Use these existing owners when changing appearance.

The shared foundation now targets [Quiet](../../previews/README.md),
not Material 3. Theme roles are implemented; shared recipes and feature overrides
are adopted in stages, not a completed whole-product restyle. The readonly browser
preview is a visual reference, not native GPUI acceptance. The second stage adopts
continuous Shell/production Dock surfaces, quiet project navigation and creation
commands, the nested drawer choice and an opaque inset Composer. Feature-internal
Files/Subagents surfaces and other legacy overrides are not a completed migration;
session structure and behavior remain with their existing owners. The third stage
adopts the Quiet question geometry and tool-chain surfaces, the internal code/table
skin, natural-width drawer choices and aligned completion surfaces. The two latest
content screenshots supplied for that stage are preview design targets, not native
acceptance evidence. Existing data supplies factual operation counts and language
labels; unavailable per-tool times, filenames and diff statistics are not fabricated.
The fourth stage aligns the whole-window chrome/project context, navigation icon
lanes, labeled Settings footer and lower Dock/drawer bands. These bands share the
relative control tier under zoom, while the native top band stays 42 logical px.
Chrome, the right inspector and expanded tool-chain surfaces use the chrome role;
code uses the opaque inset role with a 10 px surface radius and no perimeter
outline. Composer model/thinking use readable dropdown labels, with real context
usage in the trailing action lane. Search, branch and task metadata are not filled
with preview example values when no current source exists.

The [style tuning entry table](ui-module-guidelines.md#style-tuning-entry-points)
maps each kind of change to its source file. The project
[Design Guides](../../../.agents/skills/gpui-kit-design-guides/references/design-guides.md)
and [Coding Guides](../../../.agents/skills/gpui-kit/references/coding-guides.md)
remain normative for new UI work.

## Pick the change's owner

| Intent | Change here | Example |
| --- | --- | --- |
| Change a shared visual role | `crates/ui-theme/src/lib.rs` | Control radius, form label typography, selector height |
| Change theme identity | `crates/ui-theme/src/palette.rs`, `apply.rs`, `preset.rs` | Palette or light/dark theme projection |
| Change all controls of one repeated kind | Its recipe in `crates/ui-component/src/` | Icon command density or settings selector surface |
| Change a feature's composition | Its feature view | Font-field columns, pane content, responsive breakpoint |
| Change how an action works | Its existing feature/state owner | Selection, persistence, menu commands, editor updates |

Choose by meaning rather than coincidentally equal values. A pane header and a
selector currently have equal heights, but use separate `PANE_HEADER_HEIGHT`
and `VALUE_CONTROL_HEIGHT` roles so they can evolve independently. Conversely,
the deliberate aliases in `shape` express shared geometry: changing their common
owner changes the whole family.

## Visual roles

Read active colors with `MaterialTokens::current(cx)` during rendering. These
roles project the active Kit theme; they are not a second palette to cache in a
view. `MaterialTokens` is a compatibility API name, not a Material visual target;
do not rename it across consumers. Theme changes use the existing application path.
Keep the eight persisted preset identities, primary/seed values and independent
status roles. The preview's temporary accent picker does not add persisted colors.

| Role | Use |
| --- | --- |
| `outer_canvas` | Window/workspace canvas |
| `surface` | Main content pane |
| `surface_container_low` | Sidebar; existing payload consumers remain staged |
| `surface_container` | Inset field/value surface |
| `surface_container_high` | Chrome and popup surface, not neutral selected fill |
| `question_surface` | Opaque user-message card fill with stronger separation from the transcript pane; independent of popup and inset surfaces |
| `MaterialTokens::raised(cx)` / `hover` | Neutral Dock/nested-choice selected fill / separate hover fill; navigation uses the accent selection roles |
| `on_surface` | Primary interface text |
| `on_surface_variant` | Supporting copy and metadata |
| `outline_variant` | Quiet boundaries |
| `outline`, `focus` | Stronger boundaries and focus treatment |
| `primary_container` / `on_primary_container` | Accent selection fill and foreground where emphasis is intended; not Dock selection |
| `error`, `warning`, `success` | Actual status, accompanied by a label or meaningful icon |

Do not select colors by their current appearance: a green-looking primary is
still an action/selection role, not a success signal. Keep raw palette values in
the theme definitions, and data/syntax colors with their data owner. Quiet light
and dark surfaces are opaque, with fine borders and distinct pane/sidebar/inset/
chrome/raised/hover roles. Accent and status containers are precomposited against
the pane; only modal scrims may remain transparent. Do not add glass, decorative
gradients or elevation. The one functional masking exception is the Dock close
control: on tab hover or close-button keyboard focus, a short transparent-to-raised
leading edge masks the trailing title, becoming fully opaque before the icon.
It does not blur content, reserve title width, change ellipsis layout or expand
the close hit target. The immutable Kit exceptions are listed below.

Use the existing scales by relationship:

| Scale | Available roles | Selection rule |
| --- | --- | --- |
| `spacing` | `XS`, `SM`, `MD`, `LG`, `XL`, `XXL` | Control parts, related controls, groups, panel insets, sections, major regions |
| `shape` | `CONTROL` / `ROW` 6; `INPUT` / `MESSAGE` 10; `WINDOW` / `DIALOG` 12; `SEGMENTED_CONTAINER` 8 / `SEGMENTED_ITEM` 5 | Use containment roles; legacy `PANEL` remains 8; `FULL` is only for circles/pills |
| `typography` | `LABEL_SMALL`, `LABEL_MEDIUM`, `FIELD_LABEL`, `BODY_SMALL`, `BODY_MEDIUM`, `TITLE_SMALL`, `TITLE_MEDIUM` | Supporting labels, field names, prose and headings; apply weight separately |
| `sizing` | `VALUE_CONTROL_HEIGHT`, `PANE_HEADER_HEIGHT`, settings/preview/content roles | Use a shared dimension only for the same product responsibility |
| `fonts` | Resolved UI, Terminal and File families | Retain inherited preferences and use the existing resolution path |

Icons are not a scale. `octarium-ui-theme::icons` owns one 24-unit outline family
at a 1.65 stroke with round caps and round joins, and installs it as the
application asset source so chrome, navigation, transcript, inspector and
overlays share it. Artwork comes from the two established sources already in
play, the Quiet preview drawings and the Lucide set the icon catalog ships, so
containers, margins and internal spacing are never a hand-drawn approximation.
Kit keeps owning icon names and behavior; the family only replaces artwork,
including the glyphs Kit composes internally. The Files tree keeps its Atom
Material file/folder artwork in `octarium-ui-files`; the family never overrides
file-type drawings. A Kit icon a UI crate starts rendering needs a drawing in the
family, and the UI architecture guard fails when it is missing.

The Rust definitions are the source of truth for values and aliases. A
`TypeToken` supplies `size` and `line_height`; choose the pair together for new
text. Existing consumers that only set size retain inherited line height during
this consolidation, to avoid changing their layout silently.

The current product scales include fixed `Pixels`; Quiet changes named shape
roles, not the font fallback, rem or zoom paths. New layout should use rem helpers
and semantic component sizes. Kit projects its default spacing scale rather than
storing application spacing overrides. A product-wide zoom migration must change
ownership and consumers together, with rendered verification.

## Component recipes

Recipes return stock Kit controls. They set repeated presentation while leaving
the original builder API available for IDs, enabled/selected state, labels,
layout and callbacks. Do not reproduce Kit focus, search or popup behavior in
an application styling abstraction.

| Recipe | Presentation owned here | Caller keeps |
| --- | --- | --- |
| `controls::{button,content_button}` | Product-owned radius for standard and content-shaped commands | Kit variants, sizes, content, eligibility and callbacks |
| `controls::{action,quiet_action}` | Small default/ghost commands for resource and list toolbars; standard icon/label composition | Content, eligibility, callbacks and an explicit xsmall choice in dense contexts |
| `controls::segmented_choice` | Compact natural-width neutral choice with shrinking under constraint; inset track remains with the parent | Labels, controlled selection, identity and callbacks |
| `controls::selection_tile` | Neutral preview/swatch surface, selected border and toggled semantics | Theme snapshot, content, dimensions, localized names and preference callbacks |
| `controls::icon_action` | Compact ghost Button, localized tooltip and accessible name | Icon, stable ID, disabled/selected state, callback and any local size override |
| `controls::compact_outline` | Compact outlined Button | Label, state and command |
| `input::{input,textarea}` | Quiet field silhouette; single-line editor gets the full inner height without duplicate vertical frame padding; dynamic background limitation below | Retained entities, drafts, validation, readonly/disabled state and embedded presentation |
| `search::PopupSearch` | Inset popup query field: INPUT radius, 2.5rem frame, half-rem outer inset, regular interface text, smaller search glyph, theme-aware focused border and clear action | Retained field entity, query subscription/filter policy, stock Command/List results and close/commit behavior |
| `overlay::{tooltip,tooltip_element,hover_card,popover,framed_popover}` | Shared overlay radius; model uses framed themed hairline/no shadow, raw popup stays unframed | Content, trigger, open state, focus and dismissal |
| `menu::{popup_menu,DropdownMenu,ContextMenuExt}` | Bounded, scrollable menu defaults on construction/opening | Items, shortcuts, eligibility, callbacks and anchors |
| `selector::select` | Full-width Select, shared frame/inset/radius and semantic colors | Retained `SelectState`, accessible name, choices, selection and commit |
| `settings::value_select` | Settings Select surface and focused/open border without an outer ring | Everything above, plus parent width and responsive placement |
| `dialog::{surface,confirmation,actions}` | Dialog surface chrome and trailing decision actions | Modal state, command eligibility, wrapping/alignment, callbacks, focus trapping and dismissal |
| `pane_tabs::{themed_dock_tab,dock_tabs}` | Production Dock recipe with exact neutral raised selection, separate hover and on-surface text; original `dock_tab` stays compatible | Tab identity, visible positions, activation, scroll, drag/drop and close policy |
| `pane_tabs::{dock_close_button,dock_close_overlay}` | Stock close button with a local raised title mask and short leading fade, hidden at rest and revealed on tab hover or descendant keyboard focus, without reflow | Exact close identity, admission, localized name and callback |
| `pane_tabs::{pane_header,pane_tabs,pane_tab,pane_tab_icon}` | Registered sidebar presentation, currently without production callers | Tab identity, selection, activation, scroll and panel policy |

Workspace search and model selection compose `search::PopupSearch` with stock
Command/List results. Kit 0.7 exposes no input presentation slot in those result
widgets, so their built-in fields are disabled. The shared input uses the
existing Input recipe; query changes go through feature-owned subscriptions.
Its public focus-handle bridge dispatches stock navigation/confirm actions to
the rendered result widget, preserving filtering and selection ownership.
Escape emits a host-owned cancel event, including loading/error states without
mounted results. IME candidate input is never forwarded. This composition adds no dependency
patch, private field access or new global keybindings. The model popup width is
24rem, clamped to the viewport, rather than a fixed 280px at every interface zoom.

For example, a settings field builds its retained state through the existing
`Selector::sync` owner and then supplies presentation:

```rust
use octarium_component::settings::value_select;

// `state` is the retained Entity<SelectState<_>> returned by Selector::sync.
// `label` is the current localized accessible name.
let control = value_select("font-ui", &state, label, cx);
```

To change all settings selectors' fill or focus treatment, edit
`settings::value_select`. To change the common selector frame or inset, edit
`selector::select` and its theme roles. To change only a font field's width,
edit the field's parent in `ui-settings`; it owns that layout.

The Shell imports the same `controls::icon_action` recipe as feature consumers.
Changing that recipe therefore updates the shared icon command treatment rather
than requiring a second Shell implementation. Production Dock creation controls
use small, compact `quiet_action`, retaining their original insertion targets
and callbacks. Their menus use readable command content and fixed `Agent` /
`Terminal` names in every locale. The group overflow contains creation, Subagents
and zoom commands plus feature commands that opt into this surface; session
rename and close remain tab-context commands, with close also available on each
tab. Other features retain their existing overflow commands (such as agent-detail
Refresh/Copy).

Shell panes and production Dock frames now fill their resizable slots without
outer card gutters; fine boundaries separate regions. The drawer choice uses an
inset track with `SEGMENTED_CONTAINER` (8) / `SEGMENTED_ITEM` (5), neutral raised
selection and stock small Buttons. Composer owns an opaque `surface_container`
frame with `shape::INPUT` (10), an opaque `outline_variant` hairline and no clipping
or shadow; its local initial textarea minimum is 4.5 rem, with the existing 240 px
cap. Shared reading geometry and Medium editor metrics are unchanged. See
[workspace appearance](ui-module-guidelines.md#workspace-dock-appearance) and the
[composer contract](../sessions/session-composer-transitions-contract.md#public-composer-input-and-card-container)
for behavior and geometry constraints. Legacy `PANEL`, `APPEARANCE_PANEL` and
`TEXTAREA_HEIGHT` tokens remain for other consumers; these adoptions do not remove
them globally.

## Required common-control entry points

All production features, including Framework and Message, construct common
controls through `octarium-component`. Kit control types remain valid in public
signatures and trait implementations; their raw constructors stay in the shared
component package. Use the app's menu attachment traits, not Kit's traits:

```rust
use octarium_component::{controls::button, input::input};
use octarium_component::menu::DropdownMenu as _;

let field = input(&state).aria_label(label);
let commands = button("commands")
    .label("Commands")
    .dropdown_menu(|menu, _, _| menu.menu("Refresh", Box::new(Refresh)))
    .anchor(gpui_kit::Anchor::TopRight);
```

The example assumes a retained input `state`, a localized `label` and an existing
`Refresh` Action. The shared layer does not create those values or their owners.
`MenuTrigger` adapts Kit's private dropdown return type and preserves its public
anchor and open-change builders without retaining another open state.

The `production_common_controls_use_shared_recipes` architecture test rejects
direct constructors, common constructor aliases and stock menu attachment imports.
Only the five primitive owner modules (`controls`, `input`, `overlay`, `menu`, `pane_tabs`)
may construct these stock controls; other shared compositions use the same recipes.
Test fixtures may construct stock controls for comparison. A field's explicit
`appearance(false)` remains available for embedded search and composer
compositions; it does not create a second editable state. The session rename form
uses the standard large Input with an inset fill, shared INPUT radius and Kit's
focus treatment instead of a local frame. Its width and form typography follow
the interface rem. Single-line inputs use zero vertical frame padding because
Kit already centers their text; Kit's Medium padding otherwise leaves a clipped
editor viewport at Octarium's base rem. Textarea/composer metrics remain unchanged.
A chained `Input::h(...)` controls multiline height only in Kit 0.7; use a stock
size tier for ordinary single-line fields rather than a misleading height call.

Constructor adoption alone does not establish appearance adoption. Resource
Import/Reload previously called `button` and then reapplied a page-local custom
variant, fixed height and hand-built icon/text row. They now use `action` with
stock `icon`/`label`; Files search and child-toolbar quiet commands use
`quiet_action`. Appearance modes and preset swatches use `selection_tile`.
Ordinary commands must not reintroduce a generic local button skin. The guard
also checks `ButtonCustomVariant` construction, with explicit owner-file
exceptions for composer choice triggers, placement controls and tree-owned rows.
Those exceptions remain subject to review; arbitrary builder style overrides
are not comprehensively type-checked by this source guard.

Menu minimum/maximum widths and height cap are defined in `ui-component/menu.rs`.
They resolve relative to the window rem and clamp to the current viewport when
the menu is built. Long menus scroll. Caller builders run after defaults and may
refine them for an actual product need. A nested stock submenu builder must apply
`menu::menu` to its supplied menu as well. The current production menus are flat.

### Kit 0.7 boundaries

- PopupMenu exposes dimensions, scrolling and item builders, but no public
  per-menu surface or standard-row styling API. Dock creation/layout menus use
  `menu::{command_menu,command_item}` with Kit's custom ElementItem slot: 1rem
  labels/icons, 2.5rem minimum rows and a viewport-clamped 15rem minimum surface.
  Shortcut hints come from the shared catalog. Kit still owns row selection,
  hover, activation and dismissal; the app does not copy menu behavior. Custom
  content supplies its own accessible name because Kit 0.7 does not project
  ElementItem labels onto the outer MenuItem. Other menus keep stock density.
- PopupMenu and Select internally apply `popover_shadow`; their public APIs do
  not expose a removal seam. The theme disables configurable shadows, but does
  not eliminate these internal shadows.
- No-context `overlay::popover` and `hover_card` retain Kit's combined ring/shadow;
  clearing shadows alone would delete the only edge. The model popup adopts
  `framed_popover(id, cx)` with explicit `theme.border` and no shadow. Thinking's
  raw `popover().appearance(false)` receives no extra border.
- Button's implicit tooltip construction is internal. Explicit tooltips use
  `overlay`; the implicit tooltip still follows Kit's own geometry and styling.
  Do not claim that explicit recipe changes also restyle every implicit tooltip.
- Stock Dialog animation has no public disabling seam. Keep it, Kit's overlay
  behavior and the pinned 0.7 dependency; do not patch/upgrade or reproduce
  behavior merely to eliminate these visual exceptions.
- `input(state) -> Input` and `textarea(state) -> Textarea` retain their no-`cx`
  API and `appearance(false)` escape hatch. Quiet field geometry can be applied
  without changing it, but the background may not dynamically follow the inset
  token. Do not describe that background adoption as complete.
- Menu bounds are snapshots at construction. Reopening resolves current rem and
  viewport values; changing zoom/viewport while an existing menu stays open is
  not claimed as live remeasurement support.
- Testing exposed an inherited keyboard defect: with no selection, Down can
  select a disabled first item, and Enter can invoke its handler; wrap-around has
  the same risk. The shared presentation layer does not fix Kit's navigation.
  Menu disabled styling is not command authorization: feature handlers and
  services retain eligibility checks. The component acceptance test verifies
  disabled pointer suppression and activation of an explicitly selected enabled
  row; it does not claim disabled-keyboard navigation is correct.

`dialog::confirmation` is a presentation composition, not a replacement for a
Kit Dialog's modal behavior. Its existing feature owner must keep focus,
keyboard handling and settlement; new modal workflows should use the standard
Kit overlay and apply shared surface presentation where appropriate.

Keep distinct compositions distinct. Dock tabs retain the workspace renderer's
density, drag/drop and toolbar contract. Composer Model/Thinking retain their
provider-aware menus. Theme swatches, segmented controls and action menus do not
become Selects just to share a silhouette.

## States and boundaries

- Use a Button for commands, a native navigation control for navigation and a
  Link for an external URL. Choose primary only for a decision area's default
  commit; quiet commands normally use default, outline or ghost treatments.
- Retain stock hover, pressed, disabled and keyboard behavior. Selected state
  persists through an item's own fill/foreground, without a leading accent bar.
- A settings selector intentionally omits the outer ring but retains its stock
  focused/open border. Do not remove the remaining focus indication.
- Features keep stable IDs, focus handles and overlay lifetime. Escape dismisses
  the topmost surface and restores focus through the existing component owner.
- A parent owns inter-component gaps; a recipe owns its internal padding. The
  scroll owner stays at its region's edge, with content padding inside it.
- A child painting a surface boundary needs the matching radius itself. A
  rounded parent does not automatically clip child backgrounds in GPUI.

## Production inventory and performance

The [component inventory](ui-component-inventory.md) distinguishes production
callers, shared implementation, self-construction and implicit slots. Definitions
alone do not establish adoption. Files' compact language Select stays with its
feature delegate; the shared Select style has four production call sites.

Short pure presentation functions use `#[inline]` hints. Dock renderers pass
their existing `MaterialTokens` snapshot into `dock_tab` rather than resolving
it again for each tab. State synchronization, retained entities and async work
keep their original owners. This does not establish measured speedup.
Macros remain an option for repeated compile-time declarations, not a reason
to duplicate render trees or assume faster execution. See the inventory's
performance section for the Rust reference and verification boundaries.

## Verify a style change

Run the scoped commands from [README](../../../README.md) and the adopter checks
in [UI component foundations](ui-component-foundations-contract.md#6-required-tests-and-assertion-points).
Exercise actual controls and their outcomes rather than adding tests that only
repeat token constants. Shared recipes need their component and real consumer
regressions; theme/frame changes also need the affected layout consumers.

Run the Design Guides' accessibility and design-review checklists. Theme/recipe
tests and browser preview checks are not whole-product or native acceptance.
In a real window, inspect light/dark themes, narrow/wide panes, longer localized labels,
keyboard focus, open/closed/disabled states and larger text. Compare intended
alignment edges and gaps through resolved bounds. Virtual-window tests establish
their asserted behavior and geometry; native appearance and display scaling
require separate evidence.
