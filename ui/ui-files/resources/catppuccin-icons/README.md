# Bounded Catppuccin Icons artwork for file rows and file tabs

These are byte-for-byte copies of the [Catppuccin Icons](https://github.com/catppuccin/zed-icons)
file artwork, pinned at `f695ec0d81d53d6776471c3d3cad702cf11670e3`, from its
`icons/latte/` (light appearance) and `icons/mocha/` (dark appearance) folders.
The MIT license is kept in [LICENSE](LICENSE), copyright Catppuccin.

## Live embedded subset

Each name exists in both `latte/` and `mocha/`:

| File | Used for |
| --- | --- |
| `_file.svg` | Unknown, extensionless and special files (the fallback) |
| `rust.svg`, `toml.svg`, `markdown.svg`, `json.svg` | `.rs`, `.toml`, `.md`/`.markdown`, `.json`/`.jsonc` |
| `javascript.svg`, `typescript.svg`, `python.svg`, `yaml.svg` | `.js`/`.mjs`/`.cjs`, `.ts`/`.mts`/`.cts`, `.py`/`.pyi`, `.yaml`/`.yml` |
| `bash.svg`, `html.svg`, `css.svg` | `.sh`/`.bash`/`.zsh`, `.html`/`.htm`, `.css` |
| `_folder.svg`, `_folder_open.svg` | Collapsed and expanded directory rows |

The filename-to-artwork mapping is in
[`src/view/files/icons.rs`](../../src/view/files/icons.rs). The Files tree and the
dock's file tab both draw through `file_source`, so a file tab shows the same
artwork as its tree row. The NSH appearance picks the flavor through
`nsh_core::element::dark()`; the artwork is not tinted by the theme.

Links and semantic states keep the Atom core glyphs in
[`../atom-material-icons/`](../atom-material-icons/README.md).

## Not shipped

The full upstream set (about 650 icons per flavor), the monochrome flavors, the
Zed icon-theme JSON, the named-folder variants and the suffix/stem association
tables are not embedded.
To add a file type, copy the same file name from the pinned commit into both
flavor folders, then add a match arm in `icons.rs` and extend its tests.
