# Conversational Markdown contract

## Scope and entry points

Apply this contract to `src/ui/sessions/panel/markdown.rs` and conversational text routing. `rows.rs::message_row` renders ordinary user/assistant prose through the Markdown adapter. Strictly valid authored JSON uses literal selectable text. `information/sections.rs` admits only `ContentKind::Text` with Markdown syntax; JSON, incomplete JSON, terminal, source code and actual Thinking keep their literal selection paths.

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

Registry-only verification retains three failing regressions: `append_retains_previously_committed_reference_targets`, `production_references_resolve_in_heading_list_and_incremental_updates` and `unsupported_html_images_and_math_remain_literal_and_copy_exactly`. They cover reference context/document definitions and inline HTML/plugin ordering previously changed by the removed patch. Keep their assertions intact and report Markdown acceptance as unfinished; successful compilation does not prove these behaviors. Historical evidence is in `.trellis/tasks/archive/2026-10/09-27-polish-m3-session-stream/research/execution-logs/base-registry-removal` and `base-registry-check`. Current stock/configured/geometry/append/MDX controls are recorded in `.trellis/tasks/10-04-markdown-rendering-goal/research/registry-boundary-diagnosis-2026-10-07.md`.

## Source and identity contracts

Keep the original UTF-8 source authoritative. Source selection must preserve escapes, tabs, code indentation, Unicode, link destinations and incomplete fragments. A new cumulative value and a newly mounted settled/history value must display the same content.

Scope rich-text identities beneath the retained `DisplayKey` row and a distinct prose-block identity. Nested list/code/selectable elements must have distinct ancestor scopes. Numeric source indexes remain navigation locations rather than disclosure owners. Token updates do not reformat committed presentation payloads.

Reference definitions belong to the whole Markdown document. Any fragment adapter for a heading or list item must retain definition resolution and original selection bytes. Accessible labels and outer bounds alone do not prove that the correct glyphs were rendered or copied.

Test both cumulative source replacement and actual `TextViewState::push_str`. Earlier committed reference definitions must remain activatable after append. Render code from the maintained AST value so list/quote container syntax does not become code indentation or glyphs.

## Link and literal fallback matrix

| Input | Required behavior |
| --- | --- |
| Verified HTTP/HTTPS target | Render its label; activate through the OS URL API |
| Nonempty mailto target | Render its label; activate the mail URL |
| Local/relative/absolute file or fragment target | Render its label; show the original target with an explicit Copy fallback unless a contained file-navigation sink is available |
| File, JavaScript, data or unknown scheme; target with controls | Never invoke OS navigation; preserve the target in the explicit fallback |
| HTML, image syntax or unsupported math | Retain readable literal source without constructing executable HTML or loading image resources |
| Mermaid fence | Show original code; never execute or evaluate it |
| Incomplete inline/fence/list source | Remain readable and selectable; never panic |

Local link fallback does not resolve filesystem paths or authorize files outside the workspace. Preserve the exact target on Copy.

## Styling and geometry

Use `MaterialTokens` for foreground, secondary text, links, selection, borders and code surfaces, with project typography and spacing tokens. Keep assistant prose unboxed and user bubbles aligned and capped through their existing row owner. The shared reading column remains at most `SESSION_CONTENT_MAX_WIDTH`.

At 400 and 1200 px in both themes, long URLs and inline/fenced code must wrap or remain inside an intentional local scroll region. Tables may scroll internally below their column floor. Verify the mask and actual horizontal scrolling; measuring only the full-width outer element does not establish containment.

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

Use `cargo test --locked --offline -j1 --lib ui::sessions::panel::markdown::tests:: -- --test-threads=1` as the original regression loop. Keep all17 original tests and exact failures intact. Minimal controls may isolate stock/configured/plugin behavior, but their pass count must remain separate. Verify actual `TextViewState::push_str`, cumulative replacement, complete/unfinished literal inputs, callback targets, current painted bounds and Source/Plain Copy. Remove temporary probes after retaining their source and raw results.

Verify host-filtered metadata separately from all-platform offline metadata. An uncached dependency failure remains a raw failed metadata command. Preserve dependency source fingerprints and shared staging. If raw index stat-cache bytes change while logical/staged entries remain equal, record both snapshots and the exact field exception; do not claim byte-identical preservation or infer its writer.

### 7. Wrong versus correct

Wrong: declare inline plugins absent, assume they receive every inline syntax node, equate exact Source Copy with readable literal display, or count defect-describing diagnostics as repaired acceptance. Correct: inspect the public trait and actual converter order, compare stock/configured controls, preserve each separate contract and retain the failed original loop until a supported repair is verified.
