//! Complete detail payloads, formatted once during presentation projection.
use crate::domain::MarkerKind;
use crate::domain::session::message::{ContentBlock, MessageRole};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{IntoElement, ParentElement as _, SharedString, Styled as _, div};
use serde_json::Value;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ContentKind {
    Json,
    IncompleteJson,
    Text,
    Thinking,
    Code,
    Terminal,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Content {
    pub(super) kind: ContentKind,
    pub(super) text: SharedString,
    /// Markdown-structure eligibility, computed once per payload so stable
    /// content never rescans the whole string on ordinary wheel redraws.
    pub(super) markdown: bool,
}

impl Content {
    fn new(kind: ContentKind, text: SharedString) -> Self {
        let markdown = kind == ContentKind::Text
            && crate::ui::sessions::panel::markdown::has_markdown_structure(&text);
        Self {
            kind,
            text,
            markdown,
        }
    }
    pub(super) fn text(text: impl Into<String>) -> Self {
        Self::new(ContentKind::Text, SharedString::from(text.into()))
    }
    pub(super) fn terminal(text: impl Into<String>) -> Self {
        Self::new(ContentKind::Terminal, SharedString::from(text.into()))
    }
    pub(super) fn json(value: &Value) -> Self {
        Self::new(
            ContentKind::Json,
            SharedString::from(
                serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string()),
            ),
        )
    }
    pub(super) fn marker_details(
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
                    raw.get("detail").and_then(Value::as_str).map(str::to_owned)
                }
            };
            detail.is_some() && raw_detail.as_deref() == detail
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
    pub(super) fn arguments(value: &Value, buffer: &str) -> Self {
        if buffer.is_empty()
            || serde_json::from_str::<Value>(buffer).is_ok_and(|parsed| &parsed == value)
        {
            Self::json(value)
        } else {
            Self::new(ContentKind::IncompleteJson, SharedString::from(buffer))
        }
    }
    pub(super) fn blocks(blocks: &[ContentBlock], terminal: bool) -> Vec<Self> {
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
                ContentBlock::Image { mime_type } => Self::text(format!(
                    "[image: {}]",
                    mime_type.as_deref().unwrap_or("unknown")
                )),
            })
            .collect()
    }
    pub(super) fn has_surface(&self) -> bool {
        !matches!(self.kind, ContentKind::Text | ContentKind::Thinking)
    }

    pub(super) fn read_output(&mut self, tool: Option<&str>, target: Option<&str>) {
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

    pub(super) fn render(&self, id: String, mono: gpui_kit::SharedString) -> impl IntoElement {
        // SelectableText shapes the original string, including newlines, tabs
        // and leading spaces. Copy uses the same original string. The retained
        // leaf reuses its TextLayout across stable frames instead of rebuilding
        // a fresh StyledText on each wheel redraw.
        div()
            .min_w_0()
            .w_full()
            .when(self.has_surface(), |body| body.font_family(mono))
            .child(super::retained_text::render(id, self.text.clone()))
    }

    pub(super) fn render_markdown(
        &self,
        id: String,
        tokens: &crate::theme::MaterialTokens,
        mono: gpui_kit::SharedString,
    ) -> impl IntoElement {
        crate::ui::sessions::panel::markdown::render_shared(id, self.text.clone(), tokens, mono)
    }
}

/// Preserve additional envelope fields without rendering a second payload.
/// An unfamiliar envelope is represented once in full by its owning section.
pub(super) struct Metadata {
    pub(super) contents: Vec<Content>,
    pub(super) owns_payload: bool,
}
impl std::ops::Deref for Metadata {
    type Target = [Content];
    fn deref(&self) -> &Self::Target {
        &self.contents
    }
}
pub(super) fn metadata(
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
