# ui-theme — Quiet roles, stable identities and live fonts

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`minipi-ui-theme` owns stable preset identities, Quiet palette projection,
compact shared tokens, application theme registration/application, retained
font resolution and the product icon family. Domain owns persisted
appearance/font identities; feature controls choose values and application
composition persists them.

Read here for shared colors, surfaces, spacing, shape, typography, dimensions,
preset mapping, effective light/dark mode, font inheritance, product icons or
native containment.

- [Manifest](Cargo.toml)
- [Facade and inline token modules](src/lib.rs)
- [Product design contract](../../DESIGN.md)
- [Shared UI style system](../../docs/spec/ui/ui-style-system.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [lib.rs](src/lib.rs) | Spacing/sizing/shape/typography modules, shared content-column helpers and active Material role mapping | [Style tuning owners](../../docs/spec/ui/ui-module-guidelines.md#style-tuning-entry-points) |
| [palette.rs](src/palette.rs) | Embedded wire schema, preset palettes and complete light/dark theme projection | [Style roles](../../docs/spec/ui/ui-style-system.md) |
| [preset.rs](src/preset.rs) | Domain preset identity extension and stable theme/palette mapping | [Appearance ownership](../../docs/spec/ui/ui-module-guidelines.md) |
| [apply.rs](src/apply.rs) | Register themes, resolve system/preferred mode, install active theme and reapply fonts | [Preference persistence boundary](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [fonts.rs](src/fonts.rs) | Captured defaults, shared/per-area overrides and reading-family compatibility resolution | [Font contract](../../docs/spec/ui/ui-module-guidelines.md#shared-components) and [native Markdown containment](../../docs/spec/ui/markdown-rendering-contract.md#native-font-containment) |
| [icons.rs](src/icons.rs) and [resources/icons/](resources/icons/) | Product outline family and the asset source the executable installs over the Kit icon catalog | [Style system](../../docs/spec/ui/ui-style-system.md#visual-roles) and [DESIGN.md](../../DESIGN.md) |

The shared role owner is separate from a repeated control recipe. Continue to
[ui-component](../ui-component/README.md) for selector/dialog/pane presentation and to the
feature view for page-specific composition. Current coincident dimensions do not
by themselves imply a shared semantic role.

## Icon family

`icons::Assets` serves one family: a 24-unit grid, a single outline stroke of
1.65 with round caps and joins, and artwork taken from the two established
sources already in play — the Quiet preview drawings and the Lucide set the icon
catalog ships. Containers, margins and internal spacing therefore come from a set
features already use, not from a hand-drawn approximation. Kit keeps ownership of
icon names, sizes and behavior; the family replaces artwork for every path the UI
renders, including glyphs Kit composes internally, and leaves unowned paths on
`gpui_kit::assets::AllAssets`. The Files tree keeps its Atom Material file/folder
artwork in [ui-files](../ui-files/README.md), and nothing here overrides file-type
drawings.

Add a drawing under [resources/icons/](resources/icons/) whenever a UI crate
starts rendering a Kit icon that is absent; the UI architecture guard fails when
the family is incomplete. Install the source once at the executable boundary
(`minipi_ui_theme::icons::Assets`) instead of passing Kit artwork to a view.

## Follow a change

[ui-settings](../ui-settings/README.md) owns appearance/font choice UI;
[ui-app](../ui-app/README.md) fans out live changes and
[backend](../backend/README.md) writes preferences. [Domain](../domain/README.md)
owns neutral preference types re-exported by theme helpers.

Text wrapping and source geometry continue into [ui-text](../ui-text/README.md); file and
terminal area font consumers are [ui-files](../ui-files/README.md) and
[ui-terminal](../ui-terminal/README.md). Use [DESIGN.md](../../DESIGN.md), the
[GPUI Kit skill](../../.agents/skills/gpui-kit/SKILL.md) and
[design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md) when
changing visual behavior. This index supplies navigation, not replacement rules.

## Quiet presentation foundation

The eight persisted preset names, seeds and primary colors remain compatible.
`MaterialTokens::current(cx)` retains its public field names: `outer_canvas` is
canvas, `surface` is pane, `surface_container_low` is sidebar,
`surface_container` is inset, and `surface_container_high` is chrome. Neutral
selected Dock/inspector fill is available through `MaterialTokens::raised(cx)`
(and Kit `tab_active`); accent navigation/list selection uses
`primary_container` with a readable preset foreground. Accent containers are
precomputed opaque primary-over-pane mixes (light 12%, dark 17%). Status colors
remain independent of the preset; status containers are composited onto pane
before painting, never returned as translucent surfaces.

User-message cards use the separate opaque `question_surface` role. It mixes
foreground into pane (light 12%, dark 16%) to distinguish cards from the transcript
without changing popup, inset or sidebar colors. Palette tests check card/pane
separation and primary-text contrast in both appearances.

Shared recipes can adopt `shape::CONTROL` (6), `INPUT` / `MESSAGE` (10), and
`WINDOW` / `DIALOG` (12). `PANEL` stays 8 for existing consumers;
`SEGMENTED_CONTAINER` / `SEGMENTED_ITEM` (8 / 5) describe nested inspector
choices. Typography, font inheritance and zoom are unchanged. Kit's theme
shadow policy is disabled; internal Kit 0.7 shadows/animations without a public
seam are not patched or replaced. Recipe and feature adoption, native appearance
and layout acceptance are separate follow-up work, not proven by palette tests.

## Tests and scoped checks

- [Palette tests](src/palette/tests.rs) cover wire
  shape/order, complete presets, semantic contrast and surface hierarchy.
- [Apply tests](src/apply/tests.rs) cover preference/system
  mode resolution; [font tests](src/fonts/tests.rs)
  cover live area overrides and restoring captured defaults.
- [native_markdown_width](tests/native_markdown_width.rs)
  uses real macOS CoreText with TestWindow and the shipped Markdown typography.
- [native_input_width](tests/native_input_width.rs)
  uses the real text system for mixed text, live fonts/widths and a raw-system-font
  regression control. Both targets have `harness = false` for main-thread setup.

The [root README](../../README.md) owns check commands and platform limitations.
Use the lib target for ordinary scoped tests; run native targets separately on
macOS when changing font/containment behavior:

```sh
cargo check -p minipi-ui-theme --all-targets --locked --offline -j1
cargo test -p minipi-ui-theme --lib --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui-theme --test native_markdown_width --locked --offline -j1
cargo test -p minipi-ui-theme --test native_input_width --locked --offline -j1
```

The tokens and projection are current implemented owners. Earlier contract/font
receipts remain source-bound evidence; palette tests do not establish every
consumer's layout. The native width targets open no desktop window, and their
CoreText checks apply only on macOS. They do not certify desktop screenshots,
OS accessibility or non-macOS native containment.
