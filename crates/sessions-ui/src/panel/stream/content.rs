//! Complete detail payloads, formatted once during presentation projection.
use crate::domain::MarkerKind;
use crate::domain::session::message::{ContentBlock, MessageRole};
use base64::Engine as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{IntoElement, ParentElement as _, SharedString, Styled as _, div};
use serde_json::Value;
use std::sync::Arc;

#[cfg(test)]
static IMAGE_DECODES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Number of payload decode attempts since process start. Tests compare deltas
/// to prove a source revision is prepared once, so the counter never resets.
#[cfg(test)]
pub(in crate::panel) fn image_decodes() -> usize {
    IMAGE_DECODES.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
#[path = "content/tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::panel) enum ContentKind {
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
pub(in crate::panel) struct PreparedImage(Arc<gpui_kit::Image>);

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
    pub(in crate::panel) fn from_bytes(format: gpui_kit::ImageFormat, bytes: Vec<u8>) -> Self {
        Self(Arc::new(gpui_kit::Image::from_bytes(format, bytes)))
    }

    pub(in crate::panel) fn image(&self) -> &Arc<gpui_kit::Image> {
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
    #[cfg(test)]
    IMAGE_DECODES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let format = gpui_kit::ImageFormat::from_mime_type(mime_type?)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    Some(PreparedImage(Arc::new(gpui_kit::Image::from_bytes(
        format, bytes,
    ))))
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::panel) struct Content {
    document: super::document::DocumentSlot,
    pub(in crate::panel) kind: ContentKind,
    pub(in crate::panel) text: SharedString,
    /// Markdown-structure eligibility, computed once per payload so stable
    /// content never rescans the whole string on ordinary wheel redraws.
    pub(in crate::panel) markdown: bool,
    /// Prepared bytes for an image payload, also computed once per payload. A
    /// `None` here keeps the text placeholder for absent, malformed or
    /// unreadable data.
    pub(in crate::panel) image: Option<PreparedImage>,
}

impl Content {
    #[cfg(test)]
    pub(in crate::panel) fn rendered_style(&self) -> Option<(gpui_kit::Pixels, gpui_kit::Hsla)> {
        self.document.rendered_style()
    }
    #[cfg(test)]
    pub(in crate::panel) fn prepared_document(&self) -> Option<minipi_text_ui::TextDocument> {
        self.document.prepared()
    }
    pub(in crate::panel) fn render_rich(
        &self,
        id: String,
        tokens: &crate::theme::MaterialTokens,
        mono: SharedString,
        host: Option<minipi_text_ui::markdown::FileOpenHost>,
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
            kind == ContentKind::Text && minipi_text_ui::markdown::has_markdown_structure(&text);
        Self {
            document: Default::default(),
            kind,
            text,
            markdown,
            image: None,
        }
    }
    pub(in crate::panel) fn text(text: impl Into<String>) -> Self {
        Self::new(ContentKind::Text, SharedString::from(text.into()))
    }
    pub(in crate::panel) fn terminal(text: impl Into<String>) -> Self {
        Self::new(ContentKind::Terminal, SharedString::from(text.into()))
    }
    fn image(mime_type: Option<&str>, data: Option<&str>) -> Self {
        let placeholder = format!("[image: {}]", mime_type.unwrap_or("unknown"));
        match data.and_then(|data| decode_image(mime_type, data)) {
            Some(prepared) => Self {
                document: Default::default(),
                kind: ContentKind::Image,
                text: SharedString::from(placeholder),
                markdown: false,
                image: Some(prepared),
            },
            None => Self::text(placeholder),
        }
    }
    pub(in crate::panel) fn image_payload(&self) -> Option<&Arc<gpui_kit::Image>> {
        self.image.as_ref().map(PreparedImage::image)
    }
    pub(in crate::panel) fn json(value: &Value) -> Self {
        Self::new(
            ContentKind::Json,
            SharedString::from(
                serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string()),
            ),
        )
    }
    pub(in crate::panel) fn marker_details(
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
    pub(in crate::panel) fn arguments(value: &Value, buffer: &str) -> Self {
        if buffer.is_empty()
            || serde_json::from_str::<Value>(buffer).is_ok_and(|parsed| &parsed == value)
        {
            Self::json(value)
        } else {
            Self::new(ContentKind::IncompleteJson, SharedString::from(buffer))
        }
    }
    pub(in crate::panel) fn blocks(blocks: &[ContentBlock], terminal: bool) -> Vec<Self> {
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
    pub(in crate::panel) fn has_surface(&self) -> bool {
        !matches!(self.kind, ContentKind::Text | ContentKind::Thinking)
    }

    pub(in crate::panel) fn read_output(&mut self, tool: Option<&str>, target: Option<&str>) {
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
            self.markdown = false;
        }
    }

    pub(in crate::panel) fn render(
        &self,
        id: String,
        mono: gpui_kit::SharedString,
    ) -> impl IntoElement {
        // SelectableText shapes the original string, including newlines, tabs
        // and leading spaces. Copy uses the same original string. The retained
        // leaf reuses its TextLayout across stable frames instead of rebuilding
        // a fresh StyledText on each wheel redraw.
        div()
            .min_w_0()
            .w_full()
            .when(self.has_surface(), |body| body.font_family(mono))
            .child(self.document.document(id, self.text.clone()).render_plain())
    }

    pub(in crate::panel) fn render_markdown(
        &self,
        id: String,
        tokens: &crate::theme::MaterialTokens,
        mono: gpui_kit::SharedString,
    ) -> impl IntoElement {
        self.document.render_markdown(
            self.document.document(id, self.text.clone()),
            tokens,
            mono,
            None,
            crate::theme::typography::BODY_MEDIUM,
        )
    }
}

/// Preserve additional envelope fields without rendering a second payload.
/// An unfamiliar envelope is represented once in full by its owning section.
pub(in crate::panel) struct Metadata {
    pub(in crate::panel) contents: Vec<Content>,
    pub(in crate::panel) owns_payload: bool,
}
impl std::ops::Deref for Metadata {
    type Target = [Content];
    fn deref(&self) -> &Self::Target {
        &self.contents
    }
}
pub(in crate::panel) fn metadata(
    raw: &Value,
    details: Option<&Value>,
    blocks: &[ContentBlock],
    role: &MessageRole,
) -> Metadata {
    if blocks.iter().any(|block| match block {
        ContentBlock::Unknown(value) => value == raw,
        ContentBlock::Text(text) => {
            raw.as_str() == Some(text)
                || serde_json::from_str::<Value>(text).is_ok_and(|value| &value == raw)
        }
        _ => false,
    }) {
        return Metadata {
            contents: details
                .filter(|details| *details != raw)
                .map(Content::json)
                .into_iter()
                .collect(),
            owns_payload: false,
        };
    }
    let Some(map) = raw.as_object() else {
        let mut contents = if raw.is_null() {
            vec![]
        } else {
            vec![Content::json(raw)]
        };
        if let Some(details) = details.filter(|details| {
            *details != raw
                && !blocks.iter().any(|block| match block {
                    ContentBlock::Unknown(value) => value == *details,
                    ContentBlock::Text(text) => {
                        details.as_str() == Some(text)
                            || serde_json::from_str::<Value>(text)
                                .is_ok_and(|value| &value == *details)
                    }
                    _ => false,
                })
        }) {
            contents.push(Content::json(details));
        }
        return Metadata {
            contents,
            owns_payload: false,
        };
    };
    let known = map.get("role").and_then(Value::as_str).is_some()
        || matches!(map.get("type").and_then(Value::as_str), Some("message"));
    if !known {
        return full_envelope(raw, details);
    }
    let mut distinct = map.clone();
    // Only remove content when its typed representation proves correspondence.
    if let Some(value) = distinct.get("content") {
        let remaining = match value {
            Value::String(text) if blocks == [ContentBlock::Text(text.clone())] => Some(None),
            Value::Array(values) if values.len() == blocks.len() => values
                .iter()
                .zip(blocks)
                .map(|(value, block)| block_metadata(value, block))
                .collect::<Option<Vec<_>>>()
                .map(|remaining| {
                    if remaining
                        .iter()
                        .all(|value| value.as_object().is_some_and(|value| value.is_empty()))
                    {
                        None
                    } else {
                        Some(Value::Array(remaining))
                    }
                }),
            _ => None,
        };
        match remaining {
            None => return full_envelope(raw, details),
            Some(None) => {
                distinct.remove("content");
            }
            Some(Some(value)) => {
                distinct.insert("content".into(), value);
            }
        }
    }
    // The typed role supplies row semantics. Operation identifiers and other
    // metadata keep their original hierarchy in the owning detail section.
    let represented_role = match role {
        MessageRole::System => "system",
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
        MessageRole::ToolResult => "toolResult",
        MessageRole::BashExecution => "bashExecution",
        MessageRole::BranchSummary => "branchSummary",
        MessageRole::CompactionSummary => "compactionSummary",
        MessageRole::Custom(_) | MessageRole::Unknown(_) => "",
    };
    if !represented_role.is_empty()
        && distinct.get("role").and_then(Value::as_str) == Some(represented_role)
    {
        distinct.remove("role");
    }
    if distinct.get("type").and_then(Value::as_str) == Some("message") {
        distinct.remove("type");
    }
    let distinct_from_payload = |details: &Value| {
        !blocks.iter().any(|block| match block {
            ContentBlock::Unknown(raw) => raw == details,
            ContentBlock::Text(text) => {
                details.as_str() == Some(text)
                    || serde_json::from_str::<Value>(text).is_ok_and(|value| &value == details)
            }
            ContentBlock::ToolCall {
                arguments,
                argument_buffer,
                ..
            } => {
                arguments == details
                    && (argument_buffer.is_empty()
                        || serde_json::from_str::<Value>(argument_buffer)
                            .is_ok_and(|value| &value == arguments))
            }
            _ => false,
        })
    };
    if distinct
        .get("details")
        .is_some_and(|value| !distinct_from_payload(value))
    {
        distinct.remove("details");
    }
    let mut additional = None;
    if let Some(details) = details.filter(|value| *value != raw && distinct_from_payload(value)) {
        match distinct.get("details") {
            Some(existing) if existing != details => additional = Some(Content::json(details)),
            None => {
                distinct.insert("details".into(), details.clone());
            }
            _ => {}
        }
    }
    let mut contents = if distinct.is_empty() {
        vec![]
    } else {
        vec![Content::json(&Value::Object(distinct))]
    };
    contents.extend(additional);
    Metadata {
        contents,
        owns_payload: false,
    }
}

fn block_metadata(value: &Value, block: &ContentBlock) -> Option<Value> {
    if matches!(block,ContentBlock::Unknown(raw) if raw==value) {
        return Some(Value::Object(Default::default()));
    }
    let mut remaining = value.as_object()?.clone();
    let keys: &[&str] = match block {
        ContentBlock::Text(text)
            if value.get("type").and_then(Value::as_str) == Some("text")
                && value.get("text").and_then(Value::as_str) == Some(text) =>
        {
            &["type", "text"]
        }
        ContentBlock::Thinking(text)
            if value.get("type").and_then(Value::as_str) == Some("thinking")
                && value.get("thinking").and_then(Value::as_str) == Some(text) =>
        {
            &["type", "thinking"]
        }
        ContentBlock::ToolCall {
            id,
            name,
            arguments,
            ..
        } if value.get("type").and_then(Value::as_str) == Some("toolCall")
            && value.get("id").and_then(Value::as_str) == Some(id)
            && value.get("name").and_then(Value::as_str) == Some(name)
            && value.get("arguments") == Some(arguments) =>
        {
            &["type", "name", "arguments"]
        }
        ContentBlock::Image { mime_type, data }
            if value.get("type").and_then(Value::as_str) == Some("image")
                && match (value.get("mimeType"), mime_type) {
                    (Some(Value::String(raw)), Some(mime)) => raw == mime,
                    (None, None) => true,
                    _ => false,
                }
                && match (value.get("data"), data) {
                    (Some(Value::String(raw)), Some(payload)) => raw == payload,
                    (None, None) => true,
                    _ => false,
                } =>
        {
            &["type", "mimeType", "data"]
        }
        _ => return None,
    };
    for key in keys {
        remaining.remove(*key);
    }
    Some(Value::Object(remaining))
}

fn full_envelope(raw: &Value, _details: Option<&Value>) -> Metadata {
    // An unproven content envelope owns its whole payload once. Independent
    // secondary metadata is suppressed under R36, so only the primary envelope
    // becomes the owning section content.
    Metadata {
        contents: vec![Content::json(raw)],
        owns_payload: raw.get("content").is_some(),
    }
}
