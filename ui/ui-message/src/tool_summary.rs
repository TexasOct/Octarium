//! Layout-only summaries. Agent adapters own tool names and argument semantics.
use octarium_domain::session::tool::{ToolCategory, ToolPresentation};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct ToolSummary {
    pub category: ToolCategory,
    pub target: Option<String>,
    pub preview: String,
}

pub fn bounded(text: &str) -> String {
    let visible = octarium_ui_text::ansi::visible_text(text);
    let normalized = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = normalized.chars();
    let prefix: String = chars.by_ref().take(60).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

pub fn presentation(facts: Option<&ToolPresentation>) -> ToolSummary {
    facts
        .map(|facts| ToolSummary {
            category: facts.category,
            target: facts.target.clone(),
            preview: bounded(&facts.preview),
        })
        .unwrap_or_default()
}

pub(crate) fn value_preview(value: &Value) -> String {
    fn collect(value: &Value, parts: &mut Vec<String>) {
        match value {
            Value::String(text) if !text.trim().is_empty() => parts.push(text.clone()),
            Value::Number(_) | Value::Bool(_) => parts.push(value.to_string()),
            Value::Object(map) => {
                for value in map.values() {
                    collect(value, parts);
                }
            }
            Value::Array(values) => {
                for value in values {
                    collect(value, parts);
                }
            }
            _ => {}
        }
    }
    let mut parts = Vec::new();
    collect(value, &mut parts);
    bounded(&parts.join(" · "))
}

#[cfg(test)]
mod tests;
