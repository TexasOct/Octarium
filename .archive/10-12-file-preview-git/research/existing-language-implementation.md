# Existing language-extension implementation

Date: 2026-10-12. Status: researched choice approved during requirements discovery, not runtime acceptance.

## User constraint

The user requires runtime language extension to reuse an existing implementation. Language rules and highlight palettes must load independently, with no application rebuild or restart required for new languages or updates.

## Recommended existing implementation

Use Syntect with its existing Sublime Text grammar ecosystem and TextMate theme format:

- `.sublime-syntax` supplies language rules.
- `.tmTheme` supplies highlight colors.
- The application owns resource discovery, import, reload, status and GPUI integration.
- Parsing, grammar linking and scope-based highlighting come from the existing library.

The user approved this resource ecosystem in the third decision round. The assembled final plan remains subject to final review. The package is not installed or added to project manifests by this research.

## Primary-source evidence

- Project README: <https://github.com/trishume/syntect>
- Version-specific grammar builder: <https://docs.rs/syntect/5.3.0/syntect/parsing/struct.SyntaxSetBuilder.html>
- Version-specific theme loader: <https://docs.rs/syntect/5.3.0/syntect/highlighting/struct.ThemeSet.html>

The README describes a Rust highlighter using Sublime Text syntax definitions and support for editor caching / incremental re-highlighting. It lists existing consumers including bat and delta.

The grammar builder documentation describes loading definitions from filesystem folders or adding `SyntaxDefinition` values, then building a reusable `SyntaxSet`. `add_from_folder` loads `.sublime-syntax` files and takes a line-newline policy; preserving newline-inclusive input is recommended by its docs. `build` links cross-syntax references.

The theme documentation exposes `ThemeSet::get_theme` for loading `.tmTheme` files and folder-based theme discovery.

These interfaces establish runtime file loading, not an already implemented Octarium hot-reload manager. A reload should build a complete candidate registry, reject invalid resources without discarding the previous registry, then swap the accepted resource revision and refresh retained file highlighters.

## GPUI integration evidence

Installed cache source inspected read-only:

`/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-base-0.7.0/src/input/editor/highlighting.rs`

Public `InputHighlighter` provides `language`, `update`, `styles` and `fold_ranges`. `styles` returns byte-range `HighlightStyle` values. `InputHighlighterFactory` constructs a boxed highlighter for a language. A library adapter can translate Syntect scope / style results into this existing public boundary without changing the pinned GPUI dependency.

`src/input/base/state.rs` exposes `set_highlighter_factory`, `ensure_highlighter_factory` and `set_highlighter`. Existing highlighter state is retained under `LayoutMode::CodeEditor` in `src/input/base/mode.rs`.

Language context providers and LSP semantic tokens are separate from this syntax-highlighting seam. This task does not require introducing LSP to get grammar-based colors.

## Compatibility and acceptance limits

- No claim that every third-party Sublime grammar or full VS Code extension can be imported unchanged.
- Imported syntax dependencies must resolve in the candidate set before adoption.
- Modern grammar format features, newline handling, scope-to-theme resolution, initial language coverage and resource licenses require checks with actual selected resources.
- Markdown / Mermaid source highlighting and embedded-language fences require selected compatible definitions; having a language name in a menu is not acceptance.
- The implementation must validate a formerly unknown imported language on real editor text, update its rules and colors while the editor remains mounted, and retain exact text, cursor, history and selection.
- Parsing and update work must be bounded and avoid whole-file reparsing on the UI thread after every keystroke. Existing file limits remain the starting scope.

## Alternative researched

Official Tree-sitter exposes a Wasm grammar loader: <https://docs.rs/tree-sitter/latest/tree_sitter/struct.WasmStore.html>.

This is also an existing implementation, but loading compiled grammars requires a Wasm runtime and compatible highlight queries. Syntect is the initial recommendation for the accepted scope of runtime syntax rules plus theme files. No Wasm runtime or tree-sitter dependency is selected.

## Task routing correction

`task.py create` succeeded while `current --source` returned none in the sandbox because no supported session identity was visible there. The real shell exposed `PI_SESSION_ID`; the planning task was bound to that actual session using the existing `common.active_task.set_active_task` API. Task metadata stayed byte-identical and status stayed `planning`.

No `task.py start` was run.
