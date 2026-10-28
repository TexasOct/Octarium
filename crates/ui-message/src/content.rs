//! Complete detail payloads, formatted once during presentation projection.
use std::sync::Arc;

use base64::Engine as _;
use gpui_kit::{IntoElement, SharedString};
use serde_json::Value;

use crate::domain::{MarkerKind, session::message::ContentBlock};

#[cfg(any(test, feature = "test-support"))]
static IMAGE_DECODES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Number of payload decode attempts since process start. Tests compare deltas
/// to prove a source revision is prepared once, so the counter never resets.
#[cfg(any(test, feature = "test-support"))]
pub fn image_decodes() -> usize {
    IMAGE_DECODES.load(std::sync::atomic::Ordering::Relaxed)
}

mod json;
#[cfg(test)]
mod tests;
mod view;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentKind {
    Json,
    IncompleteJson,
    Text,
    Thinking,
    Code,
    Terminal,
    Image,
}

/// One prepared in-memory image, keyed on GPUI's own asset identity.
///
/// `Image::id` is a hash of the payload bytes and is exactly what GPUI uses to
/// cache the decoded frames, so equality here is the same identity the renderer
/// resolves; comparing whole byte vectors again on every cached-row comparison
/// would walk the payload instead.
#[derive(Clone)]
pub struct PreparedImage(Arc<gpui_kit::Image>);

impl std::fmt::Debug for PreparedImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never dump the payload bytes into row/debug output.
        f.debug_struct("PreparedImage")
            .field("format", &self.0.format())
            .field("id", &self.0.id())
            .field("bytes", &self.0.bytes().len())
            .finish()
    }
}

impl PartialEq for PreparedImage {
    fn eq(&self, other: &Self) -> bool {
        self.0.format() == other.0.format() && self.0.id() == other.0.id()
    }
}

impl PreparedImage {
    pub fn from_bytes(format: gpui_kit::ImageFormat, bytes: Vec<u8>) -> Self {
        Self(Arc::new(gpui_kit::Image::from_bytes(format, bytes)))
    }

    pub fn image(&self) -> &Arc<gpui_kit::Image> {
        &self.0
    }
}

/// Decode one wire image payload into the in-memory form GPUI renders.
///
/// Called only while a payload is prepared for a source revision; the result is
/// retained by the cached [`Content`], so ordinary wheel redraws and repeated
/// projection passes over unchanged sources never decode again. Any unusable
/// combination (unknown mime type, malformed base64) returns `None`, which
/// keeps the existing text placeholder.
fn decode_image(mime_type: Option<&str>, data: &str) -> Option<PreparedImage> {
    #[cfg(any(test, feature = "test-support"))]
    IMAGE_DECODES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let format = gpui_kit::ImageFormat::from_mime_type(mime_type?)?;
    // Reject before allocating the decoded byte vector. The original wire data
    // remains retained in the domain even when presentation cannot load it.
    if data.len() > crate::image_memory::MAX_ENCODED.div_ceil(3) * 4 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    if bytes.len() > crate::image_memory::MAX_ENCODED {
        return None;
    }
    Some(PreparedImage(Arc::new(gpui_kit::Image::from_bytes(
        format, bytes,
    ))))
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Content {
    document: super::document::DocumentSlot,
    pub kind: ContentKind,
    pub text: SharedString,
    /// Presentation language hint, never a parser object or source protocol key.
    language: Option<SharedString>,
    /// Optional readable JSON view. Never replaces the original Copy source.
    formatted: Option<SharedString>,
    /// Markdown-structure eligibility, computed once per payload so stable
    /// content never rescans the whole string on ordinary wheel redraws.
    pub markdown: bool,
    /// Prepared bytes for an image payload, also computed once per payload. A
    /// `None` here keeps the text placeholder for absent, malformed or
    /// unreadable data.
    pub image: Option<PreparedImage>,
}

impl Content {
    #[cfg(any(test, feature = "test-support"))]
    pub fn rendered_style(&self) -> Option<(gpui_kit::Pixels, gpui_kit::Hsla)> {
        self.document.rendered_style()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn prepared_document(&self) -> Option<minipi_ui_text::TextDocument> {
        self.document.prepared()
    }
    pub(crate) fn render_rich(
        &self,
        id: String,
        tokens: &crate::theme::MaterialTokens,
        mono: SharedString,
        host: Option<minipi_ui_text::markdown::FileOpenHost>,
        typography: crate::theme::TypeToken,
    ) -> impl IntoElement {
        self.document.render_markdown(
            self.document.document(id, self.text.clone()),
            tokens,
            mono,
            host,
            typography,
        )
    }
    fn new(kind: ContentKind, text: SharedString) -> Self {
        let markdown =
            kind == ContentKind::Text && minipi_ui_text::markdown::has_markdown_structure(&text);
        let formatted = (kind == ContentKind::Json)
            .then(|| json::formatted(&text))
            .flatten()
            .filter(|formatted| formatted.as_str() != text.as_ref())
            .map(SharedString::from);
        Self {
            document: Default::default(),
            kind,
            text,
            formatted,
            language: matches!(kind, ContentKind::Json | ContentKind::IncompleteJson)
                .then(|| SharedString::from("json")),
            markdown,
            image: None,
        }
    }
    pub(crate) fn text(text: impl Into<String>) -> Self {
        Self::new(ContentKind::Text, SharedString::from(text.into()))
    }
    pub(crate) fn terminal(text: impl Into<String>) -> Self {
        Self::new(ContentKind::Terminal, SharedString::from(text.into()))
    }
    fn image(mime_type: Option<&str>, data: Option<&str>) -> Self {
        let placeholder = format!("[image: {}]", mime_type.unwrap_or("unknown"));
        match data.and_then(|data| decode_image(mime_type, data)) {
            Some(prepared) => Self {
                document: Default::default(),
                kind: ContentKind::Image,
                text: SharedString::from(placeholder),
                language: None,
                formatted: None,
                markdown: false,
                image: Some(prepared),
            },
            None => Self::text(placeholder),
        }
    }
    pub(crate) fn reading(
        &self,
    ) -> std::rc::Rc<std::cell::RefCell<super::document::ReadingPreferences>> {
        self.document.reading()
    }
    pub fn image_payload(&self) -> Option<&Arc<gpui_kit::Image>> {
        self.image.as_ref().map(PreparedImage::image)
    }
    pub(crate) fn json(value: &Value) -> Self {
        Self::new(
            ContentKind::Json,
            SharedString::from({
                let source = value.to_string();
                json::formatted(&source).unwrap_or(source)
            }),
        )
    }
    pub(crate) fn marker_details(
        kind: MarkerKind,
        detail: Option<&str>,
        raw: Option<&Value>,
    ) -> Vec<Self> {
        if matches!(
            kind,
            MarkerKind::ModelChange | MarkerKind::ThinkingLevelChange
        ) {
            let readable = detail
                .filter(|value| !value.trim().is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    let raw = raw?;
                    let string = |field| {
                        raw.get(field)
                            .and_then(Value::as_str)
                            .filter(|value| !value.trim().is_empty())
                    };
                    match kind {
                        MarkerKind::ModelChange => match (string("provider"), string("modelId")) {
                            (Some(provider), Some(model)) => Some(format!("{provider} / {model}")),
                            (Some(value), None) | (None, Some(value)) => Some(value.to_owned()),
                            _ => None,
                        },
                        MarkerKind::ThinkingLevelChange => {
                            string("thinkingLevel").map(str::to_owned)
                        }
                        _ => None,
                    }
                });
            return readable.map(Self::text).into_iter().collect();
        }
        let represented = raw.is_some_and(|raw| {
            let raw_detail = match kind {
                MarkerKind::ModelChange | MarkerKind::ThinkingLevelChange => None,
                MarkerKind::BackgroundTask | MarkerKind::Subagent => {
                    raw.get("detail").and_then(Value::as_str)
                }
            };
            detail.is_some() && raw_detail == detail
        });
        let mut contents: Vec<Self> = detail
            .filter(|_| !represented)
            .map(Self::text)
            .into_iter()
            .collect();
        if let Some(raw) = raw {
            contents.push(Self::json(raw));
        }
        contents
    }
    pub(crate) fn arguments(value: &Value, buffer: &str) -> Self {
        if buffer.is_empty() {
            Self::json(value)
        } else if serde_json::from_str::<Value>(buffer).is_ok_and(|parsed| &parsed == value) {
            // The parsed value proves completeness, not identical source spelling.
            // Keep original whitespace/number/escape lexemes for selection/Copy.
            Self::new(ContentKind::Json, SharedString::from(buffer.to_owned()))
        } else {
            Self::new(
                ContentKind::IncompleteJson,
                SharedString::from(buffer.to_owned()),
            )
        }
    }
    pub(crate) fn blocks(blocks: &[ContentBlock], terminal: bool) -> Vec<Self> {
        blocks
            .iter()
            .map(|block| match block {
                ContentBlock::Thinking(text) => {
                    Self::new(ContentKind::Thinking, SharedString::from(text.as_str()))
                }
                ContentBlock::Text(text) => {
                    if terminal {
                        Self::terminal(text.clone())
                    } else if serde_json::from_str::<Value>(text).is_ok() {
                        Self::new(ContentKind::Json, SharedString::from(text.as_str()))
                    } else {
                        Self::text(text.clone())
                    }
                }
                ContentBlock::ToolCall {
                    arguments,
                    argument_buffer,
                    ..
                } => Self::arguments(arguments, argument_buffer),
                ContentBlock::Unknown(value) => Self::json(value),
                ContentBlock::Image { mime_type, data } => {
                    Self::image(mime_type.as_deref(), data.as_deref())
                }
            })
            .collect()
    }
    pub(crate) fn has_surface(&self) -> bool {
        !matches!(self.kind, ContentKind::Text | ContentKind::Thinking)
    }

    pub(crate) fn read_output(&mut self, tool: Option<&str>, target: Option<&str>) {
        let source = matches!(tool, Some("read" | "Read" | "functions.read"))
            && target
                .and_then(|path| std::path::Path::new(path).extension())
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext,
                        "rs" | "js"
                            | "jsx"
                            | "ts"
                            | "tsx"
                            | "py"
                            | "go"
                            | "c"
                            | "h"
                            | "cpp"
                            | "hpp"
                            | "sh"
                            | "bash"
                            | "json"
                            | "toml"
                            | "yaml"
                            | "yml"
                            | "css"
                            | "html"
                            | "sql"
                    )
                });
        if source && self.kind == ContentKind::Text {
            self.kind = ContentKind::Code;
            self.language = target
                .and_then(|path| std::path::Path::new(path).extension())
                .and_then(|extension| extension.to_str())
                .map(|extension| SharedString::from(extension.to_owned()));
            self.markdown = false;
        }
    }

    pub(crate) fn reading_controls(
        &self,
        id: String,
        locale: super::locale::SessionLocale,
        resized: Option<super::stream_render::PayloadResized>,
    ) -> impl IntoElement {
        view::ReadingControls::new(id, self.clone(), locale, resized)
    }
    pub(crate) fn has_reading_controls(&self) -> bool {
        self.formatted.is_some()
            || matches!(
                self.kind,
                ContentKind::Code
                    | ContentKind::Json
                    | ContentKind::IncompleteJson
                    | ContentKind::Terminal
            )
    }
    pub(crate) fn render(
        &self,
        id: String,
        mono: gpui_kit::SharedString,
        dark: bool,
        locale: super::locale::SessionLocale,
        resized: Option<super::stream_render::PayloadResized>,
    ) -> view::PayloadView {
        view::PayloadView::new(id, self.clone(), mono, dark, locale, resized)
    }
}

/// Preserve additional envelope fields without rendering a second payload.
/// An unfamiliar envelope is represented once in full by its owning section.
#[cfg(test)]
#[non_exhaustive]
pub(crate) struct Metadata {
    pub contents: Vec<Content>,
    pub owns_payload: bool,
}
#[cfg(test)]
impl std::ops::Deref for Metadata {
    type Target = [Content];
    fn deref(&self) -> &Self::Target {
        &self.contents
    }
}
#[cfg(test)]
pub(crate) fn metadata(message: &crate::domain::session::message::NormalizedMessage) -> Metadata {
    let coverage = &message.coverage;
    Metadata {
        contents: if coverage.owns_payload() {
            vec![Content::json(&message.raw)]
        } else {
            coverage.additional().iter().map(Content::json).collect()
        },
        owns_payload: coverage.owns_payload(),
    }
}
