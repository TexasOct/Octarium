# Conversational Markdown contract

[UI contracts](README.md) · [Spec index](../README.md)

## Current NSH interpretation

Current rendering APIs and known gaps are owned by
[ui-text](../../../ui/ui-text/README.md), with row routing in
[ui-message](../../../ui/ui-message/README.md) and file custody in
[ui-files](../../../ui/ui-files/README.md). The adopted
[file-presentation contract](file-presentation-contract.md) distinguishes normal
highlighted code from rendered documents: using a rich `Document` or syntax
renderer internally does not create a Preview mode for ordinary code files.
Only Markdown and separately approved renderable formats need that switch.

The sections below preserve the **historical GPUI implementation and evidence
record**. GPUI signatures, registry versions/checksums, MaterialTokens, stock
Root/selection recipes, removed test targets and AppView/FilesSurface navigation
are not current NSH integration instructions. Their original-source identity,
safe-link/literal fallback, bounded image admission, canonical navigation and
state-retention requirements remain applicable; modern styling follows the
current [UI contracts](README.md), not the old painter's geometry APIs.

Current NSH selection copies visible text; exact payload Copy is a separate
`TextDocument::copy_source` action. Do not claim Markdown-source drag/SelectAll
serialization is already implemented. Native Markdown image syntax remains
literal; asynchronous authorized local-image and Files heading/link adapters
remain gaps, not completed behavior inferred from the historical examples.
The current Files preview keeps links inactive. Required rendered-file behavior
and source/preview retention are tracked by
[UI-FIL-03/05](../../plans/11-06-nsh-ui-migration/ui-development-backlog.md#files);
conversation reading/copy validation is tracked by UI-SES-03 in the same backlog.
Native focus, clipboard, selection and pixels require current evidence; none of
the following GPUI counts or commands establishes that acceptance.

## Scope and entry points

Apply this contract to the retained Markdown adapter in `ui/ui-text/src/markdown.rs` and its `ui/ui-text/src/markdown/` children, plus conversational text routing. `ui/ui-message/src/rows.rs::prose_row_with_images` renders assistant prose through the Markdown adapter. User messages render literal, selectable text (including Markdown punctuation and original line breaks), retaining their existing bubble and image gallery. Strictly valid assistant-authored JSON also uses literal selectable text. `ui/ui-message/src/information/sections.rs` admits only `ContentKind::Text` with Markdown syntax; JSON, incomplete JSON, terminal, source code and actual Thinking keep their literal selection paths.

The presentation, provenance, source navigation and scroller owners retain their existing contracts. Markdown does not decode protocol records or mutate normalized source data.

## Signatures

```rust
render(id: impl Into<String>, text: &str, tokens: &theme::MaterialTokens,
       mono: gpui_kit::SharedString) -> impl gpui_kit::IntoElement
has_markdown_structure(input: &str) -> bool
```

Use the locked Base `TextView` parser, rich inline flow, source selection and link callback. Adapt verified component omissions with Markdown AST extensions. Do not reintroduce a line scanner for Markdown nesting, delimiters or fences.

The current resolved dependency boundary is GPUI Kit/Base 0.7.0 and gpui-pre 0.3.7. Base comes from crates.io under the existing Cargo constraints. The user explicitly removed the repository-local patch and `vendor/gpui-base`; preserve that decision when addressing parser limitations. Heading refinement uses `with_heading`; Root automatically hosts overlays after initialization before window creation. Do not mount removed manual dialog layers.

Verify the dependency source with `cargo metadata --locked --format-version 1` and `cargo tree --locked -i gpui-base`. The Base package must have version `0.7.0`, source `registry+https://github.com/rust-lang/crates.io-index` and a manifest under the Cargo registry, with no local override. Its lock checksum is `64bb52b29a8dcdc8d3f595b8b0839c076f237572ab601ba4577d3da8ae085728`. Do not restore a path/Git fork or edit the downloaded registry package to make tests pass. Dependency upgrades and replacement renderers require separate scope.

The registry-only diagnosis through 2026-10-07 retained three failing regressions: `append_retains_previously_committed_reference_targets`, `production_references_resolve_in_heading_list_and_incremental_updates` and `unsupported_html_images_and_math_remain_literal_and_copy_exactly`. Keep their original assertions intact. Application-owned repairs use public extensions while preserving registry packages. Historical raw logs and source-bound receipts remain in the external cleanup backup. The accepted 2026-10-08 v4 source passed unchanged originals17, Markdown79 and library785; these historical results do not establish current acceptance. Earlier v2/v3 receipts retain their predecessor scope.

## Source and identity contracts

Keep the original UTF-8 source authoritative. Source selection must preserve escapes, tabs, code indentation, Unicode, link destinations and incomplete fragments. A new cumulative value and a newly mounted settled/history value must display the same content.

Partial selections wholly inside a rendered table copy only the selected visible text, without synthesized pipes, alignment rows or padding for unselected cells. Cover both pointer drags and double-click word selection: the latter's Plain-text override is already the selected word, not a table envelope. Document SelectAll and explicit payload/source Copy still return the original Markdown bytes. Selection backgrounds must paint above opaque inline-code backgrounds and below glyphs.

Independent main/child reading panes must not participate in a sibling's drag selection. The shared `octarium_component::selection::PaneSelection` recipe isolates registered participants while respecting stock Root's dialog/sheet scopes and preserving first-press activation.

Explicit Copy controls use the shared `octarium_component::clipboard::CopyButton`: after submitting source to GPUI's synchronous clipboard API, show a success-colored Check in the same icon slot for one second. Repeated activation restarts that second; missing sources remain disabled. The API has no OS write-success result, so this feedback does not claim independent system-clipboard verification.

Scope rich-text identities beneath the retained `DisplayKey` row and a distinct prose-block identity. Nested list/code/selectable elements must have distinct ancestor scopes. Numeric source indexes remain navigation locations rather than disclosure owners. Token updates do not reformat committed presentation payloads.

A source interval selected across surrounding paragraphs must also highlight fully enclosed list text. Application-owned list fragments inherit that coverage as paint-only range highlights, without contributing duplicate Copy participants. Document SelectAll supplies the same coverage to mounted chunk fragments. Clearing selection, changing the source and switching pane scopes must retire inherited highlights.

Reference definitions belong to the whole Markdown document. Any fragment adapter for a heading or list item must retain definition resolution and original selection bytes. Accessible labels and outer bounds alone do not prove that the correct glyphs were rendered or copied.

Test both cumulative source replacement and actual `TextViewState::push_str`. Earlier committed reference definitions must remain activatable after append. Render code from the maintained AST value so list/quote container syntax does not become code indentation or glyphs.

## Link and literal fallback matrix

| Input | Required behavior |
| --- | --- |
| Verified HTTP/HTTPS target | Render its label; activate through the OS URL API |
| Nonempty mailto target | Render its label; activate the mail URL |
| Local/relative/absolute file target | Open directly through the retained file-navigation sink; files outside the workspace also open, with a nonblocking information notice; unavailable hosts retain the original target and Copy fallback |
| Fragment target | Render its label and preserve the original target in the explicit Copy fallback |
| File, JavaScript, data or unknown scheme; target with controls | Never invoke OS navigation; preserve the target in the explicit fallback |
| Standalone local image paragraph with an injected image reader | Render a verified, asynchronously decoded raster with responsive width and a height cap; activation uses the existing file host |
| HTML, remote images, mixed prose/image syntax, or unsupported math | Retain readable literal source without constructing executable HTML or loading remote resources |
| Mermaid fence | Show original code; never execute or evaluate it |
| Incomplete inline/fence/list source | Remain readable and selectable; never panic |

Local link fallback does not resolve filesystem paths. The file host authorizes explicit external targets; preserve the exact original target on Copy.

## Styling and geometry

Use `MaterialTokens` for foreground, secondary text, links, selection, borders and code surfaces, with project typography and spacing tokens. Keep assistant prose unboxed and user bubbles aligned and capped through their existing row owner. The shared reading column remains at most `SESSION_CONTENT_MAX_WIDTH`.

`markdown::PARAGRAPH_GAP_REMS` supplies the paragraph gap, chunk-stack gap and
`chunk_layout::TextMetrics::paragraph_gap_rems`. It is `1.25rem` (20 px at a
16 px rem), one Markdown body line. `markdown::BODY_TYPOGRAPHY` uses `BODY_MEDIUM`
at 14 px / 20 px: the previous 12 px leading is halved to 6 px, and the block
gap is reduced by the same 6 px from 26 px to 20 px.
Rich tool output retains its secondary font size with the same 20 px line height.
All six Markdown heading tokens resolve from the actual document body token,
including tool output: font size is `body.size * [24,20,18,16,15,14] / 14`
and line height is `body.line_height * [32,28,26,24,22,20] / 20` for H1–H6.
Ordinary, reference, literal HTML and nested-list headings share this resolver.
Pass the document body explicitly; inherited heading typography must never be
scaled again. Thus the default 14/20 body yields headings 24/32 through 14/20,
while tool output at 12/20 scales heading fonts and retains the same leading.
No settings UI is required by this contract; future body-token changes reflow
existing documents. The reading-column cap remains 760 px.
Code uses BODY_SMALL unless the resolved body font is smaller, in which case
it uses that body's size and line height. Chunk layout keys include all six
heading sizes and line heights, the resolved body/code metrics and font families.
A metric change retires measured heights to estimates until real content is
laid out under the new key; estimates are never promoted as measurements.
Keep these consumers
together when tuning spacing so chunk boundaries match the document and cached
heights use the same geometry. Scroll fixtures derive their gap from the metrics.

At 400 and 1200 px in both themes, long URLs and inline/fenced code must wrap or remain inside an intentional local scroll region. Tables may scroll internally below their column floor. Verify the mask and actual horizontal scrolling; measuring only the full-width outer element does not establish containment.

## Verified local Markdown images

The optional `FileOpenHost::images` capability is supplied by the file policy
factory, not inferred from a navigation callback. Native composition resolves
image targets against the session workspace or Markdown file's directory and
reads through Backend's verified handles. Absolute local targets use the same
explicit-external-file authority as file tabs. Renderers never reopen a path or
pass a filesystem URI to GPUI. HTTP/data/file/custom schemes remain literal;
there is no automatic remote image request.

A maintained AST paragraph containing exactly one Image or ImageReference can
become an image block. Definitions still come from the whole document. Mixed
inline prose/images and unsupported inputs retain their original literal path.
Normal block layout is intentional: pinned Base measures native inline objects
with MaxContent, which does not provide the actual reading-column width.

Decode off the UI thread from at most 32 MiB of verified encoded bytes. Allow
PNG/JPEG/WebP/GIF/BMP/TIFF, at most 16 megapixels and 32768 pixels per axis, with
a decoder allocation budget. Display the first frame only. Pending and failed
images preserve readable original syntax; errors are visible beside it. Ready
images use the intrinsic aspect ratio, never exceed the content width or upscale
past the intrinsic width, and cap the default height at 32 rem with Contain.
Pointer, Enter and Space activation open the original target through the file
host. Whole-document Source Copy still returns the exact Markdown bytes.

Each image has an owner/target/reader-identity keyed lease. Repaints and resizes
reuse pixels; unmounting or replacing the visible block releases its task and
raster. No App-global permanent image cache is introduced. File tabs separately
track disk changes through their existing stat/reload lifecycle; an inline image
is a snapshot for the lifetime of its mounted block, not a live filesystem watch.

Regression tests: `markdown::images`, `image::tests`,
`retained_markdown_image_uses_session_loader_and_preserves_source`, and Desktop's
`file_images` target. Virtual-window geometry/Copy/activation evidence does not
establish native compositor pixels.

## Native font containment

`MappedTextView` inherits `theme::typography::MARKDOWN_FONT_FAMILY` together
with the Markdown-specific body size and line height. On macOS this family is `Helvetica Neue`;
other platforms retain `.SystemUIFont`. The macOS choice compensates for the
pinned mixed-flow wrapper's isolated-character estimates without changing Base,
the source, the Markdown AST or code fonts. It is a typography mitigation for
the reproduced overflow, not a change to Base's wrapping algorithm.

CoreText can give `.SystemUIFont` mixed CJK/Latin fragments a larger shaped width
than the sum of isolated characters. The saved Stream paragraph reproduced
54.5 px overflow at an 848 px text width. Disabling `kern` did not change that
result. With the configured body family, the same paragraph remains contained
at 848, 836, 576, 406 and 296 px, including restoration to 848 px. Do not infer
the precise CoreText cause from this comparison.

The default `TestAppContext` uses `NoopTextSystem`, which concealed the mismatch.
The `native_markdown_width` target uses `harness = false` so macOS platform
construction runs on the process main thread, then injects its text system into
`TestAppContext::build_with_text_system`. Rendering still uses virtual
`TestWindow`, stock Root and the existing registry TextView. No desktop window
or system clipboard is involved. Its non-macOS branch reports that CoreText
verification does not apply.

| Observation | Required interpretation |
| --- | --- |
| Noop geometry passes | Virtual layout evidence; native font containment remains separate |
| Native stock TextView contains the exact saved paragraph | The configured family passes the pinned mixed-flow case |
| Production root resolves another family | Adapter regression, even if the native stock fixture passes |
| Source Copy differs after resize | Source/selection regression; width containment alone is insufficient |
| Deliberately overwide layout remains contained | The paint observation is ineffective and must be repaired |

Run both controls:

```sh
cargo test -p octarium-ui-theme --test native_markdown_width --locked --offline
cargo test -p octarium-ui-text --lib original_screenshot_paragraph_reflows_and_copies_without_source_changes --locked --offline -- --test-threads=1
```

The private adapter regression checks resolved font/size/width, painted ordinary
and code runs, and complete Source Copy after resizing in both appearances.
The native target checks the original, reduced, plain and mixed-punctuation
inputs, plus an actual overwide negative control. Retain the exact original
fixture bytes and the existing selection, table-wheel, chunk and scroll-anchor
regressions. Neither target establishes native desktop pixels or all scripts'
font behavior. Keep production module visibility private; do not retain the
temporary diagnostic executable's widened module access in product source.

## Required regressions

Test paragraphs, soft/hard breaks, inline code, strong/emphasis/strike, formatted headings, inline and reference links, autolinks/local targets, ordered starts, nested/multiline lists, quotes, rules, labelled longer/tilde fences, incomplete streams, GFM tables and tasks. Cover literal HTML/images/math, authored JSON and typed excluded output.

Use real GPUI frames and activation. Select and Copy the production renderer as well as managed Base state. Click the actual fallback link and its Copy control. Cover repeated source blocks, both themes/widths, painted bounds, table scrolling and incremental-to-settled updates. Keep the existing panel/selection/streaming and virtualization tests intact. Current acceptance uses Rust TestAppContext and its returned VisualTestContext with TestPlatform and stock Root initialized in ordinary order. Actual desktop/compositor windows, system clipboard and Python UI drivers are excluded. Historical native observations retain their own provenance; virtual-window evidence does not establish OS accessibility, pixels or native event bridging.

## Wrong and correct

```rust
// Wrong: sibling blocks reuse the same retained selection scope.
for block in &message.blocks {
    if let ContentBlock::Text(text) = block {
        body = body.child(render("prose", text, tokens, mono.clone()));
    }
}

// Correct: the row supplies DisplayKey; each prose block supplies its own scope.
for (block_index, block) in message.blocks.iter().enumerate() {
    if let ContentBlock::Text(text) = block {
        body = body.child(div().id(("session-message-block", block_index))
            .child(render("prose", text, tokens, mono.clone())));
    }
}
```

An element label containing the expected source is useful for navigation and accessibility. It does not replace selection/Copy assertions or a visual inspection of rendered text.

## Pinned registry Markdown extension boundary

### 1. Scope and trigger

Apply this boundary when diagnosing references, append parsing, literal HTML or public plugin behavior under Base0.7.0. Distinguish application policy, pointer geometry and parser/context ownership before editing adapters. Registry/package/cache changes and dependency upgrades require a separate approved scope.

### 2. Signatures

Public `MarkdownPlugin` includes `parse(&self, node: &markdown_ast::Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode>` and `render_inline(&self, node: &MarkdownNode, context: &InlineRenderContext, window: &mut Window, cx: &mut App) -> Option<InlineElement>`. `MarkdownExtensions::plugin` registers those callbacks; `block_parser`, `block_renderer` and `parser_revision` remain public. `MarkdownParseContext::{source, offset, node_source}` expose fragment source and node slices. Import through `gpui_kit::base`; an indirect Cargo dependency warning does not require a new direct dependency when this re-export is used.

### 3. Contracts and ownership

The inline plugin exists, but it sees only nodes the maintained converter dispatches to it. Recognized paired HTML formatting tags may be grouped before that dispatch, removing their delimiters from the plugin's input. Do not infer literal coverage from successful handling of a different tag such as `span`.

In the pinned package, Markdown conversion updates a fresh local `NodeContext`, while rendering uses the retained `ParsedContent.node_cx`; the converted context is not transferred by `parse_content`. Appended-fragment parsing can omit earlier definitions and emit bracket syntax as text. These contexts and parsed document internals are private. `on_link_click` receives an already resolved or empty target, without the reference identifier; it cannot repair the parser context. An ordinary custom LinkReference plugin cannot restore a reference node the append parser never emits.

Keep original source, Source/Plain Copy, unfinished-input behavior, selection mapping and retained identities authoritative. Switching to MDX changes parsing semantics; complete-tag success does not authorize adopting it for CommonMark streams.

### 4. Validation and errors

| Observation | Required interpretation |
| --- | --- |
| Stock/configured reference callbacks both receive an empty target | Parser/context evidence; preserve the original failed activation assertion |
| Same painted center opens a direct link but not a reference | Excludes missed clicks for that control, without claiming general pointer correctness |
| Source Copy is exact while Plain Copy drops paired tag delimiters | Literal display contract remains failed |
| Plugin sees span/math nodes but no paired b-tag nodes | Partial plugin coverage; investigate pre-plugin grouping |
| Append source is exact but bracket syntax remains literal | Source preservation passes; reference resolution remains failed |
| MDX retains complete tags but malformed replacement keeps the previous document | Reject the substitution as an unfinished-source/Source Copy regression |
| Diagnostic assertions pass by describing observed defects | Diagnostic result only; product acceptance remains failed |

### 5. Good, base and bad cases

Good: compare stock and configured managed TextView controls, record callback targets, use actual text geometry and retain exact original Source Copy. Base: a direct-link control confirms the same pointer path before attributing an empty reference target to parsing. Bad: flatten source, replace the general paragraph renderer, patch private registry internals or switch syntax modes to turn one fixture green while breaking streaming.

### 6. Required executed checks

Use `cargo test -p octarium-ui-text --lib markdown::tests:: --locked --offline -- --test-threads=1` as the original regression loop. Keep all17 original tests and exact failures intact. Minimal controls may isolate stock/configured/plugin behavior, but their pass count must remain separate. Verify actual `TextViewState::push_str`, cumulative replacement, complete/unfinished literal inputs, callback targets, current painted bounds and Source/Plain Copy. Remove temporary probes after retaining their source and raw results.

Verify host-filtered metadata separately from all-platform offline metadata. An uncached dependency failure remains a raw failed metadata command. Preserve dependency source fingerprints and shared staging. If raw index stat-cache bytes change while logical/staged entries remain equal, record both snapshots and the exact field exception; do not claim byte-identical preservation or infer its writer.

### 7. Wrong versus correct

Wrong: declare inline plugins absent, assume they receive every inline syntax node, equate exact Source Copy with readable literal display, or count defect-describing diagnostics as repaired acceptance. Correct: inspect the public trait and actual converter order, compare stock/configured controls, preserve each separate contract and retain the failed original loop until a supported repair is verified.

## Application-owned document reference compensation

The private `references`, `html_literals`, `mapped_view` and `updates` modules adapt verified omissions through public Base extensions. Retain the maintained Markdown AST, the original source and the general renderer. Definitions belong to one document store; canonical labels keep the first definition's URL and title. Both reference and literal blocks consume that store. Cumulative replacements reuse document state and call public `TextViewState::set_text`; direct `push_str` controls remain separate. The parser revision reserves its low bits for literal mode and image capability with `revision.wrapping_mul(4) | (u64::from(has_images) << 1) | u64::from(literal)`. This reparses an already mounted document when an image reader becomes available.

`references::resolved_references(node, source, definitions)` supplements missing reference nodes only inside an eligible maintained paragraph or heading. Emitted LinkReference identifier and end positions bound the corresponding candidate. Label bracket matching skips InlineCode, Html, Image, ImageReference, InlineMath and existing direct-link intervals collected from the AST. Brackets inside such intervals are content, so ``[`a]b`][r]`` must preserve and display `a]b`.

A missing outer candidate must not surround an emitted Link or LinkReference. After rejecting it, advance inside the label so an eligible inner reference remains discoverable. Advancing directly beyond the outer closing bracket loses the inner reference's activation. For `[outer [inner][i]][o]`, the maintained parser determines the remaining outer text and any separate `[o]` shortcut; the inner link must retain the `i` target. Do not infer visible output by stripping all outer delimiters.

An unclosed candidate is also local. A missing closing bracket must not terminate compensation for the whole paragraph or suppress a later emitted inner reference. `prefix [unclosed [inner][i] suffix` must retain the `i` activation when its definition exists. Precompute opaque-aware and raw bracket pairs once per inline span, process escapes in order and bound raw-label reads to1000 characters. Failed outer/second labels must advance locally;128 unfinished prefixes must not cause repeated whole-suffix scans.

| Input or transition | Required result |
| --- | --- |
| Code containing `]` inside an ordinary or mixed HTML reference label | Code character retained, reference target correct, precise Source/Plain range Copy |
| Missing outer reference surrounding an existing inner direct link | Inner direct target retained; no outer-target override |
| Missing outer reference surrounding an emitted inner reference link | Reject outer compensation, continue discovering the inner reference, retain its target |
| Unclosed outer candidate before an emitted inner reference | Continue beyond the failed candidate; retain actual inner activation and exact Source/Plain Copy |
| Paired HTML beside a reference | Literal delimiters retained and shared reference definitions resolved |
| Full or partial selection after updates | Original source bytes and semantic Plain text remain distinct and exact |

Run `cargo test -p octarium-ui-text --lib reference_label_ast_boundaries --locked --offline -- --test-threads=1` for these six ordinary/mixed controls. They draw the public Markdown path with stock Root, click painted text, drag specific characters, and assert target plus range/document Source/Plain Copy. The full Markdown loop must also retain all17 original tests, direct append and cumulative-update controls, widths/themes and selection leases. Changing product source requires final-source gate receipts; pre-repair passing receipts retain their earlier scope.

Wrong: count raw brackets through code spans, recover an outer reference around an existing link, or reject an outer candidate by skipping its whole label. Correct: use maintained AST intervals and emitted reference bounds, reject invalid outer links and continue scanning for eligible inner references.

## Stream file-opening host

### 1. Scope and trigger

In the session transcript, click a Markdown file link, a recognized path in prose,
or a filename in inline code. A bare relative path in prose needs a file-like
final component or a valid line suffix; a slash alone is not enough. Inferred
links do not span Chinese sentence punctuation. When a path is ambiguous, use
an explicit Markdown destination or inline code. Auto-linking changes only the
reading projection, not the stored text or its Copy result. Tool path summaries, code blocks and
literal terminal/source/JSON message content keep their existing selection path.
In the interactive terminal, click an OSC 8 local file link or ⌘-click a bare
absolute path. Hover shows a pointing hand when the terminal can handle the
gesture, and pressing an OSC 8 link emphasizes its underline until release or
cancellation. Shift keeps local selection available over a link. A link stroke is
consumed by the grid and cannot fall back to the OS URL opener or PTY mouse
reporting. Relative terminal paths are not inferred from the project or current
shell directory.
For Pi launches with the Markdown transformer API, completed assistant messages
resolve explicit inline Markdown file-link destinations against the Pi session
cwd before rendering them as OSC 8 local file URIs. This changes presentation
only; no message text is rewritten on disk.

### 2. Signatures

`file_targets::parse_file_link(&str) -> Option<FileTarget>` preserves `original`,
parses positive `:line[:column]` on plain paths, and decodes local `file://` URI paths.
`FileOpenSink` is `Rc<dyn Fn(&FileTarget) -> bool>`; `FileOpenHost` pairs it with
the localized label. A true result means the host handled the activation rather
than leaving it to Copy fallback.

### 3. Contracts and ownership

The UI host rechecks the source session or terminal, its selected tab, and live
workspace authority before opening. Session-relative paths resolve from the
daemon's project root. Explicit links enter as absolute editor candidates.
`WorkspaceService::editor_file_id` returns a relative identity inside the workspace
or an absolute identity outside it. The existing file navigation opens a tab in
the source window, or focuses the existing canonical tab there, preserving dirty
buffers. External editors reuse the checked file operations scoped to the
canonical file's parent; navigator directory operations remain workspace-contained.

`WorkspaceFileId::new` remains relative-only. `from_absolute_path` represents explicit editor candidates; serialized editor/draft/dock/language keys additionally accept absolute paths. Canonical absolute external identities preserve distinct files with the same basename, dirty drafts and restored tabs. External language overrides follow the same editor resolver and retain exact canonical keys.

Activating a parsed local file target calls that host immediately, without an
Open file confirmation dialog. A refused or unavailable host retains the exact
target/Copy fallback. An explicitly opened external editor emits a localized
`FileOutsideWorkspace` information toast, with no confirmation or denial based
only on workspace location.

### 4. Validation and errors

Positive `:line` and `:line:column` suffixes identify the file and do not position
the cursor. Local file URIs accept an empty or `localhost` authority and decode
percent-escaped paths. Unsupported schemes, URI fragments/queries, invalid
locations and missing hosts retain the exact Copy fallback in the transcript.
HTTP/HTTPS/mail policy remains external. File access failures use the existing
editor error handling; an outside-workspace location alone is informational.

### 5. Good, base and bad cases

`/project/src/go.mod:1` directly opens `src/go.mod` through that project service. Reopening a loaded dirty file reuses its editor. A stale workspace/closed-owner sink must not open a replacement project's relative file. Refused targets retain their exact suffix on Copy. Read/edit/write path summaries remain informational, with no separate Open file control.

### 6. Required executed checks

Run `cargo test -p octarium-ui-app --lib file_controls --locked --offline -- --test-threads=1` and `cargo test -p octarium-ui-sessions --lib retained_markdown_file_link --locked --offline -- --test-threads=1`. Use actual stock Root links/buttons and observe FilesSurface/dock, editor identity, dirty text, Copy and immediate keyboard input. Include saved-slot explicit selection, passive restore, mixed reference, relative/absolute/location targets, external-file information notices, distinct same-name files, stale/closed owners and invalid paths. Backend `explicit_external_file_opens_saves_and_restores_without_widening_the_tree` verifies external load/save/conflict, foreign-owner refusal, recreation and dock restoration; `external_editor_language_patch_roundtrips_in_its_owning_workspace` verifies persisted language keys. Final-source original17, Markdown, related panel/selection and all-target gates remain required.

### 7. Wrong versus correct

Wrong: dispatch from a Root overlay assuming sibling SessionPanel/AppView action ancestry, re-enter a held Window with synchronous update_in, recreate an editor to focus it, or treat passive restoration as explicit selection. Correct: use WeakEntity::update with the callback-supplied Window, retain existing asynchronous update_in where appropriate, carry opening intent and test the actual click-to-editor path.

## Markdown file preview navigation

The retained file editor uses the shared centered 760 px reading-column recipe.
Preview HTTP/HTTPS/mail links retain the shared external URL policy. Local links
resolve from the source file's directory through the AppView file host, which
checks the window, selected owner, exact current editor, mounted Dock registration
and close cutoff before using FilesSurface's existing asynchronous resolver.

Preview TOC links to top-level headings and headings in lists (including nested
lists) use AST text labels, lowercase slugs,
whitespace replaced with hyphens, punctuation removed, and numeric suffixes for
duplicate slugs. Unicode letters remain intact. The document index retains source
offsets, so navigation can materialize an offscreen destination chunk and scroll
the owning preview to its actual heading bounds. It does not alter source text or
the retained source editor's selection and undo history. Fragment lookup decodes
percent escapes once with strict escape and UTF-8 validation; `+` stays literal.
Malformed escapes, invalid UTF-8, decoded control characters, unknown fragments,
headings inside quotes and cross-file fragments retain the exact-target Copy
fallback. Conversation fragments retain the existing fallback policy.

Quote descendants currently lack heading observation bounds. Cross-file fragment
navigation requires carrying a request identity and fragment through asynchronous
file resolution/alias completion, then validating the destination resource and
activating its retained preview. The current FilesSurface selection event exposes
the canonical resource, without the originating link request or fragment; the
preview host therefore continues to refuse such targets before opening a file.

Regression controls live in `ui-text/src/markdown/anchors/tests.rs` and
`ui-app/src/app/tests/selected_controls/file_controls.rs`: real short/chunked heading activation,
file-versus-browser routing, centered width, sibling-file Dock opening and refusal
after the owning AppView starts closing. The retained Files preview regression
continues to cover draft text, source selection, scroll and undo across toggles.
