//! Backend-backed projection scenarios belong to the session integration layer.
use projection::{DisplayBody, Presentation, SectionKind};
use serde_json::json;

use super::stream_adapters::{LegacyPresentation, apply_pi_event, normalize_items};
use crate::{
    domain::{
        DiagnosticOrigin, MarkerKind, RuntimeState, SessionId, SessionSummary, TimelineItem,
        TimelineMarker, TimelineSource, UnknownTimelineItem,
        session::message::{
            ContentBlock, ExtensionNotificationLevel, MessageDelta, MessageRole, MessageVisibility,
            NormalizedMessage, PayloadCoverage,
        },
    },
    panel::stream::presentation as projection,
    pi::protocol::PiEvent,
    sessions::SessionResource,
};

fn resource(items: Vec<TimelineItem>) -> SessionResource {
    let mut resource = SessionResource::new(SessionSummary {
        id: SessionId::new("projection"),
        session_file: None,
        workspace_root: "/workspace".into(),
        name: None,
        first_message: None,
        name_display: None,
        last_activity: 0,
        runtime_state: RuntimeState::Idle,
        unread_activity: false,
    });
    resource.conversation_mut().timeline = normalize_items(items);
    resource
}
fn call(id: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: id.into(),
            name: "read".into(),
            arguments: json!({"path":format!("/repo/{id}.rs")}),
            argument_buffer: String::new(),
        }],
        json!({"role":"assistant"}),
    ))
}
fn result(id: &str) -> TimelineItem {
    let mut message = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text(format!("output {id}"))],
        json!({"role":"toolResult"}),
    );
    message.tool_call_id = Some(id.into());
    message.tool_name = Some("read".into());
    TimelineItem::Message(message)
}
fn pairs(p: &Presentation) -> usize {
    p.rows.iter().filter(|r| matches!(&r.body, DisplayBody::Information(info) if info.sections.iter().any(|s| s.kind == SectionKind::Input) && info.sections.iter().any(|s| s.kind == SectionKind::Output))).count()
}
fn recovered(p: &Presentation) -> String {
    p.rows
        .iter()
        .flat_map(|r| match &r.body {
            DisplayBody::Information(info) => info
                .sections
                .iter()
                .flat_map(|s| s.contents.iter())
                .map(|c| c.text.to_string())
                .collect::<Vec<_>>(),
            DisplayBody::Prose { blocks, .. } => blocks
                .iter()
                .filter_map(|b| b.text.as_ref().map(|t| t.to_string()))
                .collect(),
            _ => vec![],
        })
        .collect::<Vec<_>>()
        .join("\n")
}

mod execution_and_payloads;
mod history_reconciliation;
mod mixed_messages;
mod pairing_boundaries;
mod pairing_identity;
mod stream_handoff;
