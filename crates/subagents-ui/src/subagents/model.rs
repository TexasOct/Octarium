//! Retained presentation identity. No command or runtime authority lives here.
use minipi_domain::session::subagents::observation::{
    ObservationFreshness, ObservationInspection, ObservationNode, ObservationNodeKind,
    ObservationSnapshot, ObservationTarget,
};
use minipi_domain::session::subagents::{
    SubagentActivity, SubagentHostStep, SubagentInspection, SubagentNode, SubagentNodeKind,
    SubagentSnapshot, SubagentState,
};
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub key: String,
    pub run: String,
    pub child: Option<String>,
    pub label: String,
    pub state: SubagentState,
    pub kind: SubagentNodeKind,
    pub activity: Option<SubagentActivity>,
    pub host: Option<SubagentHostStep>,
    pub updated_at: Option<f64>,
    pub depth: usize,
    pub branch: bool,
    pub observation: Option<ObservationTarget>,
    pub freshness: Option<ObservationFreshness>,
}

fn folded_step(node: &SubagentNode) -> Option<&SubagentNode> {
    if let [child] = node.children.as_slice()
        && child.kind == SubagentNodeKind::Step
        && child.label == node.label
        && child.state == node.state
    {
        Some(child)
    } else {
        None
    }
}
fn children(node: &SubagentNode) -> &[SubagentNode] {
    folded_step(node).map_or(&node.children, |step| &step.children)
}
fn activity(node: &SubagentNode) -> Option<SubagentActivity> {
    let child = folded_step(node).and_then(|step| step.activity.clone());
    match (node.activity.clone(), child) {
        (Some(mut parent), Some(child)) => {
            parent.state = parent.state.or(child.state);
            parent.current_tool = parent.current_tool.or(child.current_tool);
            parent.last_activity_at = parent.last_activity_at.or(child.last_activity_at);
            parent.current_tool_started_at = parent
                .current_tool_started_at
                .or(child.current_tool_started_at);
            parent.turn_count = parent.turn_count.or(child.turn_count);
            parent.tool_count = parent.tool_count.or(child.tool_count);
            Some(parent)
        }
        (parent, child) => parent.or(child),
    }
}

pub(super) fn rows(snapshot: &SubagentSnapshot, collapsed: &HashSet<String>) -> Vec<Row> {
    fn visit(
        node: &SubagentNode,
        run: &str,
        parent: &str,
        depth: usize,
        collapsed: &HashSet<String>,
        out: &mut Vec<Row>,
    ) {
        // Length framing keeps arbitrary separators in extension IDs unambiguous.
        let key = format!("{parent}/{}:{}", node.id.len(), node.id);
        let nested = children(node);
        out.push(Row {
            key: key.clone(),
            run: run.into(),
            child: (depth > 0).then(|| node.id.clone()),
            label: node.label.clone(),
            state: node.state,
            kind: node.kind,
            activity: activity(node),
            host: node.host_step.clone(),
            updated_at: match (
                node.updated_at,
                folded_step(node).and_then(|step| step.updated_at),
            ) {
                (Some(parent), Some(child)) => Some(parent.max(child)),
                (parent, child) => parent.or(child),
            },
            depth,
            branch: !nested.is_empty(),
            observation: None,
            freshness: None,
        });
        if !collapsed.contains(&key) {
            for child in nested {
                visit(child, run, &key, depth + 1, collapsed, out);
            }
        }
    }
    let mut out = Vec::new();
    for run in &snapshot.runs {
        visit(run, &run.id, "", 0, collapsed, &mut out);
    }
    out
}

pub(super) fn observed_rows(
    snapshot: &ObservationSnapshot,
    collapsed: &HashSet<String>,
) -> Vec<Row> {
    fn visit(
        node: &ObservationNode,
        snapshot: &ObservationSnapshot,
        depth: usize,
        collapsed: &HashSet<String>,
        out: &mut Vec<Row>,
    ) {
        // Fold only a single same-execution wrapper; its agent remains the exact query target.
        if node.kind == ObservationNodeKind::Run
            && node.mode.as_deref() != Some("workflow")
            && let [child] = node.children.as_slice()
            && child.kind == ObservationNodeKind::Agent
            && child.identity.run_id == node.identity.run_id
        {
            visit(child, snapshot, depth, collapsed, out);
            return;
        }
        let identity = &node.identity;
        let key = serde_json::to_string(&[
            &identity.owner_session_uuid,
            &identity.provider_id,
            &identity.run_id,
            &identity.node_id,
        ])
        .expect("string tuple serializes");
        let kind = match node.kind {
            ObservationNodeKind::Run if node.mode.as_deref() == Some("workflow") => {
                SubagentNodeKind::Workflow
            }
            ObservationNodeKind::Run => SubagentNodeKind::Subagent,
            ObservationNodeKind::Agent => SubagentNodeKind::Step,
            ObservationNodeKind::HostStep => SubagentNodeKind::HostStep,
        };
        out.push(Row {
            key: key.clone(),
            run: identity.run_id.clone(),
            child: Some(identity.node_id.clone()),
            label: node.label.clone(),
            state: node.state,
            kind,
            activity: node.activity.clone(),
            host: node.host_step.clone(),
            updated_at: node.updated_at,
            depth,
            branch: !node.children.is_empty(),
            observation: Some(ObservationTarget {
                identity: identity.clone(),
                epoch: snapshot.epoch.clone(),
            }),
            freshness: node.freshness,
        });
        if !collapsed.contains(&key) {
            for child in &node.children {
                visit(child, snapshot, depth + 1, collapsed, out);
            }
        }
    }
    let mut rows = Vec::new();
    for root in &snapshot.roots {
        visit(root, snapshot, 0, collapsed, &mut rows);
    }
    rows
}

pub(super) fn adapt_inspection(inspection: &ObservationInspection) -> SubagentInspection {
    use minipi_domain::session::subagents::{InspectionTruncated, SubagentInspectReply};
    let reply = &inspection.reply;
    SubagentInspection {
        source: inspection.source.clone(),
        reply: SubagentInspectReply {
            kind: reply.kind.clone(),
            version: reply.version,
            request_id: reply.request_id.clone(),
            async_id: Some(reply.target.identity.run_id.clone()),
            child_id: Some(reply.target.identity.node_id.clone()),
            status: reply.status,
            label: reply.label.clone(),
            task: reply.task.clone(),
            messages: reply.messages.clone(),
            final_output: reply.final_output.clone(),
            error: reply.error.clone(),
            truncated: Some(InspectionTruncated {
                task: reply.truncated.task,
                messages: reply
                    .truncated
                    .messages
                    .saturating_add(u64::from(reply.truncated.transcript)),
                final_output: reply.truncated.final_output,
            }),
        },
    }
}

pub(super) fn saved_inspection(
    detail: &minipi_domain::session::subagents::observation::ObservationSavedDetail,
    target: ObservationTarget,
) -> ObservationInspection {
    use minipi_domain::session::subagents::observation::{
        ObservationField, ObservationFields, ObservationInspectReply, ObservationTruncated,
    };
    ObservationInspection {
        source: detail.source.clone(),
        reply: ObservationInspectReply {
            kind: "minipi.subagents.saved-detail".into(),
            version: 1,
            request_id: "saved-detail".into(),
            target,
            revision: 0,
            node_kind: None,
            label: None,
            status: None,
            host_step: None,
            task: detail.task.clone(),
            messages: vec![],
            transcript: None,
            final_output: detail.final_output.clone(),
            fields: ObservationFields {
                task: if detail.task.is_some() {
                    ObservationField::Available
                } else {
                    ObservationField::Unattributed
                },
                transcript: ObservationField::Unsupported,
                output: if detail.final_output.is_some() {
                    ObservationField::Available
                } else {
                    ObservationField::Absent
                },
            },
            field_errors: None,
            truncated: ObservationTruncated {
                task: detail.task_truncated,
                messages: 0,
                transcript: false,
                final_output: detail.output_truncated,
            },
            error: None,
        },
    }
}

pub(super) fn observation_source(
    inspection: &ObservationInspection,
    tab: DetailTab,
) -> Option<String> {
    if tab == DetailTab::Transcript && inspection.reply.transcript.is_some() {
        return inspection.reply.transcript.clone();
    }
    source(&adapt_inspection(inspection), tab)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum DetailTab {
    #[default]
    Task,
    Transcript,
    Output,
    Raw,
}

pub(super) fn source(inspection: &SubagentInspection, tab: DetailTab) -> Option<String> {
    match tab {
        DetailTab::Task => inspection.reply.task.clone(),
        DetailTab::Output => inspection.reply.final_output.clone(),
        DetailTab::Raw => Some(inspection.source.clone()),
        DetailTab::Transcript => (!inspection.reply.messages.is_empty()).then(|| {
            inspection
                .reply
                .messages
                .iter()
                .map(|message| message.text.as_str())
                .collect::<Vec<_>>()
                .join("\n\n")
        }),
    }
}

pub(super) fn truncated(inspection: &SubagentInspection, tab: DetailTab) -> bool {
    inspection
        .reply
        .truncated
        .as_ref()
        .is_some_and(|value| match tab {
            DetailTab::Task => value.task,
            DetailTab::Transcript => value.messages > 0,
            DetailTab::Output => value.final_output,
            DetailTab::Raw => false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn node(
        id: &str,
        label: &str,
        kind: SubagentNodeKind,
        nested: Vec<SubagentNode>,
    ) -> SubagentNode {
        SubagentNode {
            id: id.into(),
            label: label.into(),
            kind,
            state: SubagentState::Running,
            started_at: None,
            updated_at: None,
            ended_at: None,
            activity: None,
            host_step: None,
            children: nested,
        }
    }
    #[test]
    fn child_identity_is_scoped_and_single_step_fold_does_not_duplicate_nodes() {
        let fixture: SubagentSnapshot = serde_json::from_value(serde_json::json!({
            "kind":"pi-subagents.async-status-snapshot", "version":1, "generatedAt":1,
            "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
            "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},"runs":[]
        })).unwrap();
        let mut snapshot = fixture;
        snapshot.runs = vec![
            node(
                "one",
                "one",
                SubagentNodeKind::Subagent,
                vec![node("step:0", "one", SubagentNodeKind::Step, vec![])],
            ),
            node(
                "two",
                "two",
                SubagentNodeKind::Workflow,
                vec![node("step:0", "different", SubagentNodeKind::Step, vec![])],
            ),
            node(
                "three",
                "three",
                SubagentNodeKind::Workflow,
                vec![node("step:0", "different", SubagentNodeKind::Step, vec![])],
            ),
        ];
        let result = rows(&snapshot, &HashSet::new());
        assert_eq!(result.len(), 5);
        assert_ne!(result[2].key, result[4].key);
        assert_eq!(result[2].run, "two");
        assert_eq!(result[4].run, "three");
        let collapsed = HashSet::from([result[1].key.clone()]);
        assert_eq!(rows(&snapshot, &collapsed).len(), 4);
        snapshot.runs[0].children[0].state = SubagentState::Failed;
        assert_eq!(rows(&snapshot, &HashSet::new()).len(), 6);
    }

    #[test]
    fn folded_step_preserves_supplied_activity_without_adding_parent_counts() {
        let mut child = node(
            "step:0",
            "Build",
            SubagentNodeKind::Step,
            vec![node("next", "Check", SubagentNodeKind::Step, vec![])],
        );
        child.activity = Some(
            serde_json::from_value(
                serde_json::json!({"turnCount":5,"toolCount":2,"currentTool":"cargo"}),
            )
            .unwrap(),
        );
        let mut parent = node("run", "Build", SubagentNodeKind::Subagent, vec![child]);
        parent.activity = Some(
            serde_json::from_value(serde_json::json!({"turnCount":7,"state":"working"})).unwrap(),
        );
        let folded = activity(&parent).unwrap();
        assert_eq!(folded.turn_count, Some(7));
        assert_eq!(folded.tool_count, Some(2));
        assert_eq!(folded.current_tool.as_deref(), Some("cargo"));
        assert_eq!(folded.state.as_deref(), Some("working"));
        assert_eq!(children(&parent).len(), 1);
    }
}
