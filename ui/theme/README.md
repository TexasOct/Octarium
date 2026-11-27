# octarium-ui-theme

Material theme identity, design tokens and the one NSH style adapter for the shared
visual layer.

**Layer**: UI shared. Depends on `octarium-domain` (persisted appearance values) only.

## Entry points

| Module | Owns |
| --- | --- |
| `design.rs` | design tokens, materials, spacing and radii |
| `style/` | the single adapter turning tokens into NSH styles |
| `fonts.rs` | font families, sizes and fallbacks |
| `icons.rs`, `brand.rs` | product icons and the shared agent brand marks (adapted and display-only) |
| `native.rs` | platform-native appearance behavior |
| `occlusion/` | background occlusion and blur decisions |

## Boundaries

- One style adapter. Feature crates do not hand-roll colors or spacing.
- Tokens are the only source of visual constants; no literal colors in views.
- Appearance values arrive as `octarium-domain` settings; this crate does not read
  client documents.
- Visual intent and acceptance: [DESIGN.md](../../DESIGN.md).

## Verify

```sh
cargo nextest run -p octarium-ui-theme --lib
```
