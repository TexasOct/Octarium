# ui-text — original-source text and Markdown rendering

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-text` owns retained literal text, immutable document requests and
Markdown adaptation over the locked public GPUI APIs. It keeps source-byte Copy,
selection, link routing, reference/literal compensation and document geometry.
Conversation provenance and file/runtime authorization remain with callers.

Read here for malformed/incremental Markdown, reference targets, literal fallback,
selection/Copy, chunk layout, text containment or Files preview anchors.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs): `TextDocument`, `markdown` and
  `render_plain`, plus a local theme alias.
- [Markdown contract](../../docs/spec/ui/markdown-rendering-contract.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [document.rs](src/document.rs) | Immutable source request identity shared by caller-prepared payloads | [Source identity](../../docs/spec/ui/markdown-rendering-contract.md) |
| [ansi.rs](src/ansi.rs) | Cached source-to-visible terminal projection and foreground/dim spans shared by literal/code/Markdown leaves; `visible_text` cleans summaries | [Source identity](../../docs/spec/ui/markdown-rendering-contract.md) |
| [retained_text.rs](src/retained_text.rs), [commands](src/retained_text/commands.rs) | Independent retained plain-text leases, original-source fallback Copy and scoped desktop commands | [UI text ownership](../../docs/spec/ui/ui-module-guidelines.md) |
| [viewport](src/retained_text/viewport.rs), [index](src/retained_text/viewport/index.rs) | Complete shaped selection geometry, constraint caching and current-mask glyph painting | [Text/source geometry](../../docs/spec/ui/markdown-rendering-contract.md) |
| [markdown.rs](src/markdown.rs), [updates](src/markdown/updates.rs) | Retained rich renderer, cumulative source/definition freshness, shared and preview render entrypoints | [Markdown contract](../../docs/spec/ui/markdown-rendering-contract.md) |
| [references](src/markdown/references.rs), [flow](src/markdown/references/flow.rs) | Whole-document typed definitions and source-mapped reference blocks | [Reference compensation](../../docs/spec/ui/markdown-rendering-contract.md#application-owned-document-reference-compensation) |
| [selection_bridge](src/markdown/selection_bridge.rs) | Paint-only inheritance for fully covered list text; source/range selection remains with its original participant | [Source identity](../../docs/spec/ui/markdown-rendering-contract.md) |
| [table_copy](src/markdown/table_copy.rs) | Table-local drag and word-selection Copy over stock rendering/source mapping; document/source Copy stays exact | [Source identity](../../docs/spec/ui/markdown-rendering-contract.md) |
| [html_literals](src/markdown/html_literals.rs), [mapped_view](src/markdown/mapped_view.rs) | Scoped literal fallback and shared mapped selection/Copy actions | [Public extension boundary](../../docs/spec/ui/markdown-rendering-contract.md#pinned-registry-markdown-extension-boundary) |
| [chunk_layout](src/markdown/chunk_layout.rs), [text_layout](src/markdown/text_layout.rs) | Layout-keyed chunk measurements/estimates and observation of actual width/typography | [Styling/geometry](../../docs/spec/ui/markdown-rendering-contract.md#styling-and-geometry) |
| [file_targets](src/markdown/file_targets.rs), [anchors](src/markdown/anchors.rs) | Typed local targets, host callbacks, AST heading destinations and document-scoped navigation | [File opening](../../docs/spec/ui/markdown-rendering-contract.md#stream-file-opening-host) and [preview anchors](../../docs/spec/ui/markdown-rendering-contract.md#markdown-file-preview-navigation) |
| [readonly code](src/readonly_code.rs), [Markdown bridge](src/markdown/code.rs) | Shared direct/AST-code leaf, `TextDocument::render_code`, owner-scoped `ui-syntax` foreground cache and plain fallback | [Syntax resources](../ui-syntax/README.md) |
| [image.rs](src/image.rs), [Markdown images](src/markdown/images.rs) | Bounded background raster decoding, owner-local pixel leases and responsive standalone local images | [Verified images](../../docs/spec/ui/markdown-rendering-contract.md#verified-local-markdown-images) |
| [preview](src/markdown/preview.rs) | Immutable Files-only prepared diagram capability | [Preview ownership](../../docs/spec/ui/markdown-rendering-contract.md#markdown-file-preview-navigation) |

Retained-text SelectAll consumes the shared
`octarium_component::shortcuts::RETAINED_TEXT_CONTEXT`; key definitions and
idempotent binding installation live in that registry. Original-source selection
and Copy behavior remain here.

## Follow a change

[ui-message](../ui-message/README.md) routes conversational bodies here;
[ui-sessions](../ui-sessions/README.md) retains source/projection and scroll
ownership. [ui-files](../ui-files/README.md) owns preview jobs and rasterization;
[ui-app](../ui-app/README.md) validates file-opening host requests.
[ui-theme](../ui-theme/README.md) owns font resolution and shared reading-column tokens.

Use the [style contract](../../docs/spec/ui/ui-style-system.md) for appearance and
the [GPUI Kit skill](../../.agents/skills/gpui-kit/SKILL.md) for public extension
APIs. The active Markdown contract governs pinned dependency constraints and
source mapping; this index grants no dependency replacement or parser fork.

Direct readonly code requests and Markdown code blocks (including nested lists/quotes and unfinished fences) reuse the
application's accepted `ui-syntax` registry and selected syntax themes. Only
foreground changes; the retained original-source selection/Copy and indexed
viewport geometry stay authoritative. Unknown/absent languages and failed or
pending parses remain plain text. Failed Mermaid previews use the same leaf;
Ready/Pending diagram behavior is unchanged. Parsing runs on an owner-local
worker only for code/language/accepted syntax changes; palette changes reuse
scopes. No syntax resource discovery, file I/O or network work is added here.

## ANSI-bearing payloads

Actual ESC/C1 controls select a safe literal retained leaf, including through
Markdown entrypoints; ANSI-free Markdown (including CRLF, brackets and textual
`\\x1b` escapes) keeps the existing rich renderer. SGR supports reset/default,
standard/bright foreground, dim/normal intensity and semicolon-form indexed/RGB
foreground. Colors are payload data, not semantic status tokens. Background,
bold, cursor movement and other terminal operations are not emulated. OSC
(including hyperlinks/clipboard), DCS and other control strings are consumed,
never executed. Truncated strings withhold their remaining bytes until a
cumulative source update completes them; malformed controls use UTF-8 boundaries.

Each owner caches the projection by exact source. Foreground and payload-surface
changes recolor cached spans without reparsing text. [Contrast correction](src/ansi/contrast.rs)
keeps ANSI foregrounds and dim text at a 4.5:1 contrast floor against the active
product pane, sidebar, nested, chrome, question and outer-canvas surfaces in both
light and dark modes. Already-readable colors remain unchanged; otherwise paint
moves minimally toward white/black and raises dim opacity only as needed. Parsed
palette values and original bytes do not change. Conflicting custom surfaces
that have no common readable foreground use the better black/white endpoint,
without claiming that floor. Parsing starts in default state for each source, so
unrelated rows never inherit terminal state. Geometry and drag/word Copy use
visible UTF-8 text, while document SelectAll/Copy and explicit caller Source Copy
preserve the exact original source, including controls. ANSI colors replace syntax
colors on ANSI-bearing code leaves; ANSI-free syntax highlighting is unchanged.
This is safe display, not a terminal emulator or a Markdown+ANSI span compositor.

## Tests and scoped checks

Locked Base 0.8.1 emits a two-newline structural terminator for a table-cell drag;
`table_copy` strips that exact suffix without trimming selected whitespace.
Formatted single-cell, word, nested-cell and whole-document Source Copy controls
pass. Cross-cell drags remain an open failing regression: Base confines gestures
to the anchor cell, and the public API has no opt-out. Preserve the original
cross-row assertion until a reviewed table-selection integration restores it;
changing the expected result to the truncated cell would hide the defect.

- [ANSI projection tests](src/ansi/tests.rs) cover palettes, resets, hostile and
  truncated controls, Unicode/cumulative updates, source/theme cache reuse and
  basic/indexed/RGB plus dim contrast. Retained controls test all eight product
  presets in both appearance modes across the six payload surfaces, and a mounted
  text leaf recoloring through a dark/light switch. ANSI cases in
  [retained controls](src/controls/retained_text.rs) and
  [Markdown tests](src/markdown/tests.rs) exercise real visible drag Copy, exact
  source SelectAll and indexed/selection-fallback foreground painting.
- [Markdown tests](src/markdown/tests.rs),
  [reference tests](src/markdown/references/tests.rs),
  [HTML literal tests](src/markdown/html_literals/tests.rs)
  [list selection paint tests](src/markdown/tests/selection_lists.rs),
  [table range/word Copy tests](src/markdown/tests/table_copy.rs)
  and [update tests](src/markdown/updates/tests.rs) cover
  rendered structure, exact source Copy and cumulative/definition changes.
- [Rendered anchor tests](src/markdown/anchors/tests/rendered.rs)
  exercise short/chunked previews, encoded fragments and file/browser routing.
- [Control tests](src/controls) are wired explicitly by
  the facade: retained literal/Markdown state, real text width, viewport work and
  chunk geometry. [Document tests](src/document/tests.rs)
  cover immutable request identity.
- [Viewport index tests](src/retained_text/viewport/index/tests.rs)
  and [constraint tests](src/retained_text/viewport/tests.rs)
  cover original bytes and shaped geometry. Native font containment belongs to
  [ui-theme's targets](../ui-theme/README.md), not these virtual fixtures.

The [root README](../../README.md) is command authority:

```sh
cargo check -p octarium-ui-text --all-targets --locked --offline
cargo test -p octarium-ui-text --lib --locked --offline -- --test-threads=1
```

Historical Markdown receipts apply to their recorded source only. Current preview
navigation explicitly leaves quote-contained heading observation and cross-file
fragments outside its accepted path; preserve the exact-target fallback. Virtual
Copy/layout/work counters do not prove system clipboard, compositor pixels or
native frame rate. Preview archive status is not complete preview acceptance.

## Safe paint diagnostics

`instrumentation::install_logger` explicitly installs an optional GPUI Global.
`Prepared::new` captures its clone with `try_global`; paint uses that retained
handle and does not invent a Window-to-App lookup. Missing injection is safe.
Actual glyph/emoji failures are counted and emitted through an advisory-limited
owner schema, never glyph identity/text/error strings or successful frame INFO.
