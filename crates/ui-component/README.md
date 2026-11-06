# ui-component — shared widgets

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

The Cargo package is **`octarium-component`**, despite its `ui-component` directory.
It provides shared presentation and interaction recipes; features supply retained
state, authoritative values, localized labels and command callbacks.

Read here when an icon action, pane tab, confirmation, settings selector or
locale-selection interaction must change consistently across consumers.

- [Manifest](Cargo.toml)
- [Facade and module declarations](src/lib.rs)
- [Foundations/adoption contract](../../docs/spec/ui/ui-component-foundations-contract.md)
- [Shared style ownership](../../docs/spec/ui/ui-style-system.md)
- [Production inventory and extraction](../../docs/spec/ui/ui-component-inventory.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [clipboard.rs](src/clipboard.rs) | Original-source Copy controls with independent one-second Check feedback and repeat-activation reset | [Markdown/Copy contract](../../docs/spec/ui/markdown-rendering-contract.md) |
| [selection/pane.rs](src/selection/pane.rs) | Window-local reading-pane selection isolation, preserving stock modal scopes and first-press activation | [Markdown/Copy contract](../../docs/spec/ui/markdown-rendering-contract.md) |
| [controls.rs](src/controls.rs) | Base buttons, default/quiet toolbar actions, title-bar context triggers, selection tiles, compact outline and accessible icon actions | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [search.rs](src/search.rs) | Retained inset popup search field shared by workspace search and model selection; forwards input actions to stock results | [Search composition](../../docs/spec/ui/ui-style-system.md#component-recipes) |
| [picker.rs](src/picker.rs) | Retained searchable/plain picker with grouped choices, separate inline detail and hover-only tooltips, checked/disabled rows, trigger focus wrapper, loading/error footer slot and open/confirm callbacks; blank supporting text is omitted, and catalog/command admission stay with the feature | [Style system](../../docs/spec/ui/ui-style-system.md), [component foundations](../../docs/spec/ui/ui-component-foundations-contract.md) |
| [input.rs](src/input.rs) | Compatibility facade over the shared `octarium-ui-composer` recipes; callers keep their own state | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [overlay.rs](src/overlay.rs) | Tooltip, HoverCard and Popover surface entry points | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [menu.rs](src/menu.rs) | Bounded menu defaults and stateless dropdown/context adapters | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [pane_tabs.rs](src/pane_tabs.rs) | Adopted Dock tab/strip presentation; sidebar recipes remain registered without production consumers | [Inventory](../../docs/spec/ui/ui-component-inventory.md) |
| [activity.rs](src/activity.rs) | Accessible activity dot, tooltip and reduced-motion-aware synchronized pulse for session and terminal-agent Dock titles; feature owners retain status interpretation | [Session tab status](../../docs/spec/sessions/session-stream-controls-contract.md#session-status-in-dock-tabs) |
| [selector.rs](src/selector.rs) | Retained choices, query-preserving synchronization, shared Select appearance and input-dismiss routing | [Selector ownership/adoption](../../docs/spec/ui/ui-component-foundations-contract.md) |
| [selection.rs](src/selection.rs) | Window-local Root plugin and painted probes protecting locale selection gestures | [Locale/select controls](../../docs/spec/ui/ui-component-foundations-contract.md) |
| [settings.rs](src/settings.rs) | Compatibility settings-action export/initialization and neutral form-selector recipe | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [shortcuts.rs](src/shortcuts.rs), [actions](src/shortcuts/actions.rs) | Single application shortcut catalog: action identities, platform keys, contexts, hints and idempotent registration | [Shortcut ownership](../../docs/spec/ui/ui-module-guidelines.md#application-shortcuts) |
| [dialog.rs](src/dialog.rs) | Shared dialog surfaces, trailing action rows and confirmation presentation | [Root/window callbacks](../../docs/spec/ui/ui-module-guidelines.md) |

The facade exposes these modules directly. `test_support` is private and compiled
only for tests. Session-specific image, extension and draft bindings mentioned
in the foundations contract remain with the session owner.

## Follow a change

For a shared visual role, continue to [ui-theme](../ui-theme/README.md); for repeated
control presentation, stay in the matching recipe above. Follow
[DESIGN.md](../../DESIGN.md), the [GPUI implementation skill](../../.agents/skills/gpui-kit/SKILL.md)
and [design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md)
when implementing or reviewing UI changes.

For command eligibility or persistence, follow the real consumer into
[settings](../ui-settings/README.md), [Files](../ui-files/README.md),
[Subagents](../ui-subagents/README.md) or
[sessions](../ui-sessions/README.md). Selector synchronization is not a
feature command; pane recipes do not become Dock layout owners.

## Shortcut management

`shortcuts::init(cx)` installs all Octarium-owned bindings once per App. Native
bootstrap calls it through `octarium_ui_app::init` before windows/native menus;
embedded feature hosts may call it safely too. Edit `shortcuts.rs::DEFINITIONS`
for keys/platform variants/contexts and use `Shortcut::hint()` for UI hints.
Actions are declared in `shortcuts/actions.rs`; their former Settings, Workspace
and Files paths remain exact re-exports, preserving registered action names.

The catalog includes Settings, workspace search, Agent (Cmd/Ctrl+N), Terminal
(Cmd/Ctrl+Shift+T), Subagents (Cmd/Ctrl+Shift+A), file save, retained-text
SelectAll, and terminal Copy/Paste. Views keep their own `.on_action` handlers,
focus/IME guards, availability and side effects. Terminal clipboard actions are
contextual; bare Ctrl+C/V still reach the shell. Declared global commands also
bypass the terminal's raw byte encoder. Kit's editing, list/menu keys,
composer completion/navigation and terminal byte encoding remain widget/protocol
semantics, not duplicated global commands. No user-keymap persistence/settings
page is introduced by this consolidation.

`ui-framework/tests/ui_architecture.rs` rejects production `bind_keys` and
`KeyBinding` declarations outside the shortcuts owner. Test-only fixture bindings
are excluded. It also rejects `#[path]` module registration outside
`#[cfg(test)]`, so a module's name must equal its file name. New application
commands go here rather than feature `init`s.

## Quiet recipe adoption

Shared command/toolbar/icon controls keep Kit variants and a 6 px silhouette;
Input/Textarea and Select triggers use `shape::INPUT` (10 px), dialog surfaces
use `shape::DIALOG` (12 px), and the registered pane tabs use the nested 8/5 px
container/item tokens. Ordinary updated geometry uses rem helpers or Kit sizes.
Select triggers share the neutral inset fill; the existing no-context Input
entry point keeps Kit's dynamic background and `appearance(false)` behavior.
Single-line fields remove Kit's size-dependent vertical frame padding: the
retained editor centers the line in the full inner height, preventing its
horizontal-overflow mask from cropping CJK glyphs at the product's base rem.
Textarea/composer padding and font inheritance are unchanged.
Explicit tooltip, `framed_popover(id, cx)` and shared dialog recipes remove
controllable shadows. The model popup uses the framed recipe's `theme.border`
hairline; thinking keeps `popover().appearance(false)` without an added frame.
No-context Popover/HoverCard factories retain Kit's ring/shadow: removing it
would also delete their only edge. Kit's private menu/Select shadows, implicit
Button tooltips and Dialog animation shadow remain limitations, not native acceptance.

Framework and Workspace consume `themed_dock_tab`/`dock_tabs`, with exact
`MaterialTokens::raised(cx)` selection, persistent selected hover and no disabled
hover feedback. The original `dock_tab(..., &MaterialTokens)` remains compatible
with its neutral inset snapshot. Both title adapters compose `dock_close_overlay`
around the stock `dock_close_button`: the local raised backing masks trailing
text with a short leading fade on tab hover or keyboard focus. It occupies no
layout width, leaves ellipsis unchanged at rest and preserves the close hit target.
The unused pane recipe is not production adoption. Menus retain their stock
themed surfaces, viewport bounds and behavior. Dock menus opt into
`menu::{command_menu,command_item}` for larger text/icons and rows through Kit's
custom item slot; hints use the shortcut catalog. Creation names are fixed
`Agent` / `Terminal`, without locale keys. Custom item names live on their
content; Kit 0.7 does not put them on the outer MenuItem.

The workspace palette and composer model popup use `search::PopupSearch`:
half-rem outer inset, a 2.5rem input frame, INPUT radius, opaque inset fill,
quiet border/focused ring color, smaller search glyph and regular-weight text.
The retained field uses the shared Input recipe, emits query changes and
forwards Up/Down/Enter to the stock Command/List result focus handle. Escape
emits a host-owned cancel event even while results are loading/unmounted.
IME candidate commands stay with the editor. Kit 0.7's built-in list/command
query input has no style seam, so those internal fields are disabled rather
than patched or duplicated visually. Feature owners retain filtering, resource
commands and dismissal; no global key bindings are added.

## Tests and scoped checks

- [Shortcut tests](src/shortcuts/tests.rs) verify both platform catalogs,
  action names, duplicate registration/conflicts, matching and actual scoped
  keyboard dispatch. Feature suites verify save, search and terminal effects.
- [Control tests](src/controls/tests.rs) exercise
  pointer/keyboard activation, disabled behavior and accessible names.
- [Pane-tab tests](src/pane_tabs/tests.rs) exercise
  stock selection, activation and collection accessibility.
- [Activity-dot tests](src/activity/tests.rs) cover accessible labels and
  synchronized pulse scheduling, including reduced motion and steady states.
  Session and terminal-agent features supply localized labels, semantic colors
  and pulse policy; this helper does not interpret runtime or conversation state.
- [Popup search tests](src/search/tests.rs) cover inset geometry, clear/input,
  complete CJK line containment, theme/zoom and keyboard/IME forwarding.
- [Input tests](src/input/tests.rs) cover independent retained drafts, readonly
  behavior and single-line vertical containment at several UI rem values.
- [Native single-line input](tests/native_single_line_input.rs) uses macOS
  CoreText shaping and alpha rasters to check CJK/Latin glyph coverage across
  fonts, sizes, themes, embedded appearance and 1x/2x raster scales. Its old
  Medium-padding control must reproduce clipping. This is not a desktop
  screenshot or OS IME acceptance test. The native harness explicitly clears
  App globals after closing windows while its dispatcher is still alive, then
  drains cleanup; it must exit normally, not rely on killing a hung process.
- [Test setup](src/test_support.rs) is local to this
  crate. Selector behavior also needs the real adopter's retained controls;
  settings, Files and conversation pages route to those tests.
- [Architecture guards](../ui-framework/tests/ui_architecture.rs)
  cover shared/feature source boundaries beyond this package's unit tests.

Use the [root README](../../README.md) for check policy. Scoped examples:

```sh
cargo check -p octarium-component --all-targets --locked --offline
cargo test -p octarium-component --lib --locked --offline -- --test-threads=1
# Native CoreText check, macOS only; main-thread setup, no desktop window:
cargo test -p octarium-component --test native_single_line_input --locked --offline
cargo test -p octarium-ui-framework --test ui_architecture --locked --offline -- --test-threads=1
```

The active foundations contract separates foundation fixtures, confirmed
production adoption and historical migration receipts. Its recorded full-suite
failures and native limits remain qualified; helper tests alone establish
neither current whole-suite acceptance nor native appearance parity.
