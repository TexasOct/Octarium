//! A fence is process data only when a neighboring invocation proves execution.
use std::ops::Range;

use crate::domain::session::message::ContentBlock;

pub(super) fn ranges(text: &str, evidence: &[&ContentBlock]) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let lines = text.split_inclusive('\n').collect::<Vec<_>>();
    let mut offset = 0;
    let mut opening = None;
    for line in lines {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if let Some((start, body_start, fence_len)) = opening {
            if trimmed.len() >= fence_len && trimmed.bytes().all(|byte| byte == b'`') {
                let body = text[body_start..offset].trim();
                let proven = !body.is_empty()
                    && evidence.iter().any(|block| {
                        let ContentBlock::ToolCall {
                            name,
                            arguments,
                            argument_buffer,
                            ..
                        } = block
                        else {
                            return false;
                        };
                        let buffered =
                            serde_json::from_str::<serde_json::Value>(argument_buffer).ok();
                        let arguments = buffered.as_ref().unwrap_or(arguments);
                        let name = name.rsplit('.').next().unwrap_or(name);
                        let execution = matches!(
                            name,
                            "bash"
                                | "Bash"
                                | "exec"
                                | "execute"
                                | "ctx_execute"
                                | "ctx_execute_file"
                                | "ctx_batch_execute"
                        );
                        let exact = execution
                            && ["code", "command", "script", "input"].iter().any(|key| {
                                arguments
                                    .get(key)
                                    .and_then(serde_json::Value::as_str)
                                    .is_some_and(|value| value.trim() == body)
                            });
                        // A boolean workflow flag carries no consumed-source identity.
                        // Provider message adjacency does not prove the harness's reply-level
                        // designation; require the script actually carried by the invocation.
                        let workflow = name == "subagent"
                            && arguments
                                .get("workflow")
                                .and_then(serde_json::Value::as_bool)
                                == Some(true)
                            && ["code", "script", "input"].iter().any(|key| {
                                arguments
                                    .get(key)
                                    .and_then(serde_json::Value::as_str)
                                    .is_some_and(|value| value.trim() == body)
                            });
                        exact || workflow
                    });
                if proven {
                    let end = offset + line.len();
                    let whitespace = text[end..].len() - text[end..].trim_start().len();
                    ranges.push(start..end + whitespace);
                }
                opening = None;
            }
        } else {
            let fence_len = trimmed.bytes().take_while(|byte| *byte == b'`').count();
            if fence_len >= 3 {
                let language = &trimmed[fence_len..];
                if !language.contains('`') {
                    opening = Some((offset, offset + line.len(), fence_len));
                }
            }
        }
        offset += line.len();
    }
    ranges
}

pub(super) fn summary(source: &str) -> String {
    super::tool_summary::bounded(
        source
            .lines()
            .skip(1)
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
            .trim(),
    )
}

/// Mirrors pi-subagents 0.80.0 `extension/reply-workflow-script.js`.
/// This is designated input in a completed original assistant message, not a
/// receipt of execution or success. Never apply this selector to a draft or a
/// neighboring message. All text participates in ambiguity checks.
pub(super) fn workflow_range(blocks: &[ContentBlock]) -> Option<(usize, Range<usize>)> {
    let calls = blocks
        .iter()
        .filter_map(|block| match block {
            ContentBlock::ToolCall {
                id,
                name,
                arguments,
                ..
            } if name == "subagent"
                && (arguments.get("workflow") == Some(&serde_json::Value::Bool(true))
                    || arguments
                        .get("workflow")
                        .and_then(serde_json::Value::as_str)
                        == Some("true")) =>
            {
                Some((id, arguments))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let [(id, arguments)] = calls.as_slice() else {
        return None;
    };
    if id.trim().is_empty()
        || ["action", "agent", "task", "step"]
            .iter()
            .any(|field| arguments.get(field).is_some())
        || blocks
            .iter()
            .filter(
                |block| matches!(block, ContentBlock::ToolCall { id: other, .. } if other == *id),
            )
            .count()
            != 1
    {
        return None;
    }
    let mut text = String::new();
    let mut spans = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        if let ContentBlock::Text(source) = block {
            if !spans.is_empty() {
                text.push('\n');
            }
            let start = text.len();
            text.push_str(source);
            spans.push((index, start..text.len()));
        }
    }
    let mut tagged = Vec::new();
    let mut plain = Vec::new();
    let mut fence: Option<(u8, usize, u8, usize, usize)> = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let raw = line.strip_suffix('\n').unwrap_or(line);
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let marker = raw.as_bytes().first().copied().unwrap_or_default();
        let length = raw.bytes().take_while(|byte| *byte == marker).count();
        if let Some((opening_marker, opening_length, kind, start, body_start)) = fence {
            if marker == opening_marker
                && length >= opening_length
                && raw[length..]
                    .bytes()
                    .all(|byte| matches!(byte, b' ' | b'\t'))
            {
                if kind != 0 {
                    let range = start..offset + line.strip_suffix('\n').unwrap_or(line).len();
                    let body = &text[body_start..offset];
                    // The producer uses ECMAScript trim for the empty check.
                    let empty = body
                        .chars()
                        .all(|ch| (ch.is_whitespace() && ch != '\u{85}') || ch == '\u{feff}');
                    if kind == 2 {
                        tagged.push((range, empty));
                    } else {
                        plain.push((range, empty));
                    }
                }
                fence = None;
            }
        } else if matches!(marker, b'`' | b'~') && length >= 3 {
            let kind = match raw.trim_end_matches([' ', '\t']) {
                "```js workflow" | "```javascript workflow" => 2,
                "```js" | "```javascript" => 1,
                _ => 0,
            };
            fence = Some((marker, length, kind, offset, offset + line.len()));
        }
        offset += line.len();
    }
    if fence.is_some_and(|(_, _, kind, _, _)| kind == 2 || (kind == 1 && tagged.is_empty())) {
        return None;
    }
    let selected = if tagged.is_empty() { &plain } else { &tagged };
    let [(range, false)] = selected.as_slice() else {
        return None;
    };
    // Selection across text blocks is valid upstream, but remains visible here
    // until the display can preserve a fence spanning those separate sources.
    let (index, span) = spans
        .iter()
        .find(|(_, span)| range.start >= span.start && range.end <= span.end)?;
    let mut local = range.start - span.start..range.end - span.start;
    if let ContentBlock::Text(source) = &blocks[*index] {
        local.end += source[local.end..].len() - source[local.end..].trim_start().len();
    }
    Some((*index, local))
}

/// Draft-only presentation. AST positions preserve authored bytes, including an
/// unfinished fence; this does not provide any evidence of execution.
pub(super) fn preview_ranges(text: &str) -> Vec<Range<usize>> {
    let Ok(root) = markdown::to_mdast(text, &markdown::ParseOptions::gfm()) else {
        return Vec::new();
    };
    root.children()
        .into_iter()
        .flatten()
        .filter_map(|node| {
            if !matches!(node, markdown::mdast::Node::Code(_)) {
                return None;
            }
            let position = node.position()?;
            let start = position.start.offset;
            // Indented code keeps its existing prose presentation.
            let source = text[start..].trim_start_matches(' ');
            if !source.starts_with("```") && !source.starts_with("~~~") {
                return None;
            }
            let end = position.end.offset;
            let whitespace = text[end..].len() - text[end..].trim_start().len();
            Some(start..end + whitespace)
        })
        .collect()
}
