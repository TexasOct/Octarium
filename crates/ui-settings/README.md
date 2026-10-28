# ui-settings — retained preference controls

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`minipi-ui-settings` owns preference selection/late-load merging and the retained
Root-hosted settings dialog. It emits typed preference changes through an
application-provided sink; application composition owns live fan-out and writes.

Read here for appearance, preset, fonts, language, syntax-theme/resource controls,
scoped Reset, category navigation, dialog reopening or retained syntax previews.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs): state, intents, changes,
  `SettingsPage` and `SettingsView`.
- [Settings dialog/UI contract](../../docs/spec/ui/ui-module-guidelines.md#settings-secondary-windows)
- [Activated preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [state.rs](src/state.rs) | Preference snapshot/intents, pending explicit overrides, late adoption, closing refusal and save feedback | [Preference persistence](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [view.rs](src/view.rs) | Retained selectors/preview, dialog lifecycle, navigation/search, resource observation and typed sink | [Settings secondary windows](../../docs/spec/ui/ui-module-guidelines.md#settings-secondary-windows) |
| [appearance](src/view/appearance.rs) | Localized mode tiles, preset swatches and appearance sample | [Shared style system](../../docs/spec/ui/ui-style-system.md) |
| [fonts](src/view/fonts.rs) | Installed/inherited/saved font choices, resolved family copy and samples | [Font ownership](../../docs/spec/ui/ui-module-guidelines.md#shared-components) |
| [locale](src/view/locale.rs) | Retained Language selector, deferred locale choice and reset | [Selector/locale contract](../../docs/spec/ui/ui-component-foundations-contract.md) |
| [syntax](src/view/syntax.rs) | Independent light/dark themes, retained code preview, inventory, diagnostics and import/reload controls | [Syntax-resource binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |

The view's Appearance category is a continuous list containing theme colors,
highlighting and fonts. Section navigation and selected Reset scope remain
separate concerns. Shared selector styling stays with `ui-component`. The code
sample paints static highlighted text without line numbers or an inner scroll
region; its retained editor/binding own parsing and resource refresh only.

## Follow a change

Use [ui-theme](../ui-theme/README.md) for live theme/font resolution and
[ui-component](../ui-component/README.md) for form-selector, dialog and selection recipes.
[ui-syntax](../ui-syntax/README.md) owns accepted resources, parsing and the preview adapter.
Keep layout/style work aligned with [DESIGN.md](../../DESIGN.md), the
[style contract](../../docs/spec/ui/ui-style-system.md),
[GPUI Kit skill](../../.agents/skills/gpui-kit/SKILL.md) and
[design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).

For persistence scheduling, hydration generations, application close and shell
errors, follow [ui-app](../ui-app/README.md),
[ui-shell](../ui-shell/README.md) and [backend](../backend/README.md).
Scheduling a preference update is not durable-save acknowledgment.

## Tests and scoped checks

- [State tests](src/state/tests.rs) cover early
  explicit choices versus late adoption, invalid values and closing admission.
- [View test root](src/view/tests.rs) routes to
  [appearance](src/view/tests/appearance.rs),
  [fonts](src/view/tests/fonts.rs),
  [language](src/view/tests/language.rs),
  [syntax](src/view/tests/syntax.rs) and
  [resource controls](src/view/tests/syntax_resources.rs).
- [Lifecycle](src/view/tests/lifecycle.rs),
  [navigation](src/view/tests/navigation.rs) and
  [chrome](src/view/tests/chrome.rs) drive retained
  dialog controls, reset/close, navigation and responsive content.
- Application tests remain the owner of real writer/hydration and cross-feature
  retention; local selector/preview fixtures do not substitute for those paths.

Use the [root README](../../README.md) as command authority:

```sh
cargo check -p minipi-ui-settings --all-targets --locked --offline -j1
cargo test -p minipi-ui-settings --lib --locked --offline -j1 -- --test-threads=1
```

These are active implemented seams with bounded virtual-window evidence. The
persistence and syntax contracts retain their own acceptance limits. Neither
local controls nor older source-bound receipts establish current full-suite,
OS picker, desktop appearance or accessibility acceptance.
