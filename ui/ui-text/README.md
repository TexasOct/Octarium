# ui-text — original-source text on NSH

`octarium-ui-text` retains immutable source requests and prepares selectable native
rich text. It inherits crates.io `nsh-core` and `nsh-base` `0.5.1` from the root
`[workspace.dependencies]`, sharing one dependency source with the client.
Base's `highlight` feature supplies native syntax highlighting. There is no GPUI feature, compatibility renderer or
plain-text replacement for Markdown.

These are rendering primitives, not file-mode definitions. A code block may use
a native rich `Document` internally without making an ordinary code file a
“rich text preview.” Files uses normal highlighted source reading/editing;
Source/Preview is only for distinct rendered documents such as Markdown. See the
[file-presentation contract](../../docs/spec/ui/file-presentation-contract.md).

## Public rendering API

All rendering functions run inside an NSH owner. Import `IntoElement`, `Styled`
and other builder traits from `nsh_core::prelude` when composing returned values.
`SharedString` is re-exported from NSH, not a GPUI alias.

```rust
TextDocument::new(key: impl Into<String>, source: SharedString) -> TextDocument
TextDocument::new_fragment(key: impl Into<String>, source: SharedString, context: &TextDocument)
    -> TextDocument
TextDocument::new_streaming(key: impl Into<String>, source: SharedString,
    previous: Option<&TextDocument>) -> TextDocument
TextDocument::key(&self) -> &str
TextDocument::source(&self) -> &SharedString
TextDocument::same_document(&self, other: &Self) -> bool
TextDocument::has_terminal_controls(&self) -> bool
TextDocument::copy_source(&self) // exact source; call from an NSH event/owner
TextDocument::render_plain(&self) -> nsh_core::element::AnyElement
TextDocument::render_terminal(&self) -> nsh_core::element::AnyElement
TextDocument::render_markdown(&self, host: Option<markdown::FileOpenHost>)
    -> nsh_core::element::AnyElement
TextDocument::prepared_markdown(&self) -> &markdown::PreparedMarkdown
TextDocument::streaming_stats(&self) -> Option<markdown::StreamingStats>

render_plain(key: impl Into<String>, source: SharedString)
    -> nsh_core::element::AnyElement
markdown::render(key: impl Into<String>, source: &str, host: Option<FileOpenHost>)
    -> nsh_core::element::AnyElement
markdown::render_shared(key: impl Into<String>, source: SharedString, host: Option<FileOpenHost>)
    -> nsh_core::element::AnyElement
markdown::prepare(source: SharedString) -> markdown::PreparedMarkdown
```

Retain `TextDocument` in caller-prepared payloads. Clones share `Rc` identity,
source, and lazy ANSI/Markdown preparation. A new request remains a distinct
identity even with equal key/source. `has_terminal_controls` uses the same lazy
terminal projection as rendering, caching both positive and negative results;
routing a retained document need not scan its source again. NSH 0.5.1 supports
`SharedString::from(Arc<str>)`, so callers with immutable Arc-backed source need
not allocate an intermediate String. None of this shares mounted selection or
creates a global request cache. The mounted NSH leaf owns selection; source
updates create a new immutable request. No transcript matching algorithm lives
here. Native roots are keyed by the caller's document key; the caller still owns
row identity and reactive replacement when payloads change. `native::reading`
binds cumulative requests to the same native TextView/document property; plain
text stays in one reactive Text leaf. Fragment requests take definitions from
the original message while Source Copy still addresses only the fragment.
`new_streaming` derives the next request for one section's cumulative source.
It retains the native conversion of closed top-level blocks whose normalized
range and Markdown AST node are identical after a proven raw-byte append. A
retained `Block` is an owned NSH value: reuse avoids repeating the AST-to-`Block`
conversion, not the owned clone that NSH's `Document` requires. The Markdown
AST and the full NSH rich `Document` are still produced from the whole source on
every step; this is not an O(delta) parser and does not claim one.
Non-append sources, changed global reference definitions, footnote syntax,
unstable normalization or an unprovable block/block-count relationship discard
the retained payload. Headings are not cached because NSH assigns anchors with a
document-wide slugger. `StreamingStats` exposes preparation/reuse/invalidation
counters per section owner; it is not a process-global cache. A later request
never changes an earlier request's exact source or prepared document.

`PreparedMarkdown::{source, document}` expose the retained source and NSH rich
`Document`. `PreparedMarkdown::render(&self, key: &str, host: Option<FileOpenHost>)`
returns `nsh_base::text_view::TextViewElement`, allowing further native styling.
`mapped_source_range(&self, block_start: usize, selected: Range<usize>) ->
Option<Range<usize>>` retains original reference/HTML-compensated source maps.
Its inputs are original block-start bytes and UTF-8 display bytes, **not** text
matched from clipboard contents.

## Owners and preserved semantics

- Markdown renders native headings, lists/tasks, quotes, tables, inline marks,
  links and fenced/indented code through NSH's parser and default `text_view`.
  Direct code uses a native `Document` code block. Both expose the built-in Copy
  code action. Ancestors may provide NSH's `CodeHighlighter` for custom coloring;
  this crate does not depend on `ui-syntax`.
- Existing whole-document typed definitions, first-target/title semantics,
  canonical-reference compensation, HTML-literal projection, entity/escape
  mapping, code container suffix mapping and source-copy decisions remain in
  toolkit-neutral models. Native rich blocks consume those projections, not
  flattened text. Original and normalized CRLF offsets are reconciled by AST
  byte ranges. HTML, images and unsupported math remain literal; no remote image
  loads, executable HTML or terminal actions are introduced. Streaming repair
  is disabled so incomplete source is not silently rewritten.
- `markdown::StreamingMarkdown` and `TextDocument::new_streaming` are the
  production section owner for cumulative Markdown. Retained native blocks share
  no mutable parser state; source offsets and compensated source maps are rebuilt
  for the complete current source, so Copy and mapped ranges stay exact.
- `markdown::DocumentUpdates::{new, update, source}` retains exact cumulative
  definition freshness, revision and top-level chunk-range planning.
  `fragment_with_definitions(&self, source: &str) -> String` prepares nested
  fragments with the whole document's definitions. Chunk planning is source data;
  native NSH owns layout, not the removed GPUI chunk/viewport geometry cache.
- Native links use `TextViewLinks::Report`. Only validated HTTP(S)/mailto targets
  reach NSH `open_url`. `FileOpenHost { label, open, anchor }` uses
  local `Rc<dyn Fn(&FileTarget) -> bool>` and optional `Rc<dyn Fn(&str) -> bool>`
  callbacks. `parse_file_link` handles plain paths (including `path#L49` and
  `path:line[:column]`) and local `file://` URIs;
  `file_token` recognizes path-like tokens in prose or terminal output. File
  authorization and anchor scrolling remain host-owned. Unhandled targets are
  copied unchanged via NSH `set_clipboard`; no automatic scheme fallback is enabled.
- Plain and terminal display use selectable native text. ANSI spans remain in
  one native paragraph. The safe parser consumes ESC/C1/OSC/DCS controls, never
  executes them, retains SGR foreground/dim metadata and exact source, and uses
  the original 4.5:1 contrast algorithm over six adaptive NSH theme surfaces.
  `ansi::{project, visible_text, Cache, Appearance}` expose preparation. ANSI
  payloads select this safe literal leaf even through code/Markdown entrypoints.
- `image::{decode, prepare}` retain the original sniffed-format, 32 MiB encoded,
  16 megapixel and 32768-per-edge limits, orientation and static first-frame
  decoding. Thumbnail preparation never upscales and is bounded to 512 pixels.
  Exactly two decoder permits span thumbnail and full preparation; independent
  128 MiB resident RGBA pools use RAII reservations. Synchronous preparation is
  background-only. `image::mount(key, ImageRequest)` mounts native thumbnails
  and the shared full-image viewer with loading/error fallback and Close/Escape.
  `mount_with_labels` localizes expanded triggers; `mount_viewer` mounts that modal
  directly for callers that already own an open branch, without a nested trigger.
  The centered card is source-aspect-aware using admitted **oriented** pixel
  dimensions, capped at 960×720 logical points and 80% of the measured modal
  viewport on each axis. Wide screenshots get an image-height canvas, not a
  fixed-height blank surface; tiny images are never upscaled by Fit. Only the
  single-row − / current scale / + / Fit-icon toolbar sets a modest minimum
  chrome width (bounded by the viewport, with horizontal scrolling at extreme
  widths). File metadata and keyboard instructions live in the title tooltip
  and modal accessibility description, not permanent footer rows; the redundant
  100% button is removed, while `1` still selects actual size.
  The measured canvas owns Fit, 5%–800% zoom (or smaller when required to fit),
  pointer-anchored wheel zoom, clamped drag/arrow pan and +/−/0/1 shortcuts.
  Fit follows canvas resize; explicit scale survives it. Current zoom never
  resizes the card. Geometry changes do not reload/redecode the raster.
  Modal bindings and full leases retire together;
  focus enters the close button after insertion and returns to the original trigger.
  Only admitted oriented pixels are reencoded to bounded PNG data URIs; original
  source bytes never bypass admission. `image::mount_compact(key, request, edge,
  labels)` is an explicit fixed-square presentation over that same owner-scoped
  loader and native listener lease, not a second decoder. `ImageLabels` is supplied
  reactively by the caller's typed locale catalog; compact loading/failure text is
  bounded while the full diagnostic stays in its native button AX name. It opens
  the same full-resolution modal, names it, and restores the exact trigger on
  Close/Escape. No metadata card or original data URI is mounted in a compact tile.
  Native caches, encoded transport and codec scratch are not claimed to fit inside
  resident RGBA budgets.

## Explicit remaining gaps — not parity claims

Native selection copies **visible text** across its selectable document/group.
Pinned NSH exposes no GPUI-equivalent selected original-source range/Source
selection-format hook on `TextView`. Consequently formatted drag/word Copy and
SelectAll do not automatically serialize original Markdown/ANSI controls.
Exact immutable payload Copy is available through `TextDocument::copy_source`;
callers must retain their Source Copy command/control. Original mapped range
algorithms remain callable, but are not falsely attached to native selection.
The old `markdown::table_copy` range serializer is gone: NSH copies plain text,
so the GPUI serializer-envelope corrections it carried were never applied to the
clipboard and the module had no remaining caller.

The old custom GPUI painter, selection registration/list coverage bridge,
indexed viewport metrics, mask painting instrumentation and chunk measurements
are removed. Native selection containment, cross-cell drag, compositor pixels,
keyboard focus and scroll/performance need parent/native validation.

Verified local-image asynchronous reader leases and Files-only prepared Mermaid
image previews have no mounted adapter in this slice. Decoding remains, but all
Markdown image syntax is currently literal and Mermaid remains readable code.
The former link-target dialog is replaced by safe direct target Copy, without
its old dialog feedback. Compensated headings carry no native anchor id; hosts
can use the retained AST destination offsets for explicit navigation. Native
Base syntax palettes replace the old accepted `ui-syntax` resource/palette cache.
The application supplies its shared Modern semantic `TextViewParts` and native theme;
this crate does not introduce a second product palette.

## Validation boundary

Existing semantic assertions remain in ANSI, document identity, reference
compensation, HTML/source mapping, cumulative updates, routing, anchors, table
serialization and bounded image preparation. GPUI-mounted fixtures are not
relabeled as native coverage. Targeted source-map assertions (3) and image
preparation/resource/PNG assertions (8) pass; the migrated source controls compile.
The default client and these migrated owners pass scoped checks and Clippy.
Official pinned NSH tooling has opened an actual retained session and captured
light/dark, wide/narrow/short layouts. This does not establish native clipboard,
image-modal focus/resource reclamation, live-provider streaming, cross-cell
selection or complete UI behavior parity. Broad regression/performance work
remains paused by the operator.
