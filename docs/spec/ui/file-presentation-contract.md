# File reading, editing and rendered previews

[UI contracts](README.md) · [Files owner](../../../crates/ui-files/README.md) · [Development tasks](../../plans/11-06-nsh-ui-migration/ui-development-backlog.md#files)

## Scope and authority

This is the adopted file-presentation rule clarified by the user on 2026-11-12.
It governs file browsing, source editing and optional rendered-document previews.
It corrects the migration matrix's universal Source/Preview assumption; it is
not a claim that the current NSH editor already implements the rule.
[File admission](../architecture/pi-rpc-gui-contract.md),
[syntax binding](syntax-resource-binding-contract.md),
[Markdown safety](markdown-rendering-contract.md) and
[layout](ui-layout-contract.md) retain their respective authority.

## Presentation by content

| Content | Normal file surface | Rendered preview |
| --- | --- | --- |
| Code and structured source, including Rust, JS/TS, Python, JSON, TOML and YAML | Source reading/editing with syntax highlighting when the language is supported | No Source/Preview switch merely because syntax highlighting is used |
| Unknown language or plain text | Exact source, readable and editable; plain styling is the fallback | No redundant Plain or Code Preview |
| Markdown | Source editing uses the same normal source surface, with supported Markdown highlighting | Explicit Source/Preview switch to inspect the rendered document |
| Other potentially renderable formats | Normal source where textual; otherwise an honest unsupported/read-only state | Only after a separate renderer, capability, safety policy and acceptance scope are established |
| Images and binary files | Use an admitted dedicated viewer when supported; otherwise an explicit unsupported state | Not a text Source/Preview pair |

Syntax highlighting is a normal property of code reading/editing. An internal
rich-text, code-block or token renderer does not make the file a user-facing
“rich text document” and does not authorize a Preview mode. This rule does not
remove rich-text rendering from conversation Markdown, nor change read-only Git
diffs or terminal output into editable files.

Opening a code file must not require entering Preview to see highlighting.
There is no automatic web/HTML execution, Mermaid execution, remote image fetch,
or new renderer merely because a file extension is recognizable. Markdown is
the currently identified rendered-document case; additional formats need their
own approved scope.

## One document, optional projections

- Resolve canonical identity before creating or selecting a buffer. A tree click,
  conversation link and restored tab targeting the same file reuse that document.
- Source is authoritative. Markdown Source and Preview consume the same canonical
  buffer, including local acknowledged/pending edits; Preview does not reread disk
  as a separate document and does not save or mutate source.
- Mode, theme, language, font and layout changes preserve document identity,
  dirty state, undo/redo, source selection/cursor and source scroll ownership.
  Keep preview scroll/selection separate from source editing state. Composition
  admission must not be bypassed by a mode switch or navigation action.
- Save, Check disk, conflict/recreate choices and safe close use the existing
  `FileResource` lifecycle. A failed or uncertain write is not automatic retry or
  permission to close. Save-in-flight edits remain owned by the same buffer.
- On compact devices, entering edit can be explicit. A read-only code surface is
  still normal highlighted source, not rendered Preview. This does not decide a
  new initial Markdown mode; retain adopted preferences until separately changed.

## Syntax, links and copy

[ui-syntax](../../../crates/ui-syntax/README.md) owns accepted resources and
worker parsing. A source surface must consume highlights for its exact source,
revision, canonical language and document incarnation; theme-only repaint must
not reset the editor or substitute text. Unknown/failed resources retain editable
source and explain the fallback. Do not fabricate an unsynchronized line gutter
or claim search, selection or undo support without actual input behavior.

Rendered Markdown follows the shared safety contract. File links require the
owning workspace's authorization; heading navigation requires a real retained
anchor. Images require bounded asynchronous decoding and authorization, not a
filesystem URI handed to the renderer. Unsupported targets keep an honest
fallback. Explicit Source Copy returns original source; native rendered-text
selection is not assumed to serialize Markdown syntax.

## Current gap and acceptance

As of the 2026-11-12 source review, Files mounts a plain multiline native input,
a universal Source/Preview bar, and internal Plain/Markdown/Code preview
projections. The three projection kinds are **not three user-facing mode
buttons**. Registering a syntax service/highlighter does not demonstrate a
highlighted editable source surface. This is the implementation gap tracked by
`UI-FIL-01` through `UI-FIL-03` in the development backlog, not the intended model.

Required checks for the replacement:

1. Open supported code directly: highlighted source is available without Preview;
   plain/unknown text stays editable; neither has a meaningless mode switch.
2. Open and edit Markdown, switch both ways, and observe the same unsaved buffer;
   preserve undo/redo, source selection/scroll, dirty state and composition custody.
3. Repaint after theme/resource/language changes without reinstalling text;
   reject stale parser results after edits, document replacement and workspace
   changes. Accepted resources remain usable after a failed reload.
4. Exercise canonical aliases, save-in-flight edits, conflict/deletion/recreate,
   failed/unknown saves and safe close through real feature actions.
5. Verify source Copy, rendered selection and authorized links separately. Cover
   both appearances, narrow/large text, keyboard, IME and focus in a native window.

Headless/source checks do not establish native highlighting pixels, keyboard
continuity, OS clipboard behavior or full file-task acceptance. No such acceptance
is recorded by adopting this contract.
