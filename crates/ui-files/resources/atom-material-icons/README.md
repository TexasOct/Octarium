# Bounded Atom Material artwork for Files status and links

This is original **Atom Material Icons** artwork, not Google's monochrome
Material Icons and not VS Code's Material Icon Theme. The NSH Files surface
embeds only the glyphs below. File-type and folder artwork moved to
[`../catppuccin-icons/`](../catppuccin-icons/README.md) on 2026-11-18, and the
Atom `files/` and `core/folder*.svg` SVGs were removed from the tree. There is no runtime theme loader,
filesystem lookup, dock-tab theme integration or generated-theme build dependency.

## Live embedded subset

| Path | Purpose |
| --- | --- |
| `core/link.svg` | Symlink rows |
| `core/loading.svg`, `warning.svg`, `error.svg` | Semantic loading, unsupported-name and error rows |
| `LICENSE-theme.md`, `LICENSE-artwork` | Original MIT notices |

The bounded filename-extension mapping is in
[`src/view/files/icons.rs`](../../src/view/files/icons.rs). Symlinks and semantic
loading/error/unsupported-name states take precedence over the filename
association. Colors identify artwork only, never inferred Git ignored/modified state.

## Provenance and licenses

- Original SVG artwork: its pinned `iconGenerator` submodule at
  `ed98d2327eb9e84e845a828652b08eb4c7f26b09`, from
  [AtomMaterialUI/iconGenerator](https://github.com/AtomMaterialUI/iconGenerator).
- Association source (historical, no longer embedded for file types): [AtomMaterialUI/a-file-icon-vscode](https://github.com/AtomMaterialUI/a-file-icon-vscode)
  at `329cfa9d91f25e7f2a9e06d5d7e82e3712228b0e`.
- Theme copyright: Elior “Mallowigi” Boukhobza and Philipp “PKief” Kief;
  [MIT license](LICENSE-theme.md).
- Artwork copyright: Elior Boukhobza; [MIT license](LICENSE-artwork).
- Individual SVG copyright comments remain unchanged.

## Generated local assets are not shipped

`theme/**` remains ignored. The existing importer and `manifest.json` describe
the full historical upstream import (about 2150 SVGs plus `index.json`), not the
live embedded subset above. Do not add that full generated set to the index.
The NSH implementation does not read `OCTARIUM_ATOM_ICON_DIR`, user data paths,
the generated index, upstream name/folder packs or dark-variant associations.
Changing this bounded subset is an explicit source change and rebuild, not a
promise that regenerating the historical importer changes the running app.

Scoped tests verify the bounded associations, checked SVG markup, Latte/Mocha
distinctness, and status/symlink precedence.
