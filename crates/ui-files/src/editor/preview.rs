//! Files owns requests and rasterization; no Mermaid work runs on the UI thread.
use std::{collections::HashMap, sync::Arc};

use gpui_kit::{Context, Hsla, Rgba, Window};
use mermaid_rs_renderer::{LayoutConfig, Theme};
use octarium_ui_text::markdown::preview::{DiagramResult, PreparedPreview};
use octarium_ui_theme::{
    MaterialTokens,
    fonts::{self, FontTarget},
};

use super::RetainedEditor;
#[derive(Clone, Debug, PartialEq)]
struct Request {
    owner: String,
    incarnation: u64,
    generation: u64,
    revision: u64,
    source: gpui_kit::SharedString,
    dark: bool,
    appearance: String,
    font_family: String,
    scale: f32,
    standalone: bool,
}
#[derive(Default)]
pub(super) struct PreviewState {
    incarnation: u64,
    generation: u64,
    retired: bool,
    request: Option<Request>,
    task: Option<gpui_kit::Task<()>>,
    pub prepared: Arc<PreparedPreview>,
}
impl PreviewState {
    fn complete(&mut self, request: &Request, prepared: Arc<PreparedPreview>) -> bool {
        if self.retired || self.request.as_ref() != Some(request) {
            return false;
        }
        self.prepared = prepared;
        true
    }

    pub fn retire(&mut self) {
        self.invalidate();
        self.retired = true;
    }
    pub fn invalidate(&mut self) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("preview generation exhausted");
        self.request = None;
        self.task = None;
        self.prepared = Arc::default();
    }
}
pub(super) fn diagrams(source: &str, standalone: bool) -> Vec<String> {
    fn visit(node: &markdown::mdast::Node, values: &mut Vec<String>) {
        if let markdown::mdast::Node::Code(code) = node
            && code
                .lang
                .as_deref()
                .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
            && !values.contains(&code.value)
        {
            values.push(code.value.clone());
        }
        if let Some(children) = node.children() {
            for child in children {
                visit(child, values);
            }
        }
    }
    if standalone {
        return vec![source.to_owned()];
    }
    let mut values = vec![];
    if let Ok(root) = markdown::to_mdast(source, &markdown::ParseOptions::gfm()) {
        visit(&root, &mut values);
    }
    values
}
// Raster-boundary conversion: preserve alpha and round each real RGBA channel.
fn color(value: Hsla) -> String {
    let rgba = Rgba::from(value);
    let [r, g, b, a] =
        [rgba.r, rgba.g, rgba.b, rgba.a].map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
}
fn diagram_theme(tokens: MaterialTokens, font_family: &str) -> Theme {
    let base = Theme::modern();
    // GPUI's macOS default is a CoreText alias, not an installed family.
    // Renderer 0.3.1 strips quotes from SVG families, so its leading dot also
    // invalidates the CSS list in usvg. Use real sans families for that alias;
    // keep explicit user families first. The request retains the original name.
    let sans = "Arial, Helvetica, DejaVu Sans, Liberation Sans, sans-serif";
    let font_family = match font_family.trim() {
        "" | ".SystemUIFont" => sans.to_owned(),
        family => format!("{family}, {sans}"),
    };
    Theme {
        font_family,
        font_size: 14.,
        background: color(tokens.surface),
        edge_label_background: color(tokens.surface),
        primary_color: color(tokens.surface_container_low),
        sequence_actor_fill: color(tokens.surface_container_low),
        primary_text_color: color(tokens.on_surface),
        text_color: color(tokens.on_surface),
        primary_border_color: color(tokens.outline),
        sequence_actor_border: color(tokens.outline),
        line_color: color(tokens.on_surface_variant),
        sequence_actor_line: color(tokens.outline_variant),
        secondary_color: color(tokens.surface_container_high),
        cluster_background: color(tokens.surface_container_high),
        tertiary_color: color(tokens.surface_container),
        cluster_border: color(tokens.outline_variant),
        sequence_note_fill: color(tokens.primary_container),
        sequence_note_border: color(tokens.outline),
        sequence_activation_fill: color(tokens.primary_container),
        sequence_activation_border: color(tokens.primary),
        ..base
    }
}
fn diagram_layout() -> LayoutConfig {
    LayoutConfig {
        node_padding_x: 16.,
        node_padding_y: 8.,
        node_spacing: 32.,
        rank_spacing: 36.,
        label_line_height: 20. / 14.,
        ..Default::default()
    }
}
fn raster_png(source: &str, theme: &Theme, scale: f32) -> Result<Vec<u8>, String> {
    let header = source
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("%%"))
        .unwrap_or("");
    if ![
        "flowchart",
        "graph",
        "sequenceDiagram",
        "classDiagram",
        "stateDiagram-v2",
        "stateDiagram",
        "erDiagram",
    ]
    .iter()
    .any(|kind| {
        header.strip_prefix(kind).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with(';')
        })
    }) {
        return Err("Unsupported Mermaid diagram type".into());
    }
    let mut theme = theme.clone();
    let sequence = header.starts_with("sequenceDiagram");
    // State labels are rendered at 0.85 of the theme size. Sequence actors
    // have fixed minimum geometry, so shrink the whole diagram uniformly.
    if sequence || header.starts_with("stateDiagram") {
        theme.font_size = 16.;
    }
    let density = if sequence { 0.875 } else { 1. };
    let config = diagram_layout();
    let parsed = mermaid_rs_renderer::parse_mermaid_strict(source).map_err(|e| e.to_string())?;
    let layout = mermaid_rs_renderer::compute_layout(&parsed.graph, &theme, &config);
    let dimensions = mermaid_rs_renderer::measure_svg_dimensions(&layout, &config, None);
    let svg = mermaid_rs_renderer::render::render_svg_with_dimensions(
        &layout,
        &theme,
        &config,
        Some((
            dimensions.width * density * scale,
            dimensions.height * density * scale,
        )),
    );
    let file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    mermaid_rs_renderer::write_output_png(&svg, file.path(), &Default::default(), &theme)
        .map_err(|e| e.to_string())?;
    let bytes = std::fs::read(file.path()).map_err(|e| e.to_string())?;
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("Invalid diagram raster".into());
    }
    Ok(bytes)
}
fn raster(source: &str, theme: &Theme, scale: f32) -> Result<DiagramResult, String> {
    let bytes = raster_png(source, theme, scale)?;
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap()) as f32;
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap()) as f32;
    Ok(DiagramResult::Ready {
        image: Arc::new(gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            bytes,
        )),
        width: width / scale,
        height: height / scale,
    })
}
impl RetainedEditor {
    #[cfg(test)]
    pub(crate) fn prepared_diagram(&self, source: &str) -> Option<&DiagramResult> {
        self.diagram_preview.prepared.get(source)
    }

    pub(crate) fn set_preview_identity(&mut self, incarnation: u64) {
        self.diagram_preview.invalidate();
        self.diagram_preview.incarnation = incarnation;
    }
    pub(super) fn standalone_mermaid(&self) -> bool {
        std::path::Path::new(&self.file_label)
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("mmd") || s.eq_ignore_ascii_case("mermaid"))
    }
    pub(super) fn prepare_diagrams(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.preview || self.diagram_preview.retired {
            return;
        }
        let Some(editor) = &self.editor else {
            return;
        };
        let source = self
            .preview_source
            .get_or_insert_with(|| editor.read(cx).text().to_string().into())
            .clone();
        use gpui_kit::component::ActiveTheme;
        let tokens = MaterialTokens::current(cx);
        let font_family = fonts::family(FontTarget::Ui, cx).to_string();
        let request = Request {
            owner: format!("{}:{}", cx.entity_id(), self.file_label),
            incarnation: self.diagram_preview.incarnation,
            generation: self.diagram_preview.generation,
            revision: self.edit_revision,
            source,
            dark: cx.theme().is_dark(),
            appearance: format!("{tokens:?}"),
            font_family,
            scale: window.scale_factor(),
            standalone: self.standalone_mermaid(),
        };
        if self.diagram_preview.request.as_ref() == Some(&request) {
            return;
        }
        self.diagram_preview.invalidate();
        let request = Request {
            generation: self.diagram_preview.generation,
            ..request
        };
        self.diagram_preview.request = Some(request.clone());
        let theme = diagram_theme(tokens, &request.font_family);
        let work_request = request.clone();
        let work = cx.background_executor().spawn(async move {
            let results = diagrams(&work_request.source, work_request.standalone)
                .into_iter()
                .map(|source| {
                    let result = raster(&source, &theme, work_request.scale)
                        .unwrap_or_else(DiagramResult::Failed);
                    (source, result)
                })
                .collect::<HashMap<_, _>>();
            Arc::new(PreparedPreview::new(results))
        });
        self.diagram_preview.task = Some(cx.spawn_in(window, async move |this, cx| {
            let prepared = work.await;
            let _ = this.update_in(cx, |this, _, cx| {
                if this.diagram_preview.complete(&request, prepared) {
                    cx.notify();
                }
            });
        }));
    }
}
#[cfg(test)]
mod tests;
