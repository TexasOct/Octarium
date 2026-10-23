//! Tool-specific header data. Full payloads belong to detail sections.
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::panel) struct ToolSummary {
    pub(in crate::panel) target: Option<String>,
    pub(in crate::panel) preview: String,
}

pub(in crate::panel) fn bounded(text: &str) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = normalized.chars();
    let prefix: String = chars.by_ref().take(60).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.trim().is_empty() => Some(text.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub(in crate::panel) fn value_preview(value: &Value) -> String {
    fn collect(value: &Value, parts: &mut Vec<String>) {
        if let Some(text) = scalar(value) {
            parts.push(text);
            return;
        }
        match value {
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

pub(in crate::panel) fn input(name: &str, arguments: &Value, incomplete: &str) -> ToolSummary {
    let file = matches!(
        name,
        "read"
            | "write"
            | "edit"
            | "Read"
            | "Write"
            | "Edit"
            | "functions.read"
            | "functions.write"
            | "functions.edit"
            | "apply_patch"
    );
    let execution = matches!(
        name,
        "bash" | "Bash" | "exec" | "execute" | "ctx_execute" | "functions.bash"
    );
    let delegation = matches!(
        name,
        "agent" | "task" | "subagent" | "trellis_subagent" | "BranchAgent" | "pi-worker"
    );
    let target = if file {
        ["path", "filePath"]
            .iter()
            .find_map(|key| arguments.get(*key).and_then(Value::as_str))
            .map(str::to_owned)
    } else {
        None
    };
    let preferred = if execution {
        &["command", "language", "intent"][..]
    } else if delegation {
        &["description", "task", "prompt"][..]
    } else {
        &[][..]
    };
    let mut parts: Vec<String> = preferred
        .iter()
        .filter_map(|key| arguments.get(*key).and_then(scalar))
        .collect();
    if parts.is_empty() {
        if let Some(map) = arguments.as_object() {
            parts = map
                .iter()
                .filter(|(key, _)| !(file && matches!(key.as_str(), "path" | "filePath")))
                .filter_map(|(_, value)| scalar(value))
                .collect();
        } else if let Some(text) = scalar(arguments) {
            parts.push(text);
        }
    }
    let preview = if !incomplete.is_empty()
        && parts.is_empty()
        && !incomplete.trim_start().starts_with(['{', '['])
    {
        bounded(incomplete)
    } else {
        bounded(&parts.join(" · "))
    };
    ToolSummary { target, preview }
}

#[cfg(test)]
mod tests {
    use super::{bounded, input};
    use serde_json::json;
    #[test]
    fn targets_are_explicit_and_not_repeated_in_preview() {
        let header = input(
            "read",
            &json!({"path":"/repo/src/main.rs", "offset":12}),
            "",
        );
        assert_eq!(header.target.as_deref(), Some("/repo/src/main.rs"));
        assert_eq!(header.preview, "12");
        assert_eq!(
            input("unknown", &json!({"text":"see /repo/file.txt"}), "").target,
            None
        );
    }
    #[test]
    fn summaries_preserve_punctuation_and_unicode() {
        assert_eq!(
            bounded("  [done]  \"quoted\"\n\tvalue"),
            "[done] \"quoted\" value"
        );
        assert_eq!(bounded(&"界".repeat(61)), format!("{}…", "界".repeat(60)));
    }
}
