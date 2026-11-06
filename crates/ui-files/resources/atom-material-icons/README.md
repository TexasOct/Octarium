# Atom Material Icons for the Files tree and dock tabs

This is the **Atom Material Icons** theme from the VS Code extension
[AtomMaterialUI/a-file-icon-vscode](https://github.com/AtomMaterialUI/a-file-icon-vscode),
not Google's monochrome Material Icons and not VS Code's Material Icon Theme.

## What is tracked

Only a minimum is committed, so the repository stays small and no icon set
becomes a build input:

| Path | Tracked | Purpose |
| --- | --- | --- |
| `core/*.svg` | yes | Seven embedded fallbacks: file, folder, open folder, link, loading, warning, error |
| `LICENSE-theme.md`, `LICENSE-artwork` | yes | MIT notices required by the upstream artwork |
| `README.md`, `manifest.json` | yes | Provenance, pins and import counts |
| `.gitignore` | yes | Ignores the generated directory |
| `theme/**` | **no** | ~2150 SVGs plus `index.json`, generated per machine |

`theme/` is the runtime icon set: the association index and every per-type SVG.
Nothing there is compiled into the binary, so regenerating the theme takes
effect on the next app launch without a rebuild, and the repository never
carries the artwork.

## Provenance and licenses

- Association source: `a-file-icon-vscode` at
  `329cfa9d91f25e7f2a9e06d5d7e82e3712228b0e`.
- Original SVG artwork: its pinned `iconGenerator` submodule at
  `ed98d2327eb9e84e845a828652b08eb4c7f26b09`, from
  [AtomMaterialUI/iconGenerator](https://github.com/AtomMaterialUI/iconGenerator).
- Theme copyright: Elior “Mallowigi” Boukhobza and Philipp “PKief” Kief;
  [MIT license](LICENSE-theme.md).
- Artwork copyright: Elior Boukhobza; [MIT license](LICENSE-artwork).
  Individual SVG copyright comments are retained unchanged.

Artwork comes from `assets/icons/files`, `folders`, `foldersOpen`, and `ui`, and
is copied byte-for-byte. Original fills/strokes are data, not application theme
colors: rendering must preserve them, including on selected rows.

## Generating the theme

```sh
python3 scripts/import-atom-material-icons.py
```

The script downloads only the two pinned GitHub archives into a temporary
directory, parses the upstream TypeScript association tables as literal data
(no execution), and writes `theme/` plus refreshed `core/` copies, licenses and
`manifest.json`. Use `--source-root <dir>` with already-fetched pinned
checkouts to work offline.

The generated index carries upstream file names, extensions and `specific`
folder associations (including their dot/underscore variants) for the default
enabled packs Angular and Rails. Exact file names win over extensions; compound
extensions use the longest match; unknown names use the upstream `file` and
`folder` artwork. Associations pointing at missing upstream artwork are skipped
and listed in `manifest.json`: `groovyfile`, and the `empty`, `profile`,
`plastic`, `skeleton`, `zod` folder pairs.

Octarium does not implement the extension's user-customizable icon packs, opacity
or saturation filters, product icons, or language-ID associations (the tree has
filenames, not editor language identities).

## Where it is loaded from

`IconAssets` resolves the first existing `index.json` from:

1. `$OCTARIUM_ATOM_ICON_DIR` — an explicit theme directory;
2. `$OCTARIUM_UI_DATA_DIR/atom-material-icons/theme`, or the platform equivalent
   (`~/Library/Application Support/octarium-ui/atom-material-icons/theme` on
   macOS, `$XDG_DATA_HOME`/`~/.local/share` on Linux, `%LOCALAPPDATA%` on
   Windows);
3. the development checkout, `crates/ui-files/resources/atom-material-icons/theme`.

For a packaged build, install the theme into the user directory:

```sh
python3 scripts/import-atom-material-icons.py \
  --dest "$HOME/Library/Application Support/octarium-ui/atom-material-icons"
```

Without an installed theme the app still renders: every file uses `core/file`,
folders use `core/folder`/`core/folder-open`, and status rows use the matching
core glyph. A one-line note is printed once per process when that fallback is
active.

Asset keys are validated before any filesystem access, so a malformed index
cannot read outside the theme directory. A key that fails to load falls back to
the core artwork for its kind instead of emptying the row.

## Rendering

Tree rows and dock tab titles share one process-wide cache of parsed SVGs and
rasters. Entries are keyed by artwork identity and bounded (256); a display
density or interface-zoom change re-renders the retained parsed document, and a
frame that hits the cache performs no file I/O. Many upstream icons ship a
`_dark` variant, which is selected from the active theme instead of tinting.

## Updating

Change both source pins deliberately, then run the script and the Files tests.
The tests skip upstream-association assertions when `theme/` is absent, but
always cover the tracked fallback: association fidelity, index integrity,
light/dark selection, artwork color preservation, cache reuse/density/bounds,
path safety, dock tab icon geometry under zoom, and the existing tree pointer,
keyboard and empty-folder behavior.
