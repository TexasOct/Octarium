# UI style system

[UI contracts](README.md) · [Spec index](../README.md)

MiniPi's current style definitions have two shared owners:
`minipi-ui-theme` defines visual roles and `minipi-component` composes those roles
into controls. Feature crates compose the controls and own their state and
commands. Use these existing owners when changing appearance.

This guide describes the implemented system. The
[style tuning entry table](ui-module-guidelines.md#style-tuning-entry-points)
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
view. Theme changes go through the existing theme application path.

| Role | Use |
| --- | --- |
| `outer_canvas` | Window/workspace canvas |
| `surface` | Main content surface |
| `surface_container_low` | Sidebar and subdued control/payload surfaces |
| `surface_container` | Neutral settings value controls |
| `surface_container_high` | Raised cards, popovers and message surfaces where the existing composition calls for them |
| `on_surface` | Primary interface text |
| `on_surface_variant` | Supporting copy and metadata |
| `outline_variant` | Quiet boundaries |
| `outline`, `focus` | Stronger boundaries and focus treatment |
| `primary_container` / `on_primary_container` | Selected-item fill and its foreground |
| `error`, `warning`, `success` | Actual status, accompanied by a label or meaningful icon |

Do not select colors by their current appearance: a green-looking primary is
still an action/selection role, not a success signal. Keep raw palette values in
the theme definitions, and data/syntax colors with their data owner.

Use the existing scales by relationship:

| Scale | Available roles | Selection rule |
| --- | --- | --- |
| `spacing` | `XS`, `SM`, `MD`, `LG`, `XL`, `XXL` | Control parts, related controls, groups, panel insets, sections, major regions |
| `shape` | `BADGE`, `ROW`, `CONTROL`, `SURFACE`, `PREVIEW_TILE`, `PANEL`, `OVERLAY`, `APPEARANCE_PANEL`, `MAJOR_SURFACE`, `FULL` | Name the surface's purpose; reserve `FULL` for intentional circles/pills |
| `typography` | `LABEL_SMALL`, `LABEL_MEDIUM`, `FIELD_LABEL`, `BODY_SMALL`, `BODY_MEDIUM`, `TITLE_SMALL`, `TITLE_MEDIUM` | Supporting labels, field names, prose and headings; apply weight separately |
| `sizing` | `VALUE_CONTROL_HEIGHT`, `PANE_HEADER_HEIGHT`, settings/preview/content roles | Use a shared dimension only for the same product responsibility |
| `fonts` | Resolved UI, Terminal and File families | Retain inherited preferences and use the existing resolution path |

The Rust definitions are the source of truth for values and aliases. A
`TypeToken` supplies `size` and `line_height`; choose the pair together for new
text. Existing consumers that only set size retain inherited line height during
this consolidation, to avoid changing their layout silently.

The current product scales are fixed `Pixels`; this consolidation preserves
their geometry. New layout should use rem helpers and semantic component sizes.
Do not assume that applying custom spacing to the Kit global theme stores it:
Kit projects its default spacing scale. A future product-wide zoom migration
must change token ownership and consumers together, with rendered verification.

## Component recipes

Recipes return stock Kit controls. They set repeated presentation while leaving
the original builder API available for IDs, enabled/selected state, labels,
layout and callbacks. Do not reproduce Kit focus, search or popup behavior in
an application styling abstraction.

| Recipe | Presentation owned here | Caller keeps |
| --- | --- | --- |
| `controls::{button,content_button}` | Product-owned radius for standard and content-shaped commands | Kit variants, sizes, content, eligibility and callbacks |
| `controls::{action,quiet_action}` | Small default/ghost commands for resource and list toolbars; standard icon/label composition | Content, eligibility, callbacks and an explicit xsmall choice in dense contexts |
| `controls::selection_tile` | Neutral preview/swatch surface, selected border and toggled semantics | Theme snapshot, content, dimensions, localized names and preference callbacks |
| `controls::icon_action` | Compact ghost Button, localized tooltip and accessible name | Icon, stable ID, disabled/selected state, callback and any local size override |
| `controls::compact_outline` | Compact outlined Button | Label, state and command |
| `input::{input,textarea}` | Shared field silhouette and stock themed field states | Retained entities, drafts, validation, readonly/disabled state and embedded presentation |
| `overlay::{tooltip,tooltip_element,hover_card,popover}` | Shared overlay radius and stock themed surfaces | Content, trigger, open state, focus and dismissal |
| `menu::{popup_menu,DropdownMenu,ContextMenuExt}` | Bounded, scrollable menu defaults on construction/opening | Items, shortcuts, eligibility, callbacks and anchors |
| `selector::select` | Full-width Select, shared frame/inset/radius and semantic colors | Retained `SelectState`, accessible name, choices, selection and commit |
| `settings::value_select` | Settings Select surface and focused/open border without an outer ring | Everything above, plus parent width and responsive placement |
| `dialog::{surface,confirmation,actions}` | Dialog surface chrome and trailing decision actions | Modal state, command eligibility, wrapping/alignment, callbacks, focus trapping and dismissal |
| `pane_tabs::{dock_tab,dock_tabs}` | Adopted Dock tab geometry, typography, selection and hover | Tab identity, visible positions, activation, scroll, drag/drop and close policy |
| `pane_tabs::{pane_header,pane_tabs,pane_tab,pane_tab_icon}` | Registered sidebar presentation, currently without production callers | Tab identity, selection, activation, scroll and panel policy |

For example, a settings field builds its retained state through the existing
`Selector::sync` owner and then supplies presentation:

```rust
use minipi_component::settings::value_select;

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
than requiring a second Shell implementation.

## Required common-control entry points

All production features, including Framework and Message, construct common
controls through `minipi-component`. Kit control types remain valid in public
signatures and trait implementations; their raw constructors stay in the shared
component package. Use the app's menu attachment traits, not Kit's traits:

```rust
use minipi_component::{controls::button, input::input};
use minipi_component::menu::DropdownMenu as _;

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
`appearance(false)` remains available for established search, rename and composer
compositions; it does not create a second editable state.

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
  per-menu surface/row styling API. Its surface and rows consume the shared Kit
  theme. The app retains that implementation rather than copying menu behavior.
- Button's text-tooltip builder is internal. Implicit Button tooltips retain
  Kit's themed tooltip; explicit text/rich tooltips enter through `overlay`.
  Both use the same themed popup surface and the current MiniPi overlay radius.
  Changing their common appearance requires coordinated theme and recipe changes.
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

Run the Design Guides' accessibility and design-review checklists. In a real
window, inspect light/dark themes, narrow/wide panes, longer localized labels,
keyboard focus, open/closed/disabled states and larger text. Compare intended
alignment edges and gaps through resolved bounds. Virtual-window tests establish
their asserted behavior and geometry; native appearance and display scaling
require separate evidence.
