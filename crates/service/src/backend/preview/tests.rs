use octarium_agent_protocol::{AgentEnvelope, AgentEvent, AgentObservation};
use octarium_domain::{
    SessionId, SessionSummary,
    session::{
        event::SessionEvent,
        message::{ContentBlock, MessageRole, NormalizedMessage},
    },
};
use octarium_logging::validate_inventory;
use octarium_sessions::resource::SessionResource;

use super::*;

#[test]
fn preview_admission_event_inventory_is_valid_and_bounded() {
    validate_inventory(EVENT_INVENTORY).expect("preview admission schema inventory");
    assert_eq!(EVENT_INVENTORY.len(), 2);
    assert_eq!(ADMISSION_BLOCKED.fields().len(), 6);
    assert_eq!(ADMISSION_QUEUE_RESUMED.fields().len(), 1);
}

#[test]
fn admission_announcements_are_per_reason_transition_not_per_pump() {
    let summary = SessionSummary {
        id: SessionId::new("preview-pressure"),
        session_file: None,
        workspace_root: std::path::PathBuf::from("/workspace"),
        name: None,
        first_message: None,
        name_display: None,
        last_activity: 0,
        runtime_state: crate::domain::RuntimeState::Idle,
        unread_activity: false,
    };
    let mut resource = SessionResource::new(summary);
    resource.attach_runtime(1).unwrap();
    let event = AgentEnvelope {
        session_id: SessionId::new("preview-pressure"),
        generation: 1,
        observation: AgentObservation::synthetic(),
        kind: AgentEvent::Session(SessionEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("secret-body-sentinel".into())],
                serde_json::Value::Null,
            ),
        }),
    };
    let required = PreviewUsage {
        previews: 129,
        payload_bytes: 19,
    };
    let mut pressure = PreviewPressure::capture(&event, &resource, Some(required));
    assert!(pressure.should_announce());
    assert!(!pressure.should_announce(), "repeated pumps stay quiet");
    pressure.source_changed();
    assert!(pressure.should_announce(), "reason transition warns once");
    assert!(!pressure.should_announce());
    assert!(
        std::mem::size_of::<PreviewPressure>() < 512,
        "blocked pressure is metadata only, independent of payload size"
    );
}

#[test]
fn recheck_records_same_owner_scalar_facts_without_reopening_the_source_fence() {
    let summary = SessionSummary {
        id: SessionId::new("preview-recheck"),
        session_file: None,
        workspace_root: std::path::PathBuf::from("/workspace"),
        name: None,
        first_message: None,
        name_display: None,
        last_activity: 0,
        runtime_state: crate::domain::RuntimeState::Idle,
        unread_activity: false,
    };
    let mut resource = SessionResource::new(summary);
    resource.attach_runtime(1).unwrap();
    let event = AgentEnvelope {
        session_id: SessionId::new("preview-recheck"),
        generation: 1,
        observation: AgentObservation::synthetic(),
        kind: AgentEvent::Session(SessionEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("recheck-body-sentinel".into())],
                serde_json::Value::Null,
            ),
        }),
    };
    let required = PreviewUsage {
        previews: 129,
        payload_bytes: 19,
    };
    let mut pressure = PreviewPressure::capture(&event, &resource, Some(required));
    assert!(pressure.facts_match(&resource));
    assert!(pressure.source_matches(&resource));
    assert!(
        pressure.should_announce(),
        "the first refusal announces once"
    );
    assert!(!pressure.should_announce(), "a repeated pump stays quiet");

    resource.conversation_mut();
    assert!(
        !pressure.facts_match(&resource),
        "a real transcript revision invalidates the recorded scalar facts"
    );

    let rechecked = PreviewUsage {
        previews: 129,
        payload_bytes: 23,
    };
    pressure.record_recheck(&resource, rechecked);
    assert!(
        pressure.facts_match(&resource),
        "record_recheck stores the same facts that gates the next pump"
    );
    assert!(pressure.facts_match(&resource));
    assert!(pressure.facts_match(&resource));
    assert_eq!(pressure.required, Some(rechecked));
    assert!(
        pressure.source_matches(&resource),
        "recheck keeps the retained owner and history source"
    );
    assert!(
        !pressure.should_announce(),
        "recheck must not re-announce the unchanged reason"
    );

    pressure.source_changed();
    assert!(pressure.is_source_changed());
    assert!(
        pressure.should_announce(),
        "the source transition announces once"
    );
    resource.conversation_mut();
    pressure.record_recheck(&resource, rechecked);
    assert!(
        pressure.is_source_changed(),
        "a recheck never clears the sticky source fence"
    );
    assert!(
        pressure.facts_match(&resource),
        "the rechecked scalar facts are current"
    );
    assert!(
        !pressure.should_announce(),
        "the source transition is not announced per pump"
    );
}

#[test]
fn preview_event_schema_exposes_no_body_or_path_fields() {
    for spec in EVENT_INVENTORY {
        for field in spec.fields() {
            let name = field.name();
            assert!(
                !name.contains("body")
                    && !name.contains("delta")
                    && !name.contains("raw")
                    && !name.contains("path")
                    && !name.contains("token"),
                "unsafe field name: {name}"
            );
        }
    }
}
