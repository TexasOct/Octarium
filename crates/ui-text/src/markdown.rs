//! Conversational Markdown over the locked Base rich-text parser and selection model.
pub mod preview;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, ClickEvent, ClipboardItem, HighlightStyle,
    InteractiveElement as _, IntoElement, MouseButton, Overflow, ParentElement as _, RenderOnce,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    base::{
        ElementExt as _, InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode,
        MarkdownParseContext, MarkdownPlugin, SelectableText, SelectionFormat, TextSelectionHandle,
        TextSelectionRegistration, TextView, TextViewStyle, markdown_ast::Node,
    },
    canvas,
    component::{StyledExt as _, WindowExt as _},
    div, px, rems, size,
};

use crate::theme;

mod anchors;
pub(super) mod chunk_layout;
mod code;
mod file_targets;
mod html_literals;
mod images;
mod mapped_view;
mod references;
mod selection_bridge;
#[cfg(test)]
mod selection_tests;
mod table_copy;
#[cfg(test)]
mod tests;
mod text_layout;
mod updates;
pub use file_targets::{FileOpenHost, parse_file_target};
#[cfg(test)]
pub(super) use text_layout::{
    ShapedText, TextRoot, clear as clear_text_root_observations,
    recorded as text_root_observations, shape_lines as shape_text_lines,
};
pub type FileOpenSink = file_targets::FileOpenSink;
pub type FileTarget = file_targets::FileTarget;

// Halve the previous 12 px leading: 14 px text now uses a 20 px line height.
const BODY_TYPOGRAPHY: theme::TypeToken = theme::typography::BODY_MEDIUM;

/// Ordinary documents use the same interface zoom as controls, with unchanged
/// 14/20 default metrics at the product's 14px Root rem. Explicit custom
/// typography keeps its own policy; standard body/tool roles share UI zoom.
fn body_typography_at_rem(body: theme::TypeToken, rem: gpui_kit::Pixels) -> theme::TypeToken {
    if (body.size == BODY_TYPOGRAPHY.size && body.line_height == BODY_TYPOGRAPHY.line_height)
        || (body.size == theme::typography::BODY_SMALL.size
            && body.line_height == theme::typography::BODY_SMALL.line_height)
    {
        let scale = rem / theme::typography::DEFAULT_INTERFACE_REM;
        theme::TypeToken {
            size: body.size * scale,
            line_height: body.line_height * scale,
        }
    } else {
        body
    }
}
// One body line between blocks at the application's 16 px rem. Keep block
// spacing, chunk boundaries and cached height metrics in sync.
const PARAGRAPH_GAP_REMS: f32 = 1.25;

#[cfg(test)]
static DOCUMENT_STATE_REPLACEMENTS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static SOURCE_COMPARISONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static BLOCK_RENDER_VISITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static FRAGMENT_BUILDS: std::sync::Mutex<std::collections::BTreeMap<String, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
#[cfg(test)]
static EXTENSION_BUILDS: std::sync::Mutex<std::collections::BTreeMap<String, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
#[cfg(test)]
static DOCUMENT_SOURCE_COMPARISONS: std::sync::Mutex<std::collections::BTreeMap<String, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
#[cfg(test)]
pub(super) fn block_render_visits() -> usize {
    BLOCK_RENDER_VISITS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Test-only count of `fragment_with_definitions` results built (cache misses)
/// for one document owner.
#[cfg(test)]
pub(super) fn fragment_builds_for(owner: &str) -> usize {
    FRAGMENT_BUILDS
        .lock()
        .unwrap()
        .get(owner)
        .copied()
        .unwrap_or_default()
}

/// Test-only count of Markdown extension registries built for one document
/// owner.
#[cfg(test)]
pub(super) fn extension_builds_for(owner: &str) -> usize {
    EXTENSION_BUILDS
        .lock()
        .unwrap()
        .get(owner)
        .copied()
        .unwrap_or_default()
}
#[cfg(test)]
pub(super) fn source_comparisons() -> usize {
    SOURCE_COMPARISONS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Test-only count of Markdown document-state source replacements. Stable
/// content must stay at zero after warm-up; a real source change bumps it once.
#[cfg(test)]
pub(super) fn document_state_replacements() -> usize {
    DOCUMENT_STATE_REPLACEMENTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Test-only geometry of one windowed document, captured at render time from
/// the chunk layout the frame was built against. `current` marks a height
/// measured under the live layout key; a stale estimate reports `false`.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ChunkGeometry {
    pub(super) key_width: Option<f32>,
    pub(super) key_fingerprint: Option<u64>,
    pub(super) heights: Vec<Option<f32>>,
    pub(super) current: Vec<bool>,
    pub(super) visible: Vec<bool>,
}

#[cfg(test)]
static CHUNK_GEOMETRY: std::sync::Mutex<std::collections::BTreeMap<String, ChunkGeometry>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[cfg(test)]
pub(super) fn chunk_geometry_for(id: &str) -> Option<ChunkGeometry> {
    CHUNK_GEOMETRY.lock().unwrap().get(id).cloned()
}

#[cfg(test)]
fn record_chunk_geometry(owner: &str, layout: &chunk_layout::ChunkLayout) {
    let mut heights = Vec::with_capacity(layout.len());
    let mut current = Vec::with_capacity(layout.len());
    let mut visible = Vec::with_capacity(layout.len());
    for index in 0..layout.len() {
        heights.push(layout.height(index).map(f32::from));
        current.push(layout.is_current(index));
        visible.push(layout.is_visible(index));
    }
    CHUNK_GEOMETRY.lock().unwrap().insert(
        owner.to_owned(),
        ChunkGeometry {
            key_width: layout.key().map(|key| f32::from(key.width())),
            key_fingerprint: layout.key().map(chunk_layout::LayoutKey::fingerprint),
            heights,
            current,
            visible,
        },
    );
}

/// Ordinary output is eligible for rich text only after its owner excludes
/// JSON, terminal, source code and Thinking. Incomplete inline syntax is kept
/// readable by the maintained parser.
pub fn has_markdown_structure(input: &str) -> bool {
    input.contains(['`', '*', '_', '~', '[', '|', '@'])
        || input.contains("<http")
        || input.contains("<mailto:")
        || input.contains("https://")
        || input.contains("http://")
        || input.contains("www.")
        || input.lines().any(|line| {
            let line = line.trim();
            line.starts_with(['#', '>', '|'])
                || line.starts_with("- ")
                || line.starts_with("+ ")
                || (!line.is_empty() && line.chars().all(|c| c == '-' || c == '='))
                || line.split_once(['.', ')']).is_some_and(|(number, tail)| {
                    !number.is_empty()
                        && number.len() <= 9
                        && number.bytes().all(|byte| byte.is_ascii_digit())
                        && tail.starts_with(char::is_whitespace)
                })
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinkPolicy {
    External,
    CopyTarget,
}

fn link_policy(target: &str) -> LinkPolicy {
    // Reject controls and whitespace before scheme matching. In particular,
    // never hand file:, javascript:, data: or custom app schemes to the OS.
    if target.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return LinkPolicy::CopyTarget;
    }
    let Some((scheme, rest)) = target.split_once(':') else {
        return LinkPolicy::CopyTarget;
    };
    let external = match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => rest
            .strip_prefix("//")
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .is_some_and(|host| !host.is_empty() && !host.contains(['\\', '@'])),
        "mailto" => !rest.is_empty() && !rest.starts_with(['/', '\\']),
        _ => false,
    };
    if external {
        LinkPolicy::External
    } else {
        LinkPolicy::CopyTarget
    }
}

fn activate_link(target: &SharedString, event: &ClickEvent, window: &mut Window, cx: &mut App) {
    activate_link_with_file_host(target, event, None, window, cx);
}

fn activate_link_with_file_host(
    target: &SharedString,
    event: &ClickEvent,
    host: Option<FileOpenHost>,
    window: &mut Window,
    cx: &mut App,
) {
    let activate = match event {
        ClickEvent::Mouse(click) => {
            matches!(click.up.button, MouseButton::Left | MouseButton::Middle)
        }
        ClickEvent::Keyboard(_) => true,
        ClickEvent::Touch(click) => !click.long_press,
    };
    if !activate {
        return;
    }
    if let Some(host) = host {
        activate_target_with_file_host(target, Some(host), window, cx);
    } else {
        activate_target(target, window, cx);
    }
}

fn activate_target(target: &SharedString, window: &mut Window, cx: &mut App) {
    activate_target_with_file_host(target, None, window, cx);
}

fn activate_target_with_file_host(
    target: &SharedString,
    host: Option<FileOpenHost>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(fragment) = target.strip_prefix('#')
        && let Some(anchor) = host.as_ref().and_then(|host| host.anchor.as_ref())
        && anchor(fragment, cx)
    {
        return;
    }
    match link_policy(target) {
        LinkPolicy::External => cx.open_url(target),
        LinkPolicy::CopyTarget => {
            let target = target.clone();
            let open = host.zip(parse_file_target(&target));
            if let Some((host, file)) = &open
                && (host.open)(file, window, cx)
            {
                return;
            }
            window.open_dialog(cx, move |dialog, _, cx| {
                let copy = target.clone();
                octarium_component::dialog::surface(dialog, cx)
                    .title(target.clone())
                    .child(
                        div()
                            .id("markdown-link-target")
                            .test_support()
                            .aria_label(target.clone())
                            .min_w_0()
                            .w_full()
                            .child(SelectableText::new("target-selection", target.clone())),
                    )
                    .footer(
                        div()
                            .h_flex()
                            .justify_end()
                            .children(open.clone().map(|(host, target)| {
                                octarium_component::controls::button("markdown-open-file")
                                    .label(host.label.clone())
                                    .on_click(move |_, window, cx| {
                                        if (host.open)(&target, window, cx) {
                                            window.close_dialog(cx);
                                        }
                                    })
                            }))
                            .child(octarium_component::clipboard::CopyButton::new(
                                "markdown-copy-target",
                                Some(copy),
                                target.clone(),
                            )),
                    )
            });
        }
    }
}

fn copy_selection(_: &gpui_kit::base::input::Copy, window: &mut Window, cx: &mut App) {
    let selected = gpui_kit::base::TextSelection::selected_text(window, cx);
    if !selected.is_empty() {
        cx.write_to_clipboard(ClipboardItem::new_string(selected));
        cx.stop_propagation();
    }
}

/// Resolve headings from the document body, never from inherited heading text.
fn heading_typography(body: theme::TypeToken, level: u8) -> theme::TypeToken {
    let index = usize::from(level.clamp(1, 6) - 1);
    theme::TypeToken {
        size: body.size * ([24., 20., 18., 16., 15., 14.][index] / 14.),
        line_height: body.line_height * ([32., 28., 26., 24., 22., 20.][index] / 20.),
    }
}

fn code_typography(body: theme::TypeToken) -> theme::TypeToken {
    let scale = body.size / BODY_TYPOGRAPHY.size;
    if (body.line_height - BODY_TYPOGRAPHY.line_height * scale).abs() < px(0.001) {
        return theme::TypeToken {
            size: theme::typography::BODY_SMALL.size * scale,
            line_height: theme::typography::BODY_SMALL.line_height * scale,
        };
    }
    let secondary_scale = body.size / theme::typography::BODY_SMALL.size;
    if (body.line_height - theme::typography::BODY_SMALL.line_height * secondary_scale).abs()
        < px(0.001)
    {
        return body;
    }
    if body.size < theme::typography::BODY_SMALL.size {
        body
    } else {
        theme::typography::BODY_SMALL
    }
}

// The retained renderer (including nested code) and Base's rich-text fallback
// share one opaque inset recipe, separated by fill rather than an input frame.
// Do not clip this surface: selection and focused
// Copy remain owned by the text leaf, not by its decorative boundary.
fn code_surface(
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    typography: theme::TypeToken,
) -> gpui_kit::Div {
    let typography = code_typography(typography);
    div()
        .rounded(theme::shape::SURFACE)
        .border_0()
        .bg(tokens.surface_container)
        .px_3()
        .py_2()
        .font_family(mono)
        .text_color(tokens.on_surface)
        .text_size(typography.size)
        .line_height(typography.line_height)
}

fn text_style(
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    typography: theme::TypeToken,
) -> TextViewStyle {
    let mut code = code_surface(tokens, mono, typography);
    // Base retains the horizontal track at `max(viewport, sum of column floors)`.
    // Its authored cell widths snap separately from the summed track width; a
    // large number of narrow cells can therefore extend past the scroll range.
    // Keep Base's shared column floors. A negative one-pixel trailing margin
    // gives flex layout room to absorb per-cell rounding; cell padding keeps
    // the text inside the viewport, including the final column.
    // The track, horizontal padding, typography, and source mapping stay with Base.
    // A comparison grid, not another card: remove the perimeter and vertical
    // rules while keeping Base's horizontal row hairlines and column alignment.
    let mut table_surface = div().border_0().rounded_none().bg(tokens.surface);
    let mut table = table_surface.style().clone();
    table.overflow.x = Some(Overflow::Scroll);
    let mut table_head = div()
        .bg(tokens.surface_container)
        .text_color(tokens.on_surface_variant)
        .font_weight(gpui_kit::FontWeight::MEDIUM);
    let mut table_cell = div().border_r_0().py_2().mr(-px(1.));
    TextViewStyle::default()
        .with_foreground(tokens.on_surface)
        .with_muted_foreground(tokens.on_surface_variant)
        .with_link(tokens.primary)
        .with_selection(tokens.primary.alpha(0.22))
        .with_code_background(tokens.surface_container)
        .with_border(tokens.outline_variant)
        .with_dark(tokens.surface.l < tokens.on_surface.l)
        .with_paragraph_gap(rems(PARAGRAPH_GAP_REMS))
        .with_heading(move |level| {
            let heading = heading_typography(typography, level);
            gpui_kit::StyleRefinement::default()
                .text_size(heading.size)
                .line_height(heading.line_height)
        })
        .with_code_block(code.style().clone())
        .with_inline_code(HighlightStyle {
            background_color: Some(tokens.surface_container_low),
            ..Default::default()
        })
        .with_table(table)
        .with_table_head(table_head.style().clone())
        .with_table_cell(table_cell.style().clone())
}

/// HTML and images are source text, including their delimiters and targets.
/// The inline fallback participates in Base selection without constructing an
/// image element, loading resources, or interpreting HTML.
struct LiteralInline;
impl MarkdownPlugin for LiteralInline {
    fn name(&self) -> &str {
        "octarium-literal-inline"
    }
    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        matches!(
            node,
            Node::Html(_) | Node::Image(_) | Node::ImageReference(_) | Node::InlineMath(_)
        )
        .then(|| literal_node(self.name(), node, cx))
        .flatten()
    }
    fn render_inline(
        &self,
        _: &MarkdownNode,
        _: &InlineRenderContext,
        _: &mut Window,
        _: &mut App,
    ) -> Option<InlineElement> {
        None
    }
}

fn literal_node(name: &str, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
    let source = cx.node_source(node)?.to_owned();
    Some(
        MarkdownNode::new(name.to_owned(), SharedString::from(source.clone()))
            .text(source.clone())
            .markdown(source),
    )
}

#[derive(Clone)]
struct ListItem {
    marker: String,
    label: String,
    children: Vec<ListChild>,
}
#[derive(Clone)]
enum ListChild {
    Markdown {
        source: String,
        offset: usize,
        heading: bool,
    },
    Code {
        code: CodeContent,
        offset: usize,
    },
    List(Vec<ListItem>),
}

#[derive(Clone)]
struct CodeContent {
    value: SharedString,
    language: Option<String>,
}

fn code_content(node: &Node) -> Option<CodeContent> {
    let Node::Code(code) = node else { return None };
    Some(CodeContent {
        value: SharedString::from(code.value.clone()),
        language: code.lang.clone(),
    })
}

fn render_code(
    id: impl Into<SharedString>,
    code: &CodeContent,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    typography: theme::TypeToken,
    prepared: Option<&preview::PreparedPreview>,
) -> gpui_kit::Div {
    if code
        .language
        .as_deref()
        .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
        && let Some(prepared) = prepared
    {
        return prepared
            .render_with_appearance(&code.value, tokens.surface.l < tokens.on_surface.l);
    }
    let id: SharedString = id.into();
    code_surface(tokens, mono, typography)
        .v_flex()
        .w_full()
        .min_w_0()
        .children(code.language.as_ref().map(|language| {
            // Only the parser's real language is available here. Document keys
            // are identities, not filenames or diff statistics.
            div()
                .pb_1()
                .mb_2()
                .border_b_1()
                .border_color(tokens.outline_variant)
                .text_size(theme::typography::LABEL_SMALL.size)
                .line_height(theme::typography::LABEL_SMALL.line_height)
                .text_color(tokens.on_surface_variant)
                .child(language.clone())
        }))
        .child({
            let leaf = code::CodeText::new(
                id.to_string(),
                code.value.clone(),
                code.language.clone(),
                tokens.surface.l < tokens.on_surface.l,
            );
            // Observe the text's layout, excluding the decorative code inset.
            // Keep this probe out of production and preserve the retained leaf.
            #[cfg(test)]
            let leaf = div()
                .id(format!("{id}-text"))
                .test_support()
                .w_full()
                .min_w_0()
                .child(leaf);
            leaf
        })
}

type Definitions = std::sync::Arc<std::sync::Mutex<references::DocumentDefinitions>>;

fn definitions(source: &str) -> Definitions {
    std::sync::Arc::new(std::sync::Mutex::new(definition_sources(source)))
}

/// Target byte size for one rendered chunk. A chunk never splits a top-level
/// block, so a single oversized block still becomes its own chunk.
const CHUNK_TARGET_BYTES: usize = 6 * 1024;
/// Upper bound on top-level blocks per chunk, so many tiny blocks cannot make
/// one chunk as expensive as the whole document.
const CHUNK_MAX_BLOCKS: usize = 16;

/// Split a source at top-level block boundaries into contiguous ranges.
fn chunk_ranges(source_len: usize, boundaries: &[usize]) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    if boundaries.is_empty() {
        ranges.push(0..source_len);
        return ranges;
    }
    let mut chunk_start = 0usize;
    let mut chunk_bytes = 0usize;
    let mut chunk_blocks = 0usize;
    for (index, &block_start) in boundaries.iter().enumerate() {
        let block_end = boundaries.get(index + 1).copied().unwrap_or(source_len);
        let block_bytes = block_end.saturating_sub(block_start);
        if chunk_blocks > 0
            && (chunk_bytes + block_bytes > CHUNK_TARGET_BYTES || chunk_blocks >= CHUNK_MAX_BLOCKS)
        {
            ranges.push(chunk_start..block_start);
            chunk_start = block_start;
            chunk_bytes = 0;
            chunk_blocks = 0;
        }
        chunk_bytes += block_bytes;
        chunk_blocks += 1;
    }
    if chunk_start < source_len {
        ranges.push(chunk_start..source_len);
    }
    if ranges.is_empty() {
        ranges.push(0..source_len);
    }
    ranges
}

/// Parse once per source change: definitions plus the top-level block
/// boundaries the chunk plan is built from.
fn document_plan(source: &str) -> (references::DocumentDefinitions, Vec<std::ops::Range<usize>>) {
    let mut options = ::markdown::ParseOptions::gfm();
    options.constructs.math_text = true;
    options.constructs.math_flow = true;
    let mut definitions = references::DocumentDefinitions::default();
    let mut boundaries = Vec::new();
    fn collect(node: &Node, source: &str, out: &mut references::DocumentDefinitions) {
        if let Node::Definition(definition) = node {
            if let Some(position) = node.position()
                && let Some(value) = source.get(position.start.offset..position.end.offset)
            {
                out.insert(position.start.offset, value.to_owned(), definition);
            }
        } else if let Some(children) = node.children() {
            for child in children {
                collect(child, source, out);
            }
        }
    }
    if let Ok(root) = ::markdown::to_mdast(source, &options) {
        collect(&root, source, &mut definitions);
        if let Some(children) = root.children() {
            for child in children {
                if let Some(position) = child.position() {
                    boundaries.push(position.start.offset.min(source.len()));
                }
            }
        }
    }
    (definitions, chunk_ranges(source.len(), &boundaries))
}

fn definition_sources(source: &str) -> references::DocumentDefinitions {
    document_plan(source).0
}

fn definitions_revision(definitions: &Definitions) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hash = std::hash::DefaultHasher::new();
    if let Ok(definitions) = definitions.lock() {
        definitions.hash(&mut hash);
    }
    hash.finish()
}

#[derive(Clone)]
struct ListDocument {
    items: Vec<ListItem>,
}

fn fragment_with_definitions(source: &str, definitions: &Definitions) -> String {
    let mut fragment = source.to_owned();
    if let Ok(definitions) = definitions.lock() {
        for definition in definitions.values() {
            fragment.push_str("\n\n");
            fragment.push_str(definition);
        }
    }
    fragment
}

/// Per-document cache of `fragment_with_definitions` results.
///
/// A stable body keeps one `SharedString` allocation per block, so a nested
/// TextView hits its pointer-equality fast path instead of re-copying and
/// re-comparing the fragment on every repaint.
#[derive(Clone)]
struct FragmentCache {
    #[cfg(test)]
    owner: String,
    entries: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, SharedString>>>,
}

impl Default for FragmentCache {
    fn default() -> Self {
        Self {
            #[cfg(test)]
            owner: String::new(),
            entries: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        }
    }
}

impl FragmentCache {
    #[cfg(test)]
    fn for_owner(owner: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            ..Self::default()
        }
    }

    #[cfg(not(test))]
    fn for_owner(_owner: impl Into<String>) -> Self {
        Self::default()
    }

    fn fragment(&self, source: &str, definitions: &Definitions) -> SharedString {
        let mut entries = self.entries.lock().expect("fragment cache lock");
        if let Some(cached) = entries.get(source) {
            return cached.clone();
        }
        #[cfg(test)]
        {
            *FRAGMENT_BUILDS
                .lock()
                .unwrap()
                .entry(self.owner.clone())
                .or_default() += 1;
        }
        let built = SharedString::from(fragment_with_definitions(source, definitions));
        entries.insert(source.to_owned(), built.clone());
        built
    }

    fn clear(&self) {
        self.entries.lock().expect("fragment cache lock").clear();
    }
}

/// Shared captures for one document's Markdown renderers. The block renderers
/// are rebuilt each frame, but every nested TextView reuses the same fragment
/// cache and extension registry through this value.
#[derive(Clone)]
struct MarkdownRenderContext {
    prepared: Option<std::sync::Arc<preview::PreparedPreview>>,
    #[cfg(test)]
    owner: String,
    tokens: theme::MaterialTokens,
    mono: SharedString,
    typography: theme::TypeToken,
    definitions: Definitions,
    references: html_literals::ReferenceTargets,
    fragments: FragmentCache,
    file_host: Option<FileOpenHost>,
    anchors: Option<anchors::Anchors>,
    selection_owner: Option<selection_bridge::SelectionOwner>,
}

/// The outer registry owns the shared id-less registry. Its nested renderers
/// only borrow it weakly, so the registry cannot keep its own captures alive.
#[derive(Clone)]
enum NestedExtensions {
    Owned(std::sync::Arc<MarkdownExtensions>),
    Shared(std::sync::Weak<MarkdownExtensions>),
}

impl NestedExtensions {
    fn upgrade(&self) -> Option<std::sync::Arc<MarkdownExtensions>> {
        match self {
            Self::Owned(extensions) => Some(extensions.clone()),
            Self::Shared(extensions) => extensions.upgrade(),
        }
    }
}

fn document_extensions(
    id: Option<String>,
    literal: bool,
    revision: u64,
    context: &MarkdownRenderContext,
) -> MarkdownExtensions {
    let nested = std::sync::Arc::new_cyclic(|nested| {
        build_extensions(
            None,
            false,
            revision,
            context,
            NestedExtensions::Shared(nested.clone()),
        )
    });
    build_extensions(
        id,
        literal,
        revision,
        context,
        NestedExtensions::Owned(nested),
    )
}

fn list_items(node: &Node, cx: &MarkdownParseContext<'_>) -> Option<Vec<ListItem>> {
    let Node::List(list) = node else { return None };
    Some(
        list.children
            .iter()
            .enumerate()
            .filter_map(|(index, node)| {
                let Node::ListItem(item) = node else {
                    return None;
                };
                let marker = match item.checked {
                    Some(true) => "☑".to_owned(),
                    Some(false) => "☐".to_owned(),
                    None if list.ordered => format!("{}.", list.start.unwrap_or(1) + index as u32),
                    None => "•".to_owned(),
                };
                let children = item
                    .children
                    .iter()
                    .filter_map(|child| {
                        if matches!(child, Node::Definition(_)) {
                            None
                        } else if let Some(code) = code_content(child) {
                            Some(ListChild::Code {
                                code,
                                offset: cx.offset() + child.position()?.start.offset,
                            })
                        } else if let Some(items) = list_items(child, cx) {
                            Some(ListChild::List(items))
                        } else {
                            Some(ListChild::Markdown {
                                source: cx.node_source(child)?.to_owned(),
                                offset: cx.offset() + child.position()?.start.offset,
                                heading: matches!(child, Node::Heading(_)),
                            })
                        }
                    })
                    .collect();
                Some(ListItem {
                    marker,
                    label: inline_label(node),
                    children,
                })
            })
            .collect(),
    )
}

fn render_list(
    items: &[ListItem],
    context: &MarkdownRenderContext,
    nested: Option<&MarkdownExtensions>,
    depth: usize,
) -> gpui_kit::Div {
    let mut list = div().v_flex().min_w_0().w_full().gap(theme::spacing::XS);
    for (index, item) in items.iter().enumerate() {
        let mut content = div().v_flex().flex_1().min_w_0().gap(theme::spacing::XS);
        for (child_index, child) in item.children.iter().enumerate() {
            content = content.child(match child {
                ListChild::Code { code, offset } => render_code(
                    format!("list-code-{offset}"),
                    code,
                    &context.tokens,
                    context.mono.clone(),
                    context.typography,
                    context.prepared.as_deref(),
                )
                .into_any_element(),
                ListChild::Markdown {
                    source,
                    offset,
                    heading,
                } => {
                    let fragment = context.fragments.fragment(source, &context.definitions);
                    let view = FragmentView {
                        id: format!("list-content-{offset}"),
                        fragment,
                        context: context.clone(),
                        source_range: *offset..*offset + source.len(),
                        extensions: nested.cloned(),
                    };
                    let anchor = context.anchors.clone().filter(|_| *heading);
                    let offset = *offset;
                    div()
                        .id(format!("list-heading-{offset}"))
                        .test_support()
                        .min_w_0()
                        .w_full()
                        .on_prepaint(move |bounds, _, cx| {
                            if let Some(anchor) = &anchor {
                                anchor.prepaint(offset, bounds, cx);
                            }
                        })
                        .child(view)
                        .into_any_element()
                }
                ListChild::List(items) => div()
                    .id(("nested-list", child_index))
                    .test_support()
                    .min_w_0()
                    .w_full()
                    .child(render_list(items, context, nested, depth + 1))
                    .into_any_element(),
            });
        }
        list = list.child(
            div()
                .id(if depth == 0 {
                    format!("session-markdown-list-item-{index}")
                } else {
                    format!("session-markdown-nested-list-item-{depth}-{index}")
                })
                .test_support()
                .aria_label(item.label.clone())
                .h_flex()
                .items_start()
                .w_full()
                .min_w_0()
                .gap(theme::spacing::SM)
                .child(
                    div()
                        .id(if depth == 0 {
                            "markdown-list-marker".to_owned()
                        } else {
                            format!("markdown-nested-list-marker-{depth}")
                        })
                        .test_support()
                        .aria_label(item.marker.clone())
                        .flex_none()
                        .text_color(context.tokens.on_surface_variant)
                        .child(item.marker.clone()),
                )
                .child(content),
        );
    }
    list
}

/// Build the Markdown extension registry for one document.
///
/// Nested TextViews share `nested`, the id-less registry, so a list item or
/// heading does not rebuild its own parser configuration each frame.
fn build_extensions(
    id: Option<String>,
    literal: bool,
    revision: u64,
    context: &MarkdownRenderContext,
    nested: NestedExtensions,
) -> MarkdownExtensions {
    #[cfg(test)]
    {
        *EXTENSION_BUILDS
            .lock()
            .unwrap()
            .entry(context.owner.clone())
            .or_default() += 1;
    }
    let observe = id.is_some();
    #[cfg(test)]
    let parser_id = id.clone();
    let adapted_document_id = id.clone();
    let parser_context = context.clone();
    let html_context = context.clone();
    let reference_context = context.clone();
    let list_context = context.clone();
    let observed_context = context.clone();
    let list_nested = nested.clone();
    let diagram_context = context.clone();
    let image_host = context.file_host.clone();
    let has_images = image_host
        .as_ref()
        .is_some_and(|host| host.images.is_some());
    MarkdownExtensions::default()
        .plugin(LiteralInline)
        .block_parser(move |node, cx| {
            #[cfg(test)]
            if let Some(id) = &parser_id {
                updates::record_parse(id);
            }
            if literal {
                return literal_node("octarium-literal-block", node, cx);
            }
            if parser_context
                .file_host
                .as_ref()
                .is_some_and(|host| host.images.is_some())
                && let Some(image) = images::parse(node, cx, &parser_context.definitions)
            {
                return Some(image);
            }
            let index = block_positions_index(node, cx);
            // Quote descendants share the observed registry, but deliberately
            // have no top-level ordinal. They still need the common code leaf.
            // Observed top-level blocks keep their existing wrapper/identity.
            if (!observe || index.is_none())
                && let Some(code) = code_content(node)
            {
                let source = cx.node_source(node)?.to_owned();
                return Some(
                    MarkdownNode::new("octarium-file-code", code.clone())
                        .text(code.value)
                        .markdown(source),
                );
            }
            if observe && parser_context.anchors.is_some() && matches!(node, Node::Heading(_)) {
                let source = cx.node_source(node)?.to_owned();
                return Some(
                    MarkdownNode::new(
                        "octarium-observed-block",
                        ObservedBlock {
                            source_offset: cx.offset() + node.position()?.start.offset,
                            index: index?,
                            source: source.clone(),
                            label: inline_label(node),
                            definitions: parser_context.definitions.clone(),
                            code: code_content(node),
                        },
                    )
                    .text(source.clone())
                    .markdown(source),
                );
            }
            // HTML owns mixed blocks so its maintained multiline-code and Plain
            // range conventions remain explicit. Each block has one participant.
            if let Some(mut block) = html_literals::parse(node, cx, &parser_context.references) {
                if observe && matches!(node, Node::Heading(_)) {
                    let index = index?;
                    block.observed = Some((
                        format!(
                            "{}-markdown-{index}",
                            adapted_document_id.as_deref().unwrap_or("markdown")
                        ),
                        inline_label(node),
                    ));
                }
                let source = cx.node_source(node)?.to_owned();
                return Some(
                    MarkdownNode::new(html_literals::NAME, block.clone())
                        .text(block.text.clone())
                        .markdown(source),
                );
            }
            if let Some(mut block) = references::parse(node, cx, &parser_context.definitions) {
                if observe && matches!(node, Node::Heading(_)) {
                    let index = index?;
                    block.observed = Some((
                        format!(
                            "{}-markdown-{index}",
                            adapted_document_id.as_deref().unwrap_or("markdown")
                        ),
                        inline_label(node),
                    ));
                }
                let source = cx.node_source(node)?.to_owned();
                return Some(
                    MarkdownNode::new(references::NAME, block.clone())
                        .text(block.text.clone())
                        .markdown(source),
                );
            }
            let index = index?;
            if observe && matches!(node, Node::Heading(_) | Node::Code(_)) {
                let source = cx.node_source(node)?.to_owned();
                return Some(
                    MarkdownNode::new(
                        "octarium-observed-block",
                        ObservedBlock {
                            source_offset: cx.offset() + node.position()?.start.offset,
                            index,
                            source: source.clone(),
                            label: inline_label(node),
                            definitions: parser_context.definitions.clone(),
                            code: code_content(node),
                        },
                    )
                    .text(source.clone())
                    .markdown(source),
                );
            }
            if matches!(node, Node::Html(_) | Node::Math(_)) {
                return literal_node("octarium-literal-block", node, cx);
            }
            // Base 0.6.4 drops mdast List::start. Keep the maintained parser's
            // hierarchy and render its original ordinals at this seam.
            let items = list_items(node, cx)?;
            let source = cx.node_source(node)?.to_owned();
            Some(
                MarkdownNode::new("octarium-list", ListDocument { items })
                    .text(source.clone())
                    .markdown(source),
            )
        })
        .block_renderer(images::NAME, move |node, window, cx| {
            images::render(node, image_host.clone(), window, cx)
        })
        .block_renderer("octarium-file-code", move |node, _, _| {
            let code = node.data::<CodeContent>().expect("file code");
            if code
                .language
                .as_deref()
                .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
                && let Some(prepared) = &diagram_context.prepared
            {
                return prepared.render_with_appearance(
                    &code.value,
                    diagram_context.tokens.surface.l < diagram_context.tokens.on_surface.l,
                );
            }
            // Preserve Base's unobserved/quote surface: unlike the existing
            // observed/list recipe it never had a language-header row.
            code_surface(
                &diagram_context.tokens,
                diagram_context.mono.clone(),
                diagram_context.typography,
            )
            .w_full()
            .min_w_0()
            .relative()
            .child(code::CodeText::new(
                format!(
                    "file-code-{}",
                    node.source_range().map_or(0, |range| range.start)
                ),
                code.value.clone(),
                code.language.clone(),
                diagram_context.tokens.surface.l < diagram_context.tokens.on_surface.l,
            ))
        })
        .block_renderer(html_literals::NAME, move |node, _, _| {
            html_literals::render(
                node,
                &html_context.tokens,
                html_context.mono.clone(),
                SelectionFormat::Source,
                html_context.typography,
            )
        })
        .block_renderer(references::NAME, move |node, _, _| {
            references::render(
                node,
                &reference_context.tokens,
                reference_context.mono.clone(),
                SelectionFormat::Source,
                reference_context.typography,
            )
        })
        .block_renderer("octarium-literal-block", |node, _, _| {
            #[cfg(test)]
            BLOCK_RENDER_VISITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let id = format!(
                "literal-{}",
                node.source_range().map_or(0, |range| range.start)
            );
            div().min_w_0().w_full().child(super::retained_text::render(
                id,
                node.data::<SharedString>()
                    .expect("literal parser data")
                    .clone(),
            ))
        })
        .block_renderer("octarium-list", move |node, _, _| {
            #[cfg(test)]
            BLOCK_RENDER_VISITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let list = node.data::<ListDocument>().expect("list parser data");
            let nested = list_nested.upgrade();
            div()
                .id(format!(
                    "list-{}",
                    node.source_range().map_or(0, |range| range.start)
                ))
                .min_w_0()
                .w_full()
                .child(render_list(
                    &list.items,
                    &list_context,
                    nested.as_deref(),
                    0,
                ))
        })
        .block_renderer("octarium-observed-block", move |node, _, _| {
            #[cfg(test)]
            BLOCK_RENDER_VISITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let block = node
                .data::<ObservedBlock>()
                .expect("observed block parser data");
            let nested = nested.upgrade();
            let anchor = observed_context.anchors.clone();
            let index = block.source_offset;
            div()
                .on_prepaint(move |bounds, _, cx| {
                    if let Some(anchor) = &anchor {
                        anchor.prepaint(index, bounds, cx);
                    }
                })
                .id(format!(
                    "{}-markdown-{}",
                    id.as_deref().unwrap_or("markdown"),
                    block.index
                ))
                .test_support()
                .aria_label(block.label.clone())
                .min_w_0()
                .w_full()
                .child(if let Some(code) = &block.code {
                    // Keep the leaf key explicit within its document/block scope.
                    render_code(
                        format!(
                            "{}-code-{}",
                            id.as_deref().unwrap_or("markdown"),
                            block.index
                        ),
                        code,
                        &observed_context.tokens,
                        observed_context.mono.clone(),
                        observed_context.typography,
                        observed_context.prepared.as_deref(),
                    )
                    .into_any_element()
                } else {
                    rich_text_with(
                        TextView::markdown(
                            "block-text",
                            observed_context
                                .fragments
                                .fragment(&block.source, &block.definitions),
                        ),
                        &observed_context,
                        nested.as_deref(),
                    )
                    .into_any_element()
                })
        })
        // Keep mode in its own bit: a definition revision advance and a mode
        // toggle in the same frame must both invalidate the parser.
        .parser_revision(
            revision.wrapping_mul(4) | (u64::from(has_images) << 1) | u64::from(literal),
        )
}

#[derive(Default)]
struct BlockPositions {
    fragment: String,
    offset: usize,
    spans: std::collections::BTreeMap<usize, usize>,
}

thread_local! {
    /// Parser-local block ordinals. A parse runs on one thread and completes
    /// without yielding, so a shared nested extension registry stays safe:
    /// each thread owns its own state and a new source resets it.
    static BLOCK_POSITIONS: std::cell::RefCell<BlockPositions> =
        std::cell::RefCell::new(BlockPositions::default());
}

fn block_positions_index(node: &Node, cx: &MarkdownParseContext<'_>) -> Option<usize> {
    BLOCK_POSITIONS.with(|positions| positions.try_borrow_mut().ok()?.index(node, cx))
}

impl BlockPositions {
    fn index(&mut self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<usize> {
        let position = node.position()?;
        if self.fragment != cx.source() || self.offset != cx.offset() {
            self.fragment = cx.source().to_owned();
            self.offset = cx.offset();
            // A full parse retires every prior span. An appended fragment
            // replaces the tail while keeping earlier block ordinals.
            self.spans.retain(|start, _| *start < cx.offset());
        }
        let start = cx.offset() + position.start.offset;
        self.spans.insert(start, cx.offset() + position.end.offset);
        let mut end = 0;
        let mut index = 0;
        for (&block_start, &block_end) in &self.spans {
            if block_start < end {
                continue;
            }
            if block_start == start {
                return Some(index);
            }
            index += 1;
            end = block_end;
        }
        None
    }
}

#[derive(Clone)]
struct ObservedBlock {
    source_offset: usize,
    index: usize,
    source: String,
    label: String,
    definitions: Definitions,
    code: Option<CodeContent>,
}

fn inline_label(node: &Node) -> String {
    match node {
        Node::Text(text) => text.value.clone(),
        Node::InlineCode(code) => code.value.clone(),
        Node::Code(code) => code.value.clone(),
        Node::Image(image) => image.alt.clone(),
        _ => node
            .children()
            .map(|children| children.iter().map(inline_label).collect())
            .unwrap_or_default(),
    }
}

/// Test-only path: build one document context and render a single view.
#[cfg(test)]
fn rich_text(
    view: TextView,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
) -> mapped_view::MappedTextView {
    let context = MarkdownRenderContext {
        prepared: None,
        owner: String::new(),
        tokens: *tokens,
        mono,
        typography: BODY_TYPOGRAPHY,
        references: html_literals::ReferenceTargets::from_definitions(definitions.clone()),
        definitions,
        fragments: FragmentCache::default(),
        file_host: None,
        anchors: None,
        selection_owner: None,
    };
    let extensions = document_extensions(
        None,
        false,
        definitions_revision(&context.definitions),
        &context,
    );
    rich_text_with(view, &context, Some(&extensions))
}

/// Test-only builder that lets a fixture supply a prepared `ReferenceTargets`.
#[cfg(test)]
fn configured_extensions_with_reference_targets(
    id: Option<String>,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
    literal: bool,
    references: html_literals::ReferenceTargets,
) -> MarkdownExtensions {
    let context = MarkdownRenderContext {
        prepared: None,
        owner: String::new(),
        tokens: *tokens,
        mono,
        typography: BODY_TYPOGRAPHY,
        references,
        definitions,
        fragments: FragmentCache::default(),
        file_host: None,
        anchors: None,
        selection_owner: None,
    };
    document_extensions(
        id,
        literal,
        definitions_revision(&context.definitions),
        &context,
    )
}

/// Render a nested TextView against the shared document extensions. A stable
/// document reuses `nested`, so the nested view never rebuilds its parser
/// registry.
fn rich_text_with(
    view: TextView,
    context: &MarkdownRenderContext,
    nested: Option<&MarkdownExtensions>,
) -> mapped_view::MappedTextView {
    let view = styled_rich_text(
        view,
        &context.tokens,
        context.mono.clone(),
        context.typography,
    );
    let view = match nested {
        Some(nested) => view.markdown_extensions(nested.clone()),
        None => view,
    };
    view.file_host(context.file_host.clone())
}

fn styled_rich_text(
    view: TextView,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    typography: theme::TypeToken,
) -> mapped_view::MappedTextView {
    mapped_view::MappedTextView::new(
        view.style(text_style(tokens, mono.clone(), typography))
            .selection_format(SelectionFormat::Source)
            .selectable(true)
            .scrollable(false)
            .on_link_click(activate_link)
            .min_w_0()
            .w_full(),
        *tokens,
        mono,
        typography,
    )
}

/// `&str` convenience entry point. Production rows hand over a prepared
/// `SharedString` through [`render_shared`] instead, so a repaint never copies a
/// multi-kilobyte payload.
#[cfg(test)]
pub fn render(
    id: impl Into<String>,
    text: &str,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
) -> impl IntoElement {
    render_shared(id, SharedString::from(text), tokens, mono)
}

/// Literal-body counterpart of the `&str` entry point above.
#[cfg(test)]
pub fn render_literal(
    id: impl Into<String>,
    text: &str,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
) -> impl IntoElement {
    MarkdownView {
        prepared: None,
        preview_scroll: None,
        reference_source: None,
        id: id.into(),
        source: SharedString::from(text),
        tokens: *tokens,
        mono,
        literal: true,
        file_host: None,
        typography: BODY_TYPOGRAPHY,
    }
}

/// Shared-payload entry point. The caller owns an already-prepared `SharedString`
/// so a stable body avoids an owned `String` per redraw.
pub fn render_shared(
    id: impl Into<String>,
    source: SharedString,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
) -> impl IntoElement {
    render_shared_with_file_host(id, source, tokens, mono, None)
}

/// Literal-body counterpart of [`render_shared`].
pub fn render_literal_shared(
    id: impl Into<String>,
    source: SharedString,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
) -> impl IntoElement {
    MarkdownView {
        prepared: None,
        preview_scroll: None,
        reference_source: None,
        id: id.into(),
        source,
        tokens: *tokens,
        mono,
        literal: true,
        file_host: None,
        typography: BODY_TYPOGRAPHY,
    }
}

pub fn render_shared_with_file_host(
    id: impl Into<String>,
    source: SharedString,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    file_host: Option<FileOpenHost>,
) -> impl IntoElement {
    MarkdownView {
        prepared: None,
        preview_scroll: None,
        reference_source: None,
        id: id.into(),
        source,
        tokens: *tokens,
        mono,
        literal: false,
        file_host,
        typography: BODY_TYPOGRAPHY,
    }
}

/// File preview with document-local heading navigation in the owning scroll area.
pub fn render_preview_shared(
    id: impl Into<String>,
    source: SharedString,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    file_host: Option<FileOpenHost>,
    scroll: gpui_kit::ScrollHandle,
) -> impl IntoElement {
    MarkdownView {
        prepared: None,
        preview_scroll: Some(scroll),
        reference_source: None,
        id: id.into(),
        source,
        tokens: *tokens,
        mono,
        literal: false,
        file_host,
        typography: BODY_TYPOGRAPHY,
    }
}

/// Files explicitly supplies prepared diagram results; other Markdown paths stay literal.
#[allow(clippy::too_many_arguments)]
pub fn render_files_preview_shared(
    id: impl Into<String>,
    source: SharedString,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    file_host: Option<FileOpenHost>,
    scroll: gpui_kit::ScrollHandle,
    prepared: std::sync::Arc<preview::PreparedPreview>,
) -> impl IntoElement {
    MarkdownView {
        prepared: Some(prepared),
        preview_scroll: Some(scroll),
        reference_source: None,
        id: id.into(),
        source,
        tokens: *tokens,
        mono,
        literal: false,
        file_host,
        typography: BODY_TYPOGRAPHY,
    }
}

/// Tool output keeps rich selection and links at the tool's secondary text size.
pub fn render_tool_shared(
    id: impl Into<String>,
    source: SharedString,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    file_host: Option<FileOpenHost>,
    typography: theme::TypeToken,
) -> impl IntoElement {
    MarkdownView {
        prepared: None,
        preview_scroll: None,
        reference_source: None,
        id: id.into(),
        source,
        tokens: *tokens,
        mono,
        literal: false,
        file_host,
        typography,
    }
}

/// Display a source fragment with reference definitions from its original document.
/// Selection and Copy continue to address only `source`.
#[allow(clippy::too_many_arguments)]
pub fn render_fragment_shared(
    id: impl Into<String>,
    source: SharedString,
    reference_source: SharedString,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    file_host: Option<FileOpenHost>,
    typography: theme::TypeToken,
) -> impl IntoElement {
    MarkdownView {
        prepared: None,
        id: id.into(),
        source,
        preview_scroll: None,
        reference_source: Some(reference_source),
        tokens: *tokens,
        mono,
        literal: false,
        file_host,
        typography,
    }
}

struct DocumentState {
    updates: updates::DocumentUpdates,
    view: gpui_kit::Entity<gpui_kit::base::TextViewState>,
    fragments: FragmentCache,
    layout: chunk_layout::ChunkLayout,
    select_all: Option<TextSelectionHandle>,
}

impl DocumentState {
    fn reset_chunks(&mut self) {
        let count = self.updates.chunks.len();
        self.layout.reset(count);
    }
}

/// Managed list fragments retain the stock renderer, including table layout,
/// but can intercept a table-local range Copy using that fragment's source map.
#[derive(IntoElement)]
struct FragmentView {
    id: String,
    fragment: SharedString,
    source_range: std::ops::Range<usize>,
    context: MarkdownRenderContext,
    extensions: Option<MarkdownExtensions>,
}
impl RenderOnce for FragmentView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let owner = self.context.selection_owner.clone();
        let color = self.context.tokens.primary.alpha(0.22);
        let applied =
            window.use_keyed_state(format!("{}-inherited-selection", self.id), cx, |_, _| None);
        let initial = self.fragment.clone();
        let state = window.use_keyed_state(self.id.clone(), cx, move |_, cx| {
            gpui_kit::base::TextViewState::markdown(&initial, cx)
        });
        state.update(cx, |view, cx| view.set_text(&self.fragment, cx));
        let mut view = styled_rich_text(
            TextView::new(&state),
            &self.context.tokens,
            self.context.mono,
            self.context.typography,
        )
        .file_host(self.context.file_host);
        if let Some(extensions) = self.extensions {
            view = view.markdown_extensions(extensions);
        }
        let bridged = selection_bridge::Bridge::new(
            view,
            owner,
            self.source_range,
            state.clone(),
            applied,
            color,
        );
        div()
            .min_w_0()
            .w_full()
            .capture_action(move |action: &gpui_kit::base::input::Copy, window, cx| {
                if table_copy::copy(&state, &self.fragment, window, cx) {
                    return;
                }
                if state.read(cx).selected_source_range().is_some() {
                    copy_selection(action, window, cx);
                } else {
                    cx.propagate();
                }
            })
            .child(bridged)
    }
}

/// One top-level block group of a large document. Rendered only while it is
/// near the viewport; otherwise the container keeps its last measured height.
#[derive(IntoElement)]
struct ChunkView {
    id: String,
    extensions_id: String,
    fragment: SharedString,
    revision: u64,
    context: MarkdownRenderContext,
}

impl RenderOnce for ChunkView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let fragment = self.fragment.clone();
        let state = window.use_keyed_state(format!("{id}-chunk-view"), cx, move |_, cx| {
            gpui_kit::base::TextViewState::markdown(&fragment, cx)
        });
        state.update(cx, |view, cx| view.set_text(&self.fragment, cx));
        let mut context = self.context.clone();
        context.selection_owner = Some(selection_bridge::SelectionOwner {
            view: state.downgrade(),
            document_all: context.selection_owner.and_then(|owner| owner.document_all),
        });
        let extensions = document_extensions(
            Some(self.extensions_id.clone()),
            false,
            self.revision,
            &context,
        );
        let copy_source = self.fragment.clone();
        div()
            .id(id)
            .test_support()
            .aria_label(self.fragment)
            .v_flex()
            .min_w_0()
            .w_full()
            .text_color(self.context.tokens.on_surface)
            .capture_action({
                let state = state.clone();
                move |action: &gpui_kit::base::input::Copy, window, cx| {
                    if table_copy::copy(&state, &copy_source, window, cx) {
                        return;
                    }
                    if state.read(cx).selected_source_range().is_some() {
                        copy_selection(action, window, cx);
                    } else {
                        cx.propagate();
                    }
                }
            })
            .child(
                styled_rich_text(
                    TextView::new(&state),
                    &self.context.tokens,
                    self.context.mono.clone(),
                    self.context.typography,
                )
                .file_host(self.context.file_host.clone())
                .markdown_extensions(extensions),
            )
    }
}

#[derive(IntoElement)]
struct MarkdownView {
    prepared: Option<std::sync::Arc<preview::PreparedPreview>>,
    preview_scroll: Option<gpui_kit::ScrollHandle>,
    reference_source: Option<SharedString>,
    id: String,
    source: SharedString,
    tokens: theme::MaterialTokens,
    mono: SharedString,
    literal: bool,
    file_host: Option<FileOpenHost>,
    typography: theme::TypeToken,
}

impl RenderOnce for MarkdownView {
    #[allow(clippy::too_many_lines)]
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.typography = body_typography_at_rem(self.typography, window.rem_size());
        // ANSI-bearing payloads are safe literal styled text, not Markdown.
        // The cached source projection leaves every ANSI-free rich path intact.
        if crate::ansi::cached_projection(&self.id, self.source.clone(), window, cx).is_some() {
            return div()
                .w_full()
                .min_w_0()
                .text_color(self.tokens.on_surface)
                .text_size(self.typography.size)
                .line_height(self.typography.line_height)
                .child(crate::retained_text::render(self.id, self.source))
                .into_any_element();
        }
        let navigation = self.preview_scroll.clone().map(|scroll| {
            let pending = window.use_keyed_state(format!("{}-anchor", self.id), cx, |_, _| {
                std::sync::Arc::new(std::sync::Mutex::new(None))
            });
            let pending = pending.read(cx).clone();
            let heading_source = self.source.clone();
            let headings = window.use_keyed_state(format!("{}-headings", self.id), cx, |_, _| {
                (
                    heading_source.clone(),
                    std::sync::Arc::new(anchors::destinations(&heading_source)),
                )
            });
            let destinations = headings.update(cx, |headings, _| {
                if headings.0 != self.source {
                    *headings = (
                        self.source.clone(),
                        std::sync::Arc::new(anchors::destinations(&self.source)),
                    );
                    *pending.lock().unwrap() = None;
                }
                headings.1.clone()
            });
            let request = pending.clone();
            let host = self.file_host.get_or_insert_with(|| FileOpenHost {
                label: "Open file".into(),
                open: std::sync::Arc::new(|_, _, _| false),
                anchor: None,
                images: None,
            });
            host.anchor = Some(std::sync::Arc::new(move |fragment, cx| {
                let Some(fragment) = anchors::decode_fragment(fragment) else {
                    return false;
                };
                let Some(&offset) = destinations.get(&fragment) else {
                    return false;
                };
                *request.lock().unwrap() = Some(offset);
                cx.refresh_windows();
                true
            }));
            let scroll =
                window
                    .use_keyed_state(format!("{}-anchor-scroll", self.id), cx, move |_, _| scroll);
            anchors::Anchors {
                pending,
                scroll: scroll.downgrade(),
                offset: 0,
            }
        });
        let source = self.source.clone();
        let owner = self.id.clone();
        let state =
            window.use_keyed_state(format!("{}-document-state", self.id), cx, move |_, cx| {
                let updates = updates::DocumentUpdates::new(source.clone());
                let mut layout = chunk_layout::ChunkLayout::new();
                layout.reset(updates.chunks.len());
                DocumentState {
                    view: cx.new(|cx| gpui_kit::base::TextViewState::markdown(&source, cx)),
                    updates,
                    fragments: FragmentCache::for_owner(owner),
                    layout,
                    select_all: None,
                }
            });
        let (view, definitions, _revision, fragments, chunks) = state.update(cx, |state, cx| {
            let update = state.updates.update(self.source.clone());
            if update.compared {
                #[cfg(test)]
                {
                    SOURCE_COMPARISONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    *DOCUMENT_SOURCE_COMPARISONS
                        .lock()
                        .unwrap()
                        .entry(self.id.clone())
                        .or_default() += 1;
                }
            }
            if update.changed {
                #[cfg(test)]
                DOCUMENT_STATE_REPLACEMENTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                state.fragments.clear();
                state.reset_chunks();
                // set_text is a full parse. push_str would omit definitions
                // outside Base's reparsed tail and lose appended references.
                state
                    .view
                    .update(cx, |view, cx| view.set_text(&self.source, cx));
            }
            #[cfg(test)]
            updates::record(&self.id, &state.updates, state.view.entity_id());
            (
                state.view.clone(),
                state.updates.definitions.clone(),
                state.updates.definition_revision,
                state.fragments.clone(),
                state.updates.chunks.clone(),
            )
        });
        let definitions = if let Some(source) = self.reference_source {
            let initial = source.clone();
            let shared = window.use_keyed_state(
                format!("{}-reference-context", self.id),
                cx,
                move |_, _| (initial.clone(), self::definitions(&initial)),
            );
            shared.update(cx, |(previous, definitions), _| {
                if previous.as_ptr() != source.as_ptr() || previous.len() != source.len() {
                    *definitions = self::definitions(&source);
                    *previous = source;
                    fragments.clear();
                }
                definitions.clone()
            })
        } else {
            definitions
        };
        let revision = definitions_revision(&definitions);
        let context = MarkdownRenderContext {
            selection_owner: Some(selection_bridge::SelectionOwner {
                view: view.downgrade(),
                document_all: None,
            }),
            prepared: self.prepared.clone(),
            #[cfg(test)]
            owner: self.id.clone(),
            tokens: self.tokens,
            mono: self.mono.clone(),
            typography: self.typography,
            references: html_literals::ReferenceTargets::from_definitions(definitions.clone()),
            definitions,
            fragments,
            file_host: self.file_host.clone(),
            anchors: navigation.clone(),
        };
        let select_view = view.clone();
        // Only a multi-block document is windowed. A single chunk keeps the
        // original one-TextView path byte for byte.
        let chunked = !self.literal && chunks.len() > 1;
        let mut root = div()
            .id(self.id.clone())
            .test_support()
            .aria_label(self.source.clone())
            .v_flex()
            .min_w_0()
            .w_full()
            .text_color(self.tokens.on_surface)
            // Chunk owners intercept table-local Copy before this fallback.
            .on_action(copy_selection);
        if !chunked {
            // One nested registry per document/frame. Every list item and
            // heading reuses it instead of rebuilding the parser config.
            let extensions =
                document_extensions(Some(self.id.clone()), self.literal, revision, &context);
            let copy_view = view.clone();
            return root
                .capture_action(move |action: &gpui_kit::base::input::Copy, window, cx| {
                    if table_copy::copy(&copy_view, &self.source, window, cx) {
                        return;
                    }
                    if copy_view.read(cx).selected_source_range().is_some() {
                        copy_selection(action, window, cx);
                    } else {
                        cx.propagate();
                    }
                })
                .capture_action(move |_: &gpui_kit::base::input::SelectAll, window, cx| {
                    gpui_kit::base::TextSelection::clear(window, cx);
                    let focus = select_view.read(cx).focus_handle().clone();
                    focus.focus(window, cx);
                    select_view.update(cx, |view, cx| view.select_all(cx));
                    cx.stop_propagation();
                })
                .child(
                    styled_rich_text(
                        TextView::new(&view),
                        &self.tokens,
                        self.mono.clone(),
                        self.typography,
                    )
                    .file_host(self.file_host.clone())
                    .markdown_extensions(extensions),
                )
                .into_any_element();
        }
        // Chunked document: SelectAll belongs to one hidden participant whose
        // copy callback returns the complete source. Each visible chunk keeps
        // its own TextView, so a drag inside a chunk still copies its own
        // source bytes through the normal participant aggregation.
        let hidden = state.update(cx, |state, cx| {
            if state.select_all.is_none() {
                let fallback = self.source.to_string();
                let handle = TextSelectionHandle::new(fallback.clone(), cx);
                let copy = fallback;
                handle.copy_with(move |_| copy.clone(), cx);
                state.select_all = Some(handle);
            }
            state.select_all.clone()
        });
        let mut context = context;
        if let Some(owner) = &mut context.selection_owner {
            owner.document_all = hidden.clone();
        }
        let layout = state.read_with(cx, |state, _| state.layout.clone());
        // The first chunk keeps the document's own observation ids so existing
        // heading/code selectors stay stable; later chunks are namespaced.
        let document_id = self.id.clone();
        let metrics = chunk_layout::TextMetrics::for_body(window.rem_size(), self.typography);
        let mono = context.mono.clone();
        let body_font = theme::fonts::reading_family(cx);
        let root_focus = view.read(cx).focus_handle().clone();
        let mut stack = div()
            .id(format!("{document_id}-chunks"))
            .v_flex()
            .min_w_0()
            .w_full()
            .gap(rems(PARAGRAPH_GAP_REMS));
        let stack_focus = root_focus.clone();
        stack = stack.on_any_mouse_down(move |_, window, cx| stack_focus.focus(window, cx));
        #[cfg(test)]
        record_chunk_geometry(&document_id, &layout);
        for (index, range) in chunks.iter().enumerate() {
            let chunk_source: SharedString = match self.source.as_ref().get(range.clone()) {
                Some(_) if range.start == 0 && range.end == self.source.len() => {
                    self.source.clone()
                }
                Some(text) => SharedString::from(text.to_owned()),
                None => SharedString::from(""),
            };
            // An offscreen chunk with a stored height (measured or a stale
            // estimate) renders a spacer. Only a chunk that lays out real
            // content may report a measurement, so an old spacer height can
            // never be adopted as a new-width measurement.
            let reserve = if navigation.as_ref().is_some_and(|nav| {
                nav.pending
                    .lock()
                    .unwrap()
                    .is_some_and(|offset| range.contains(&offset))
            }) || layout.needs_layout(index)
            {
                None
            } else {
                layout.height(index)
            };
            let chunk_id = format!("{document_id}-chunk-{index}");
            let extensions_id = if index == 0 {
                document_id.clone()
            } else {
                chunk_id.clone()
            };
            let content: AnyElement = match reserve {
                Some(height) => div().h(height).into_any_element(),
                None => {
                    let fragment = context
                        .fragments
                        .fragment(chunk_source.as_ref(), &context.definitions);
                    ChunkView {
                        id: chunk_id.clone(),
                        extensions_id,
                        fragment,
                        revision,
                        context: {
                            let mut context = context.clone();
                            if let Some(nav) = &mut context.anchors {
                                nav.offset = range.start;
                            }
                            context
                        },
                    }
                    .into_any_element()
                }
            };
            let probe_state = state.clone();
            let measure = reserve.is_none();
            let mono = mono.clone();
            let body_font = body_font.clone();
            let probe = canvas(
                move |bounds, window, cx| {
                    let mut mask = window.content_mask().bounds;
                    mask.origin.y -= px(600.);
                    mask.size.height += px(1200.);
                    let intersects = bounds.intersects(&mask);
                    let key =
                        chunk_layout::LayoutKey::for_render(bounds.size.width, &mono, metrics)
                            .with_body_font(&body_font);
                    let measurement = measure.then_some(bounds.size.height);
                    probe_state.update(cx, |state, cx| {
                        let outcome = state.layout.observe(index, key, measurement, intersects);
                        // Commit or advance the version, then arrange one
                        // follow-up layout pass. Duplicate notifications on the
                        // same entity coalesce, and a stable frame reports no
                        // change, so this cannot loop.
                        if outcome.version_changed || outcome.value_changed {
                            cx.notify();
                        }
                    });
                },
                |_, (), _, _| {},
            )
            .absolute()
            .size_full();
            stack = stack.child(
                div()
                    .id(chunk_id)
                    .relative()
                    .w_full()
                    .min_w_0()
                    .child(probe)
                    .child(content),
            );
        }
        let register = hidden.clone();
        let select_focus = root_focus.clone();
        root = root
            .track_focus(&root_focus)
            .capture_action(move |_: &gpui_kit::base::input::SelectAll, window, cx| {
                gpui_kit::base::TextSelection::clear(window, cx);
                if let Some(handle) = &hidden {
                    handle.set_local_selection(true, cx);
                }
                select_focus.focus(window, cx);
                cx.stop_propagation();
            })
            .on_prepaint(move |bounds, window, cx| {
                if let Some(handle) = &register {
                    let empty = Bounds {
                        origin: bounds.origin,
                        size: size(px(0.), px(0.)),
                    };
                    let hitbox = window.insert_hitbox(empty, gpui_kit::HitboxBehavior::Normal);
                    handle.register(TextSelectionRegistration::new(hitbox, empty), window, cx);
                }
            });
        root.child(stack).into_any_element()
    }
}
