# ui-theme — shared Modern design values and NSH adapter

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-theme` owns product design values and the shared NSH style adapter.
Neutral colour/geometry/font/icon data stay separate from the adapter;
`design::weight` uses NSH's `FontWeight(pub u16)` to preserve 550/650 exactly.
Dependencies are `octarium-domain`, `nsh-core` and `nsh-base`; this crate owns no
business state, serialization, renderer callback or window.
`occlusion` owns bounded per-window overlay leases and optional regional coverage
notifications, not native runtime or input. Focus-only leases do not cover pixels;
measured menus and other regions are distinct from full-window modal coverage.
`native::{Presentation, ClipScope}` are optional backend presentation hooks: the
GPUI client installs measured slots/clips while the default host keeps its
original native layout. Hooks do not introduce a new retained body owner.
Application state, persisted appearance choices and business policy live elsewhere.

[design.rs](src/design.rs) is the single Modern palette/metric owner, including
`FeedbackLevel` (error/warning/info) and its semantic icon/colour mapping. Sources
author severity; notification delivery and business policy stay outside this crate:
[style.rs](src/style.rs) is its one NSH adapter (tokens, `ModernStyled`, and recipes
shared by more than one feature view), without adding another token table. Page
layout composition and window material stay with the client shell; shared page
geometry values stay in `design.rs`. [quiet.rs](src/quiet.rs) keeps the Quiet
*projection* values (both 27-role hex tables and the raised/hover fills) that used
to sit inside the framework
projection; the user-selectable presets and their accent values are client
settings and live in `octarium_domain::settings::appearance`
(`ThemePreset::palette()`). [fonts.rs](src/fonts.rs) keeps the
measured macOS reading-family rule, and [icons.rs](src/icons.rs) keeps the product
icon family as name → SVG bytes with its grid assertions. The tool `wrench`
uses [Lucide's original artwork](https://github.com/lucide-icons/lucide/blob/main/icons/wrench.svg),
adapted only to the shared 1.65 stroke; the terminal artwork is unchanged.

Spacing, sizing, radii and type are logical-pixel and root-rem numbers in
[lib.rs](src/lib.rs). Type roles that scale with the interface rem expose
`*_rem` names so the unit is never guessed.

Read here for shared colour roles, Quiet projection roles, spacing, shape, type,
sizes, the reading-family substitution or the icon family.

- [Manifest](Cargo.toml)
- [Product design contract](../../DESIGN.md)
- [Shared UI style system](../../docs/spec/ui/ui-style-system.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [design.rs](src/design.rs) | Shared opaque Modern colour roles, spacing, shape, type metrics, dimensions and breakpoints; `weight` uses NSH `FontWeight` | [Modern design contract](../../docs/plans/11-06-nsh-ui-migration/design.md) |
| [quiet.rs](src/quiet.rs) | Toolkit-independent Quiet projection values: light/dark 27-role tables and raised/hover fills (presets live in `octarium-domain`) | [GPUI removal feasibility](../../docs/plans/11-06-nsh-ui-migration/research/gpui-removal-feasibility.md) |
| [fonts.rs](src/fonts.rs) | The macOS virtual-system-family substitution reading text must use; preferences and per-target resolution stay in `octarium-domain` | [Preference persistence boundary](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [icons.rs](src/icons.rs) | Product icon family: 24-unit grid, 1.65 stroke, name → embedded SVG, path lookup | [Icon provenance](../../docs/previews/README.md) |
| [style.rs](src/style.rs) | The NSH adapter: tokens, `ModernStyled`, and the shared recipes — `action`/`row`, `icon(name)` (the family drawing as an NSH vector `svg` in the current text color, `dimension::ICON`), `icon_action(name)` (C03 square icon command: transparent rest, hover/pressed/selected fills, focus ring, disabled opacity) and `label_action(name)` (icon + label command for sidebar footers and segments). Unknown icon names draw nothing; the UI architecture guard fails on a literal name without a drawing | [Controls contract](../../docs/spec/ui/ui-controls-contract.md) |
| [lib.rs](src/lib.rs) | Facade over the four modules above: `design` (the single table of colours, spacing, shape, dimensions, breakpoints and type roles), `fonts`, `icons` and `style` | [Style tuning owners](../../docs/spec/ui/ui-style-system.md#style-tuning-entry-points) |

## Boundaries

- Design values are data; nothing here loads or persists preferences.
  `style::install_preset(Memo<ThemePreset>)` projects the shell-supplied choice
  through owner-scoped `RoleColor` bindings and surface-wide NSH tokens.
  `style::color`/`tint` remain semantic setters (including closure setters), not
  snapshots; palette switches repaint existing nodes without remounting editors.
  Accent, hover, selection, selection border, focus and on-accent use the domain
  palette; neutral/status roles retain the Modern design table. Uninstalled
  previews retain the default Modern palette.
- Deleting the GPUI renderer removed this crate's `apply`/`palette`/`preset`
  projection, `MaterialTokens` role view, the icon asset source and the font
  global. The numbers and hex values they projected are still here; the NSH
  accent adapter is independent of that deleted framework projection.
- Quiet geometry was deliberately not copied into a second numeric owner: Modern
  owns geometry in `design.rs`, and mirroring it would drift, not preserve.

## Modern foundation API (waves 3–5)

The visual source of truth is [modern.html](../../docs/previews/modern.html).
`design::dimension::{navigation_width, inspector_width, pane_inset}(f32) -> f32`
implements its inclusive `<=1250` override and wide-window clamps at the default
15-point root. The exact CSS maxima are 262.5/315/28.5 points (the hierarchy table
rounds the first/last to 262/28). Non-positive and NaN widths use dense values;
positive infinity saturates at the maxima. `READING=780`; `READING_MAX` is a
non-deprecated compatibility alias so existing `-D warnings` consumers compile.
The old 600/900/1200 breakpoints remain available until shell integration opts
into `COMPACT=560`, `SINGLE_PANE=800`, `INSPECTOR_OVERLAY=1080`, `DENSE=1250`.

- `ModernStyled::{modern_card, modern_overlay_card}(self) -> Self`: outer surface
  card with clipping, or an opaque inset overlay; do not nest card skins.
- `ModernStyled::modern_value_field(self) -> Self`: Settings value-field frame
  for native Select triggers and retained family-name inputs. Uses semantic
  Chrome/Border/Body roles and shared control metrics; editable search fields use
  the stronger InputBorder role. The host still owns focus, selection, disabled
  state and input behavior.
- `settings_select() -> nsh_base::SelectElement`: bounded Settings selector and
  popup geometry with edge-safe end alignment, quiet option focus, and a reserved
  checkmark slot for the selected option. Features supply the
  live catalog, controlled value, accessible name, search and selection callbacks.
- `tab()`, `tab_close()`, `send_action()`, `stop_action()` return native
  `nsh_base::ButtonElement`; `segmented_option(icon: &str)` does too.
- `disclosure_action(name: &str) -> View` keeps one real button-role, focusable
  host so callers can publish expanded state (the stock Button's state is
  selected-only). Caller-owned name, disabled state, press and focus refs remain
  on that host. `icon_action` is unchanged. `agent_row()` and `settings_nav()`
  supply the preview's quiet row states without local feature colors.
- `StatusDot::{Running, Idle, Danger}` and `status_dot(StatusDot) -> View` are
  decoration; pair them with text/an icon/an accessible name, never color alone.
- `sidebar_heading_text(text: impl Into<SharedString>) -> impl IntoElement` and
  `kbd(text: impl Into<SharedString>) -> impl IntoElement` consume caller-owned,
  already localized copy or an actually bound shortcut. They create no strings.
- `design::{typography, weight, dimension}` also expose named tab/sidebar/brand,
  message/reading, composer, inspector, file, subagent and settings metrics,
  so page owners need no local CSS values. Settings padding has normal/dense/
  compact roles; layout decisions and retained content identity stay with callers.
  `ColorRole` includes `SuccessSurface`, `DangerSurface`, `Overlay`, `WindowEdge`;
  warning has no separate surface in the preview and none is invented here.
- Existing `icon`, `icon_action`, `label_action`, `empty_state`, `row`, `action`
  signatures are unchanged. Legacy `View` recipes supply state
  skins, not button semantics; prefer the native button recipes for new targets.

Every native button recipe has hover/pressed/focus/disabled states, and tab/
segment recipes add selected. Their selected+hover combination resolves to the
Raised surface even though the native hover rank exceeds selected; idle segment
hover remains transparent. Send hover uses the derived `AccentHover` color,
not native brightness above one (which the backend ignores). Close/segment
radii and icon sizes are 3.75/11.25 and 5.625/15pt. Headless resolved-state tests
exercise hover, selection, focus and the single disclosure accessibility host. Button focus is a 2-point outline, not a layout-changing
border; stop reserves its transparent border at rest. Menu rows use the shared
`picker_option()` recipe: a contained raised fill for keyboard focus, a quiet
checked fill with strong text and a trailing check. They never draw an outward
focus outline that the menu's scrolling viewport could clip. Callers own localized
accessible names, state, stable keys, commands and editor/terminal custody.
Close targets are siblings of tab targets, never nested buttons. Theme code
mounts no models, invokes no commands and replays no operation.

Scoped verification: `cargo ck -p octarium-ui-theme`,
`cargo ckt -p octarium-ui-theme`,
`cargo clippy -p octarium-ui-theme --all-targets -- -D warnings`,
`cargo nextest run -p octarium-ui-theme --lib`,
`cargo fmt -p octarium-ui-theme -- --check` and downstream
`cargo ck -p octarium-client`. These are source/test evidence, not live native
or visual acceptance.

`dimension::TRANSCRIPT_MEDIA_TILE` is the sent-user-media square preview budget
(64pt), distinct from the pending composer tray token. Message views own wrapping;
the token never owns source identity, decoding, modal state or draft authority.
