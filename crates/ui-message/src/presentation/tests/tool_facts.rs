//! Source facts are rendered, never rediscovered from tool labels or JSON.
use minipi_domain::{
    ActivityKind, ActivityState,
    session::{
        message::PayloadCoverage,
        tool::{ToolCategory, ToolPresentation},
    },
};

use super::*;
use crate::presentation::SectionKind;

fn invocation(name: &str) -> NormalizedMessage {
    NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: "same".into(),
            name: name.into(),
            arguments: json!({"command":"fixture", "cwd":"/fixture", "timeout":12}),
            argument_buffer: String::new(),
        }],
        json!({}),
    )
}
fn completion(name: Option<&str>, state: ActivityState) -> NormalizedMessage {
    let mut result = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("result".into())],
        json!({}),
    );
    result.tool_call_id = Some("same".into());
    result.tool_name = name.map(Into::into);
    result.state = Some(state);
    let mut facts = ToolPresentation::default();
    facts.state = Some(state);
    result.result_presentation = Some(facts);
    result
}

#[test]
fn terminal_metadata_replaces_itself_and_final_absence_clears_it() {
    use minipi_domain::session::tool::TerminalObservation;
    let mut call = invocation("shell");
    let mut facts = ToolPresentation::default();
    facts.terminal = Some(TerminalObservation {
        process_id: Some("handle".into()),
        last_input: Some("".into()),
        ..Default::default()
    });
    call.tool_presentations.insert("same".into(), facts.clone());
    let mut initial = Presentation::default();
    initial.update_read(
        read(&[TimelineItem::Message(call.clone())], &BTreeMap::new()),
        |_, _| true,
    );
    let DisplayBody::Information(info) = &mut initial.rows[0].body else {
        panic!("tool")
    };
    for _ in 0..10 {
        Presentation::apply_tool_presentation(info, &facts);
    }
    assert_eq!(
        info.sections
            .iter()
            .filter(|section| section.kind == SectionKind::TerminalMetadata)
            .count(),
        1
    );
    let mut result = completion(Some("shell"), ActivityState::Succeeded);
    result.result_presentation = Some(ToolPresentation::default());
    let mut p = Presentation::default();
    let timeline = [TimelineItem::Message(call), TimelineItem::Message(result)];
    p.update_read(read(&timeline, &BTreeMap::new()), |_, _| true);
    let DisplayBody::Information(info) = &p.rows[0].body else {
        panic!("tool")
    };
    assert!(
        !info
            .sections
            .iter()
            .any(|section| section.kind == SectionKind::TerminalMetadata)
    );
}

#[test]
fn opaque_ordinary_and_empty_result_metadata_remains_inspectable_once() {
    for role in [
        MessageRole::Assistant,
        MessageRole::User,
        MessageRole::System,
        MessageRole::ToolResult,
    ] {
        for blocks in [vec![], vec![ContentBlock::Text("body".into())]] {
            let mut message =
                NormalizedMessage::new(role.clone(), blocks, json!({"envelope":"source"}));
            message.coverage = PayloadCoverage::normalized(vec![json!({"unrepresented":"kept"})]);
            let timeline = [TimelineItem::Message(message)];
            let activities = BTreeMap::new();
            let mut p = Presentation::default();
            p.update_read(read(&timeline, &activities), |_, _| true);
            let contents = p
                .rows
                .iter()
                .filter_map(|row| match &row.body {
                    DisplayBody::Information(info) => Some(info),
                    _ => None,
                })
                .flat_map(|info| &info.sections)
                .flat_map(|section| &section.contents)
                .map(|content| content.text.as_ref())
                .collect::<Vec<_>>()
                .join("\n");
            assert_eq!(
                contents.matches("unrepresented").count(),
                1,
                "role {role:?}"
            );
        }
        let mut source = NormalizedMessage::new(
            role.clone(),
            vec![ContentBlock::Text("not proven".into())],
            json!({"opaque":"once"}),
        );
        source.coverage = PayloadCoverage::source_envelope();
        let activities = BTreeMap::new();
        let mut p = Presentation::default();
        p.update_read(
            read(&[TimelineItem::Message(source)], &activities),
            |_, _| true,
        );
        assert_eq!(p.rows.len(), 1);
        assert!(
            matches!(&p.rows[0].body, DisplayBody::Information(info) if info.sections[0].contents[0].text.contains("opaque"))
        );
    }
}

#[test]
fn pairing_and_activity_state_require_the_same_invocation_name() {
    for name in [None, Some("different")] {
        let timeline = [
            TimelineItem::Message(invocation("agent-defined")),
            TimelineItem::Message(completion(name, ActivityState::Failed)),
        ];
        let mut wrong = ActivityItem::new(
            "same".into(),
            "different".into(),
            ActivityKind::Tool,
            ActivityState::Succeeded,
            None,
        );
        wrong.output = Some(vec![ContentBlock::Text("wrong output".into())]);
        let activities = BTreeMap::from([("same".into(), wrong)]);
        let mut p = Presentation::default();
        p.update_read(read(&timeline, &activities), |_, _| true);
        assert_eq!(
            p.rows.len(),
            2,
            "a bare ID cannot join different or absent names"
        );
        assert!(matches!(&p.rows[0].body, DisplayBody::Information(info) if info.state.is_none()));
    }
    for state in [
        ActivityState::Succeeded,
        ActivityState::Failed,
        ActivityState::Cancelled,
        ActivityState::Interrupted,
    ] {
        let timeline = [
            TimelineItem::Message(invocation("agent-defined")),
            TimelineItem::Message(completion(Some("agent-defined"), state)),
        ];
        let activities = BTreeMap::from([(
            "same".into(),
            ActivityItem::new(
                "same".into(),
                "agent-defined".into(),
                ActivityKind::Tool,
                ActivityState::Running,
                None,
            ),
        )]);
        let mut p = Presentation::default();
        p.update_read(read(&timeline, &activities), |_, _| true);
        assert_eq!(p.rows.len(), 1);
        assert!(
            matches!(&p.rows[0].body, DisplayBody::Information(info) if info.state == Some(state))
        );
    }
}

#[test]
fn result_state_and_payload_cannot_be_replaced_by_a_matching_activity() {
    for state in [None, Some(ActivityState::Running)] {
        let mut result = completion(Some("agent-defined"), ActivityState::Running);
        result.state = state;
        let mut call = invocation("agent-defined");
        let mut facts = ToolPresentation::default();
        facts.state = Some(ActivityState::Failed);
        call.tool_presentations.insert("same".into(), facts);
        let mut activity = ActivityItem::new(
            "same".into(),
            "agent-defined".into(),
            ActivityKind::Tool,
            ActivityState::Succeeded,
            None,
        );
        activity.output = Some(vec![ContentBlock::Text("unrelated progress".into())]);
        activity.output_final = true;
        let activities = BTreeMap::from([("same".into(), activity)]);
        let timeline = [TimelineItem::Message(call), TimelineItem::Message(result)];
        let mut p = Presentation::default();
        p.update_read(read(&timeline, &activities), |_, _| true);
        assert_eq!(p.rows.len(), 1);
        let DisplayBody::Information(info) = &p.rows[0].body else {
            panic!()
        };
        assert_eq!(
            info.state, state,
            "output owner supplies state, including unspecified"
        );
        let output = info
            .sections
            .iter()
            .filter(|s| s.kind == SectionKind::Output)
            .flat_map(|s| &s.contents)
            .map(|c| c.text.as_ref())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(output, "result");
        assert!(!p.update_read(read(&timeline, &activities), |_, _| true));
    }
}

#[test]
fn command_presentation_keeps_all_invocation_arguments_inspectable() {
    for from_activity in [false, true] {
        let mut call = invocation("agent-defined");
        let mut facts = ToolPresentation::default();
        facts.category = ToolCategory::Execute;
        facts.command = Some("fixture".into());
        let mut activities = BTreeMap::new();
        if from_activity {
            let mut activity = ActivityItem::new(
                "same".into(),
                "agent-defined".into(),
                ActivityKind::Tool,
                ActivityState::Running,
                None,
            );
            activity.presentation = Some(facts);
            activities.insert("same".into(), activity);
        } else {
            call.tool_presentations.insert("same".into(), facts);
        }
        let timeline = [TimelineItem::Message(call)];
        let mut p = Presentation::default();
        p.update_read(read(&timeline, &activities), |_, _| true);
        let DisplayBody::Information(info) = &p.rows[0].body else {
            panic!()
        };
        let contents = &info
            .sections
            .iter()
            .find(|section| section.kind == SectionKind::Input)
            .unwrap()
            .contents;
        assert_eq!(contents[0].text.as_ref(), "fixture");
        assert!(
            contents.iter().any(
                |content| content.text.contains("/fixture") && content.text.contains("timeout")
            )
        );
        assert!(!p.update_read(read(&timeline, &activities), |_, _| true));
    }
}
