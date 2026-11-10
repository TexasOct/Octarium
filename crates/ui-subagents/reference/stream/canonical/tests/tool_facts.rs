use octarium_domain::session::{
    activity::ActivityState,
    event::SessionEvent,
    message::{ContentBlock, MessageRole, NormalizedMessage},
    subagents::ChildMessageEvidence,
};

use super::*;

fn call(name: &str) -> octarium_domain::TimelineItem {
    octarium_domain::TimelineItem::HistoryMessage(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: "call".into(),
            name: name.into(),
            arguments: json!({"typed":"args"}),
            argument_buffer: String::new(),
        }],
        json!({}),
    ))
}
fn evidence(name: &str) -> ChildMessageEvidence {
    ChildMessageEvidence {
        message: NormalizedMessage::new(MessageRole::ToolResult, vec![], json!({})),
        append_message: false,
        execution: vec![
            SessionEvent::ToolOutputUpdated {
                tool_call_id: "call".into(),
                tool_name: name.into(),
                blocks: vec![ContentBlock::Text("final".into())],
                final_output: true,
            },
            SessionEvent::ToolEnd {
                state: octarium_domain::session::activity::ActivityState::Succeeded,
                tool_call_id: "call".into(),
                tool_name: name.into(),
                result: json!({}),
                is_error: false,
                execution_duration: None,
                projection: None,
            },
        ],
    }
}

#[test]
fn child_output_recovers_only_one_exact_historical_invocation() {
    for calls in [
        vec![call("other")],
        vec![call("source-tool"), call("source-tool")],
        vec![call("source-tool"), call("other")],
    ] {
        let mut state = ConversationState::default();
        state.timeline = calls;
        assert!(!apply_execution(&mut state, &evidence("source-tool")));
        assert!(
            state.activities.is_empty(),
            "name mismatch or duplicate identity cannot create phantom activity"
        );
    }
    let mut state = ConversationState::default();
    state.timeline.push(call("source-tool"));
    assert!(!apply_execution(&mut state, &evidence("source-tool")));
    assert_eq!(state.activities["call"].label, "source-tool");
    assert_eq!(state.activities["call"].state, ActivityState::Succeeded);
    assert!(
        state.activities["call"].output_final,
        "output annotation must precede the real end"
    );
    assert_eq!(
        state.activities["call"].output.as_ref().unwrap(),
        &[ContentBlock::Text("final".into())]
    );
}
