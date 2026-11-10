# ui-theme — toolkit-independent design values

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-theme` owns product design values as plain data. It depends on
`octarium-domain` and nothing else: no UI framework, no reactive state, no
serialization, no renderer callback. A renderer adapter maps these values into
its own pixel, colour and asset types; application state, persisted appearance
choices and business policy live elsewhere.

[design.rs](src/design.rs) is the single Modern palette/metric owner:
[the native adapter](../../apps/octarium-client/src/nsh/ui/shell/style.rs) maps it into
NSH without adding another token table. [quiet.rs](src/quiet.rs) keeps the Quiet *projection* values (both 27-role hex
tables and the raised/hover fills) that used to sit inside the framework
projection; the user-selectable presets and their accent values are client
settings and live in `octarium_domain::settings::appearance`
(`ThemePreset::palette()`). [fonts.rs](src/fonts.rs) keeps the
measured macOS reading-family rule, and [icons.rs](src/icons.rs) keeps the product
icon family as name → SVG bytes with its grid assertions.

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
| [design.rs](src/design.rs) | Toolkit-independent opaque Modern colour roles, spacing, shape, type metrics, dimensions and breakpoints | [Modern design contract](../../docs/plans/11-06-nsh-ui-migration/design.md) |
| [quiet.rs](src/quiet.rs) | Toolkit-independent Quiet projection values: light/dark 27-role tables and raised/hover fills (presets live in `octarium-domain`) | [GPUI removal feasibility](../../docs/plans/11-06-nsh-ui-migration/research/gpui-removal-feasibility.md) |
| [fonts.rs](src/fonts.rs) | The macOS virtual-system-family substitution reading text must use; preferences and per-target resolution stay in `octarium-domain` | [Preference persistence boundary](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [icons.rs](src/icons.rs) | Product icon family: 24-unit grid, 1.65 stroke, name → embedded SVG, path lookup | [Icon provenance](../../docs/previews/README.md) |
| [lib.rs](src/lib.rs) | Facade plus neutral spacing/sizing/shape/typography numbers and the reading-column width rule | [Style tuning owners](../../docs/spec/ui/ui-style-system.md#style-tuning-entry-points) |

## Boundaries

- Values are data. Nothing here reads a framework theme, resolves a preference or
  persists a choice; adapters and application composition own that.
- Deleting the GPUI renderer removed this crate's `apply`/`palette`/`preset`
  projection, `MaterialTokens` role view, the icon asset source and the font
  global. The numbers and hex values they projected are still here, so a future
  adapter — or the restored legacy views — can derive the same appearance.
- Quiet geometry was deliberately not copied into a second numeric owner: Modern
  owns geometry in `design.rs`, and mirroring it would drift, not preserve.
