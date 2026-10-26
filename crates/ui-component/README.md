# ui-component — shared widgets

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

The Cargo package is **`minipi-component`**, despite its `ui-component` directory.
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
| [controls.rs](src/controls.rs) | Base buttons, default/quiet toolbar actions, selection tiles, compact outline and accessible icon actions | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [input.rs](src/input.rs) | Input/Textarea presentation with caller-owned state | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [overlay.rs](src/overlay.rs) | Tooltip, HoverCard and Popover surface entry points | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [menu.rs](src/menu.rs) | Bounded menu defaults and stateless dropdown/context adapters | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [pane_tabs.rs](src/pane_tabs.rs) | Adopted Dock tab/strip presentation; sidebar recipes remain registered without production consumers | [Inventory](../../docs/spec/ui/ui-component-inventory.md) |
| [selector.rs](src/selector.rs) | Retained choices, query-preserving synchronization, shared Select appearance and input-dismiss routing | [Selector ownership/adoption](../../docs/spec/ui/ui-component-foundations-contract.md) |
| [selection.rs](src/selection.rs) | Window-local Root plugin and painted probes protecting locale selection gestures | [Locale/select controls](../../docs/spec/ui/ui-component-foundations-contract.md) |
| [settings.rs](src/settings.rs) | Shared settings action/keybinding and neutral form-selector recipe | [Style system](../../docs/spec/ui/ui-style-system.md) |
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

## Quiet recipe adoption

Shared command/toolbar/icon controls keep Kit variants and a 6 px silhouette;
Input/Textarea and Select triggers use `shape::INPUT` (10 px), dialog surfaces
use `shape::DIALOG` (12 px), and the registered pane tabs use the nested 8/5 px
container/item tokens. Ordinary updated geometry uses rem helpers or Kit sizes.
Select triggers share the neutral inset fill; the existing no-context Input
entry point keeps Kit's dynamic background and `appearance(false)` behavior.
Explicit tooltip, `framed_popover(id, cx)` and shared dialog recipes remove
controllable shadows. The model popup uses the framed recipe's `theme.border`
hairline; thinking keeps `popover().appearance(false)` without an added frame.
No-context Popover/HoverCard factories retain Kit's ring/shadow: removing it
would also delete their only edge. Kit's private menu/Select shadows, implicit
Button tooltips and Dialog animation shadow remain limitations, not native acceptance.

Framework and Workspace consume `themed_dock_tab`/`dock_tabs`, with exact
`MaterialTokens::raised(cx)` selection, persistent selected hover and no disabled
hover feedback. The original `dock_tab(..., &MaterialTokens)` remains compatible
with its neutral inset snapshot. The unused pane recipe is not production
adoption. Menus retain their stock themed surfaces, viewport bounds and behavior.

## Tests and scoped checks

- [Control tests](src/controls/tests.rs) exercise
  pointer/keyboard activation, disabled behavior and accessible names.
- [Pane-tab tests](src/pane_tabs/tests.rs) exercise
  stock selection, activation and collection accessibility.
- [Test setup](src/test_support.rs) is local to this
  crate. Selector behavior also needs the real adopter's retained controls;
  settings, Files and conversation pages route to those tests.
- [Architecture guards](../ui-framework/tests/ui_architecture.rs)
  cover shared/feature source boundaries beyond this package's unit tests.

Use the [root README](../../README.md) for check policy. Scoped examples:

```sh
cargo check -p minipi-component --all-targets --locked --offline -j1
cargo test -p minipi-component --lib --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui-framework --test ui_architecture --locked --offline -j1 -- --test-threads=1
```

The active foundations contract separates foundation fixtures, confirmed
production adoption and historical migration receipts. Its recorded full-suite
failures and native limits remain qualified; helper tests alone establish
neither current whole-suite acceptance nor native appearance parity.
