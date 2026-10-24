use super::{Content, ContentKind, metadata};
use crate::domain::MarkerKind;
use crate::domain::session::message::{ContentBlock, MessageRole};
use serde_json::json;

#[test]
fn compaction_metadata_does_not_repeat_the_represented_summary() {
    let summary = "## Context\n\nComplete summary\n";
    let raw = json!({"role":"compactionSummary", "summary":summary, "tokensBefore":8192});
    let blocks = vec![ContentBlock::Text(summary.into())];
    let result = metadata(&raw, None, &blocks, &MessageRole::CompactionSummary);
    assert!(!result.owns_payload);
    assert_eq!(result.contents.len(), 1);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&result.contents[0].text).unwrap(),
        json!({"tokensBefore":8192})
    );
    let unmatched = metadata(
        &raw,
        None,
        &[ContentBlock::Text("different".into())],
        &MessageRole::CompactionSummary,
    );
    assert!(unmatched.contents[0].text.contains("Complete summary"));
}

#[test]
fn marker_values_are_complete_plain_text_and_other_markers_keep_raw() {
    let long_model = "a-long-model-identifier-".repeat(8);
    for (kind, detail, raw) in [
        (
            MarkerKind::ModelChange,
            "openai / gpt-6.1-sol".to_owned(),
            json!({"type":"model_change","provider":"openai","modelId":"gpt-6.1-sol","id":"model","parentId":"previous","timestamp":"2026-10-03T16:15:44.184Z"}),
        ),
        (
            MarkerKind::ModelChange,
            format!("openai / {long_model}"),
            json!({"provider":"openai","modelId":long_model}),
        ),
        (
            MarkerKind::ModelChange,
            "openai".to_owned(),
            json!({"provider":"openai"}),
        ),
        (
            MarkerKind::ModelChange,
            "model-only".to_owned(),
            json!({"modelId":"model-only"}),
        ),
        (
            MarkerKind::ThinkingLevelChange,
            "low".to_owned(),
            json!({"type":"thinking_level_change","thinkingLevel":"low"}),
        ),
        (
            MarkerKind::ThinkingLevelChange,
            "xhigh".to_owned(),
            json!({"type":"thinking_level_change","thinkingLevel":"xhigh"}),
        ),
        (
            MarkerKind::BackgroundTask,
            "cargo test".to_owned(),
            json!({"detail":"cargo test","result":{"code":0}}),
        ),
    ] {
        let contents = Content::marker_details(kind, Some(&detail), Some(&raw));
        assert_eq!(contents.len(), 1, "{kind:?}");
        if kind == MarkerKind::BackgroundTask {
            assert_eq!(contents[0].kind, ContentKind::Json);
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&contents[0].text).unwrap(),
                raw
            );
        } else {
            assert_eq!(contents[0].kind, ContentKind::Text);
            assert_eq!(contents[0].text.as_ref(), detail);
        }
    }
}

#[test]
fn unmatched_marker_details_remain_complete_and_independent() {
    let detail = "Additional complete details\n\twith whitespace";
    for (kind, raw) in [
        (MarkerKind::BackgroundTask, json!({"detail":"different"})),
        (MarkerKind::Subagent, json!({"detail":{"unparsed":detail}})),
    ] {
        let contents = Content::marker_details(kind, Some(detail), Some(&raw));
        assert_eq!(contents.len(), 2);
        assert_eq!(contents[0].text.as_ref(), detail);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&contents[1].text).unwrap(),
            raw
        );
    }
    let contents = Content::marker_details(MarkerKind::ModelChange, Some(detail), None);
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0].text.as_ref(), detail);
}

#[test]
fn model_and_level_fallbacks_use_only_nonempty_explicit_strings() {
    for (kind, raw, expected) in [
        (
            MarkerKind::ModelChange,
            json!({"provider":"openai","modelId":"full-model"}),
            Some("openai / full-model"),
        ),
        (
            MarkerKind::ModelChange,
            json!({"provider":{},"modelId":"model"}),
            Some("model"),
        ),
        (
            MarkerKind::ModelChange,
            json!({"provider":"provider","modelId":42}),
            Some("provider"),
        ),
        (
            MarkerKind::ModelChange,
            json!({"provider":[],"modelId":{}}),
            None,
        ),
        (
            MarkerKind::ThinkingLevelChange,
            json!({"thinkingLevel":"xhigh"}),
            Some("xhigh"),
        ),
        (
            MarkerKind::ThinkingLevelChange,
            json!({"thinkingLevel":{},"detail":"invented"}),
            None,
        ),
        (
            MarkerKind::ThinkingLevelChange,
            json!({"thinkingLevel":"  "}),
            None,
        ),
    ] {
        let original = raw.clone();
        for detail in [None, Some("  ")] {
            let contents = Content::marker_details(kind, detail, Some(&raw));
            assert_eq!(contents.first().map(|c| c.text.as_ref()), expected);
            assert_eq!(contents.len(), usize::from(expected.is_some()));
            assert!(contents.iter().all(|c| c.kind == ContentKind::Text));
        }
        let contents = Content::marker_details(kind, Some("normalized\n\tcomplete"), Some(&raw));
        assert_eq!(contents.len(), 1);
        assert_eq!(contents[0].text.as_ref(), "normalized\n\tcomplete");
        assert_eq!(raw, original);
    }
    assert!(Content::marker_details(MarkerKind::ModelChange, None, None).is_empty());
}

#[test]
fn distinct_envelope_metadata_survives_without_a_second_payload() {
    let text = "full output with spaces\n\tcolumn";
    let blocks = vec![ContentBlock::Text(text.into())];
    let raw = json!({"role":"toolResult","content":[{"type":"text","text":text}],"details":{"exitCode":0,"nested":{"signal":null}},"timestamp":10});
    let sections = metadata(&raw, raw.get("details"), &blocks, &MessageRole::ToolResult);
    assert_eq!(sections.len(), 1);
    let remaining: serde_json::Value = serde_json::from_str(&sections[0].text).unwrap();
    assert_eq!(
        remaining,
        json!({"details":{"exitCode":0,"nested":{"signal":null}},"timestamp":10})
    );
    assert!(!sections[0].text.contains(text));
    assert_eq!(Content::blocks(&blocks, true)[0].text.as_ref(), text);
}

#[test]
fn equal_structured_details_are_omitted_but_distinct_values_remain() {
    let value = json!({"code":0});
    let blocks = vec![ContentBlock::Text(value.to_string())];
    let raw = json!({"role":"toolResult","content":[{"type":"text","text":value.to_string()}],"details":value});
    assert!(metadata(&raw, raw.get("details"), &blocks, &MessageRole::ToolResult).is_empty());
    let distinct = json!({"code":1});
    let content = metadata(&raw, Some(&distinct), &blocks, &MessageRole::ToolResult);
    assert_eq!(content.len(), 1);
    assert!(content[0].text.contains('1'));
}

#[test]
fn conflicting_envelope_and_normalized_details_both_survive() {
    let raw = json!({"role":"toolResult","content":[{"type":"text","text":"done"}],"details":{"rawOnly":7}});
    let details = json!({"normalizedOnly":9});
    let sections = metadata(
        &raw,
        Some(&details),
        &[ContentBlock::Text("done".into())],
        &MessageRole::ToolResult,
    );
    let values: Vec<serde_json::Value> = sections
        .iter()
        .map(|s| serde_json::from_str(&s.text).unwrap())
        .collect();
    assert!(
        values
            .iter()
            .any(|v| v.get("details") == raw.get("details"))
    );
    assert!(values.contains(&details));

    let sections = metadata(
        &raw,
        Some(&json!("done")),
        &[ContentBlock::Text("done".into())],
        &MessageRole::ToolResult,
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&sections[0].text)
            .unwrap()
            .get("details"),
        raw.get("details")
    );
}

#[test]
fn incomplete_arguments_and_terminal_text_preserve_original_bytes() {
    let partial = "{\n  \"path\": \"未完成";
    let content = Content::arguments(&json!({}), partial);
    assert_eq!(content.kind, ContentKind::IncompleteJson);
    assert_eq!(content.text.as_ref(), partial);
    let terminal = "  before\n\tcolumn  spaces\n  after\n";
    let content = Content::terminal(terminal);
    assert_eq!(content.text.as_ref(), terminal);
    assert!(content.has_surface());
    assert!(!Content::text(terminal).has_surface());
}

#[test]
fn equal_plain_text_details_are_not_repeated() {
    let raw =
        json!({"role":"toolResult","content":[{"type":"text","text":"done"}],"details":"done"});
    assert!(
        metadata(
            &raw,
            Some(&json!("done")),
            &[ContentBlock::Text("done".into())],
            &MessageRole::ToolResult
        )
        .is_empty()
    );
    let text = "  { \"value\": 42 }\n";
    let content = Content::blocks(&[ContentBlock::Text(text.into())], false);
    assert_eq!(content[0].text.as_ref(), text);
}

#[test]
fn unproven_envelope_keeps_complete_raw_representation() {
    let raw = json!({"role":"toolResult","content":[{"type":"unrecognized","text":"output","unknownMetadata":{"x":1}}]});
    let content = metadata(
        &raw,
        None,
        &[ContentBlock::Text("output".into())],
        &MessageRole::ToolResult,
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&content[0].text).unwrap(),
        raw
    );
}

#[test]
fn additional_block_metadata_preserves_positions_and_does_not_repeat_text() {
    let raw = json!({"role":"assistant","content":[{"type":"text","text":"first"},{"type":"text","text":"second","textSignature":"sig"}],"provider":"p"});
    let metadata = metadata(
        &raw,
        None,
        &[
            ContentBlock::Text("first".into()),
            ContentBlock::Text("second".into()),
        ],
        &MessageRole::Assistant,
    );
    assert!(!metadata.owns_payload);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&metadata[0].text).unwrap(),
        json!({"content":[{}, {"textSignature":"sig"}],"provider":"p"})
    );
}

#[test]
fn raw_role_mismatches_and_custom_roles_remain_available() {
    let raw = json!({"role":"provider-role","content":[{"type":"text","text":"done"}]});
    for role in [
        MessageRole::ToolResult,
        MessageRole::Custom("provider-role".into()),
    ] {
        let contents = metadata(&raw, None, &[ContentBlock::Text("done".into())], &role);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&contents[0].text).unwrap(),
            json!({"role":"provider-role"})
        );
    }
}

#[test]
fn only_identified_source_read_output_becomes_code_and_thinking_stays_unfilled() {
    let text = "  fn main() {\n\tprintln!(\"hello\");\n}\n";
    let mut content = Content::text(text);
    content.read_output(Some("read"), Some("/repo/main.rs"));
    assert_eq!(content.kind, ContentKind::Code);
    assert_eq!(content.text.as_ref(), text);
    assert!(content.has_surface());
    let mut content = Content::text(text);
    content.read_output(Some("unknown"), Some("/repo/main.rs"));
    assert!(!content.has_surface());
    let content = Content::blocks(&[ContentBlock::Thinking("42".into())], true);
    assert!(!content[0].has_surface());
}

/// A 1x1 RGBA PNG: a real decodable payload, not just base64-shaped text.
const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

fn image(mime_type: Option<&str>, data: Option<&str>) -> ContentBlock {
    ContentBlock::Image {
        mime_type: mime_type.map(str::to_owned),
        data: data.map(str::to_owned),
    }
}

#[test]
fn image_payload_prepares_bytes_and_keeps_the_placeholder_when_unusable() {
    let decoded = super::image_decodes();
    let contents = Content::blocks(&[image(Some("image/png"), Some(PNG_1X1))], false);
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0].kind, ContentKind::Image);
    // The text representation survives beside the prepared bytes, so the
    // collapsed preview, the accessible label and Copy keep their wording.
    assert_eq!(contents[0].text.as_ref(), "[image: image/png]");
    let prepared = contents[0].image_payload().expect("prepared image");
    assert_eq!(prepared.format(), gpui_kit::ImageFormat::Png);
    assert_eq!(&prepared.bytes()[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(super::image_decodes(), decoded + 1);
    assert!(contents[0].has_surface());

    // Absent data never reaches the decoder; malformed base64 and a format
    // GPUI cannot read keep the same text placeholder as before this change.
    let absent = Content::blocks(&[image(Some("image/png"), None)], false);
    assert_eq!(super::image_decodes(), decoded + 1);
    for (mime_type, data, placeholder) in [
        (Some("image/png"), None, "[image: image/png]"),
        (Some("image/png"), Some("not*base64"), "[image: image/png]"),
        (
            Some("image/not-a-format"),
            Some("AA=="),
            "[image: image/not-a-format]",
        ),
        (None, Some("AA=="), "[image: unknown]"),
    ] {
        let contents = Content::blocks(&[image(mime_type, data)], false);
        assert_eq!(contents.len(), 1);
        assert_eq!(
            contents[0].kind,
            ContentKind::Text,
            "{mime_type:?} {data:?}"
        );
        assert!(contents[0].image_payload().is_none());
        assert_eq!(contents[0].text.as_ref(), placeholder);
    }
    assert_eq!(absent[0].kind, ContentKind::Text);
}

#[test]
fn image_content_correspondence_stays_conservative_on_any_mismatch() {
    let block = image(Some("image/png"), Some("AA=="));
    let raw = json!({
        "role": "toolResult",
        "content": [{"type": "image", "mimeType": "image/png", "data": "AA=="}],
    });
    let envelope = metadata(
        &raw,
        None,
        std::slice::from_ref(&block),
        &MessageRole::ToolResult,
    );
    assert!(!envelope.owns_payload);
    assert!(envelope.is_empty());

    for raw in [
        // The mime type, the payload or the block count disagree with the
        // normalized block, so the raw envelope must stay represented in full.
        json!({"role": "toolResult", "content": [{"type": "image", "mimeType": "image/jpeg", "data": "AA=="}]}),
        json!({"role": "toolResult", "content": [{"type": "image", "mimeType": "image/png", "data": "AQ=="}]}),
        json!({"role": "toolResult", "content": [
            {"type": "image", "mimeType": "image/png", "data": "AA=="},
            {"type": "text", "text": "extra"},
        ]}),
    ] {
        let envelope = metadata(
            &raw,
            None,
            std::slice::from_ref(&block),
            &MessageRole::ToolResult,
        );
        assert!(envelope.owns_payload, "{raw}");
        assert_eq!(envelope.len(), 1, "{raw}");
    }
}
