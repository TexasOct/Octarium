# Initial source and integration evidence

Date: 2026-10-12. Status: planning research; no implementation or runtime acceptance.

## Existing file editor ownership

- `crates/minipi-ui/src/ui/files/editor/resource.rs`: `FileEditorResource` retains one `Entity<EditorState>` for a canonical file. `install_text` creates the state; `edit_revision()` identifies buffer changes and `draft_revision()` identifies draft changes.
- `crates/minipi-ui/src/ui/files/editor/controller.rs`: `FileEditorController` keeps canonical resources and owns asynchronous load / stat / save completion adoption.
- `crates/minipi-ui/src/ui/files/surface.rs`: `FilesSurface` binds the navigator to retained editor panels and exposes an adjacent sidebar tab seam.
- `crates/minipi-ui/src/ui/files/panel.rs`: current file presentation renders the retained editor.
- Source / Preview should switch presentation around the retained resource. Calling `EditorState::set_value` during a mode toggle would reset editor history, selection and scroll; it is not a toggle mechanism.
- A preview job must carry file identity, buffer revision, renderer generation and relevant resource revisions. A completion for an older source or retired resource must not replace the current preview.

## Current file limits and external changes

- `crates/minipi-backend/src/files/service.rs`: editable input is UTF-8, at most 1 MiB and 50,000 logical lines; binary / unsupported / oversized admission remains typed.
- Current external-change checks use a two-second interval in the editor controller. Clean buffers can reload; dirty buffers become conflicts; missing files become deleted.
- `WorkspaceService::list_dir` lists contained filesystem entries directly. It does not currently apply Git ignore rules.
- Repository root and selected workspace root are currently different concepts only in this proposed feature; the file service itself owns a selected contained workspace root.

## Installed editor integration seams

Read-only inspection of resolved dependency sources reports public parser-independent seams in GPUI Base: `EditorState::set_highlighter`, `set_highlighter_factory`, `ensure_highlighter_factory`, `set_language_provider`, `set_language_config`, `InputHighlighter`, `SyntaxContextProvider`, and style resolution through `InputEditorStyle` / `HighlightStyleResolver`.

These seams are evidence for an application-owned adapter. They do not prove that a complete arbitrary-language hot loader already exists, nor establish exact compatibility with a new parsing engine. The next engineering step must verify signatures and retained-state behavior against the actual locked dependency before implementation.

The package-docs lookup for `gpui-kit@0.7.0` shows `gpui_kit::base` as a public re-export. Its indirect-dependency warning is not a reason to change manifests: the package is declared through workspace dependency inheritance. Inspect the manifests before any dependency change.

## Runtime grammar loading

Authoritative upstream source:

- <https://raw.githubusercontent.com/tree-sitter/tree-sitter/master/lib/binding_rust/README.md>
- Search entry: <https://docs.rs/tree-sitter/latest/tree_sitter/index.html>

The upstream Rust README describes optional `wasm` support, creation of a Wasmtime engine / `WasmStore`, loading a grammar from Wasm bytes, and attaching the loaded language to a parser. Separate stores must use the same underlying engine. This makes prebuilt Wasm grammars a research candidate for adding languages without application recompilation.

No Tree-sitter dependency was found in the inspected workspace manifests / lockfile. No version, grammar package schema, runtime footprint, parser compatibility policy or hot-update implementation is selected yet. The fetch helper reported an excerpt-verification warning for its encoded quote; do not use that quote as a verbatim API receipt. Verify the upstream source and selected-version API before committing to an implementation.

## Markdown and Mermaid

- `crates/minipi-ui/src/ui/sessions/panel/markdown.rs` contains the existing application Markdown adapter, source-preserving selection and link policy. Its entry points currently live under the sessions module.
- `.trellis/spec/backend/markdown-rendering-contract.md` applies to conversational Markdown and requires literal Mermaid source. Files preview is a separately opted presentation policy and must not silently change conversational rendering.
- A shared UI Markdown document adapter may expose explicit policy / renderer capabilities to each owner. Files owns editable-draft preview; sessions owns streamed source and literal fallbacks.
- A real Mermaid render path is required to satisfy the accepted requirement. Displaying source alone is not acceptance for Files preview.

Official integration source: <https://mermaid.js.org/config/usage.html>.

The usage documentation describes Mermaid as a JavaScript renderer, webpage / DOM integration, configuration with `initialize`, and asynchronous programmatic rendering of graph-definition text to SVG. Full and Tiny distributions have different diagram coverage. The page does not document a browser-free Rust renderer.

Therefore Mermaid requires further integration research in a native GPUI application. An offline bundled renderer with an appropriate runtime is a candidate; support scope, deployment footprint, SVG presentation and interaction still need evidence. No CDN dependency or external rendering service has been chosen.

## Git ownership and display

- No product Git module, `git2` or `gix` integration was found in the inspected workspace.
- Backend owns repository discovery, Git reads and neutral snapshots; UI owns the sidebar, branch / graph / worktree views and file status presentation.
- Git status describes repository index and filesystem state. Unsaved editor drafts are a different state. Product decisions must determine how these two sources are labeled and related.
- Status snapshots must carry repository / worktree identity and revision so workspace switches and late completions cannot recolor another workspace's file tree.
- File-tree parent decoration requires aggregate state; exact colors and categories are not yet approved.
- Selecting a worktree or nested repository is a scope decision, not permission to bypass workspace file containment.

## Specs for subsequent design

- `.trellis/spec/backend/index.md`
- `.trellis/spec/backend/directory-structure.md`
- `.trellis/spec/backend/pi-rpc-gui-contract.md`
- `.trellis/spec/backend/ui-module-guidelines.md`
- `.trellis/spec/backend/markdown-rendering-contract.md`
- `.trellis/spec/backend/workspace-dock-snapshot-contract.md`
- `.trellis/spec/backend/runtime-dependency-composition-contract.md`
- `.trellis/spec/backend/client-preference-persistence-contract.md`
- `.trellis/spec/backend/quality-guidelines.md`

## Proposed independently verifiable deliveries

1. Dynamic language / highlight-theme resources and Files editor integration.
2. Retained-draft Markdown / Mermaid preview and mode-switch behavior.
3. Read-only Git observation, modification list and file-tree status.

The planning task can own the common requirement set and cross-delivery acceptance. Child tasks should receive finalized scopes and explicit dependencies after the remaining product decisions are settled.
