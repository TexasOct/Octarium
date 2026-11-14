# Bounded Atom Material artwork for the Files tree

This is original **Atom Material Icons** artwork, not Google's monochrome
Material Icons and not VS Code's Material Icon Theme. The current NSH Files
surface embeds a deliberately small subset; there is no runtime theme loader,
filesystem lookup, dock-tab integration or generated-theme build dependency.

## Live embedded subset

| Path | Purpose |
| --- | --- |
| `core/file.svg`, `link.svg`, `loading.svg`, `warning.svg`, `error.svg` | Unknown file and semantic/status fallbacks |
| `files/rust.svg`, `toml.svg`, `markdown.svg`, `json.svg` | Rust, TOML, Markdown and JSON/JSONC files |
| `files/js.svg`, `typeScript.svg`, `python.svg`, `yaml.svg` | JavaScript, TypeScript, Python and YAML files |
| `files/shell.svg`, `html.svg`, `css.svg` | Shell, HTML and CSS files |
| `LICENSE-theme.md`, `LICENSE-artwork` | Original MIT notices |

All eleven `files/` SVGs were copied **byte-for-byte** from the existing local,
pinned `theme/files/` assets. Their individual MIT/copyright comments and
original colors are retained. `core/folder.svg` and `core/folder-open.svg` remain
as historical fallback assets, but the current Files rows instead use the
already-checked product `icons/folder.svg` and `icons/folder-open.svg` outline
artwork from `octarium-ui-theme`, tinted by the current theme. The product icon
registry owns that artwork's provenance.

The bounded filename-extension mapping is in
[`src/view/files/icons.rs`](../../src/view/files/icons.rs). Unknown or
extensionless files keep `core/file.svg`; symlinks and semantic loading/error/
unsupported-name states take precedence over the filename association. Colors
identify artwork only, never inferred Git ignored/modified state.

## Provenance and licenses

- Association source: [AtomMaterialUI/a-file-icon-vscode](https://github.com/AtomMaterialUI/a-file-icon-vscode)
  at `329cfa9d91f25e7f2a9e06d5d7e82e3712228b0e`.
- Original SVG artwork: its pinned `iconGenerator` submodule at
  `ed98d2327eb9e84e845a828652b08eb4c7f26b09`, from
  [AtomMaterialUI/iconGenerator](https://github.com/AtomMaterialUI/iconGenerator).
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

Scoped tests verify the bounded associations, checked SVG markup and retained
MIT comments, outline-folder current-color use, and status/symlink precedence.
