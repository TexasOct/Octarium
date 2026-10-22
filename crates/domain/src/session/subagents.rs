//! Session-scoped observations from the installed pi-subagents version-1 bridge.
use serde::{Deserialize, Serialize};
pub mod observation;

pub const STATUS_KIND: &str = "pi-subagents.async-status-snapshot";
pub const INSPECT_KIND: &str = "pi-subagents.inspect-reply";
pub const MAX_INSPECTION_BYTES: usize = 64 * 1024;
pub const MAX_INSPECTION_MESSAGES: usize = 200;
pub const MAX_RETAINED_INSPECTIONS: usize = 8;

/// Process-local provider state, including notices and wake messages in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionLiveness {
    pub active: bool,
    /// Only the owning provider can establish quiescence for a bounded tree.
    pub subagents_registered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubagentNodeKind {
    Subagent,
    Workflow,
    Step,
    HostStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubagentState {
    Queued,
    Running,
    Complete,
    Failed,
    Partial,
    Paused,
    Stopped,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentActivity {
    pub state: Option<String>,
    pub current_tool: Option<String>,
    pub last_activity_at: Option<f64>,
    pub current_tool_started_at: Option<f64>,
    pub turn_count: Option<u64>,
    pub tool_count: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostMonitorKind {
    Command,
    Ci,
    Gate,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostMonitorState {
    Pending,
    Running,
    Done,
    Cancelled,
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostMonitorVerdict {
    Pass,
    Fail,
    Inconclusive,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentHostStep {
    pub kind: HostMonitorKind,
    pub provider: Option<String>,
    pub role: Option<String>,
    pub state: HostMonitorState,
    pub verdict: Option<HostMonitorVerdict>,
    pub reason_code: Option<String>,
    pub detail: Option<String>,
    pub target: Option<String>,
    pub stale: Option<bool>,
    pub report: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentNode {
    pub id: String,
    pub kind: SubagentNodeKind,
    pub label: String,
    pub state: SubagentState,
    pub started_at: Option<f64>,
    pub updated_at: Option<f64>,
    pub ended_at: Option<f64>,
    pub activity: Option<SubagentActivity>,
    pub host_step: Option<SubagentHostStep>,
    #[serde(default)]
    pub children: Vec<SubagentNode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentCaps {
    pub max_runs: usize,
    pub max_children_per_node: usize,
    pub max_depth: usize,
    pub max_string_length: usize,
    pub max_serialized_bytes: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentOmitted {
    pub runs: u64,
    pub children: u64,
    pub byte_limit_exceeded: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentSnapshot {
    pub kind: String,
    pub version: u32,
    pub generated_at: f64,
    pub caps: SubagentCaps,
    pub omitted: SubagentOmitted,
    pub runs: Vec<SubagentNode>,
}

impl SubagentSnapshot {
    /// A bounded status tree cannot prove quiescence when it omitted work.
    /// Live descendants retain their parent even after its outer step completes.
    pub fn blocks_parent_retirement(&self) -> bool {
        self.omitted.runs > 0
            || self.omitted.children > 0
            || self.omitted.byte_limit_exceeded
            || self.runs.iter().any(SubagentNode::blocks_parent_retirement)
    }
}

impl SubagentNode {
    fn blocks_parent_retirement(&self) -> bool {
        matches!(self.state, SubagentState::Queued | SubagentState::Running)
            || self.host_step.as_ref().is_some_and(|step| {
                matches!(
                    step.state,
                    HostMonitorState::Pending | HostMonitorState::Running
                )
            })
            || self.children.iter().any(Self::blocks_parent_retirement)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InspectionMessageKind {
    #[serde(rename = "text")]
    Text,
    #[serde(rename = "toolCall")]
    ToolCall,
    #[serde(rename = "toolResult")]
    ToolResult,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectionMessage {
    pub role: String,
    pub kind: InspectionMessageKind,
    pub text: String,
    pub name: Option<String>,
    pub is_error: Option<bool>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectionTruncated {
    pub task: bool,
    pub messages: u64,
    pub final_output: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InspectionErrorCode {
    InvalidRequest,
    NotFound,
    ForeignSession,
    Stale,
    NoActiveSession,
    Internal,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectionError {
    pub code: InspectionErrorCode,
    pub message: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentInspectReply {
    pub kind: String,
    pub version: u32,
    pub request_id: String,
    pub async_id: Option<String>,
    pub child_id: Option<String>,
    pub status: Option<SubagentState>,
    pub label: Option<String>,
    pub task: Option<String>,
    #[serde(default)]
    pub messages: Vec<InspectionMessage>,
    pub final_output: Option<String>,
    pub truncated: Option<InspectionTruncated>,
    pub error: Option<InspectionError>,
}

/// Exact JSON after the widget prefix, including compatible unknown fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentInspection {
    pub reply: SubagentInspectReply,
    pub source: String,
}

/// The widget's retraction ends live status but does not erase delivered replies.
#[derive(Clone, Debug, PartialEq)]
pub enum SubagentEvent {
    Snapshot(Option<Box<SubagentSnapshot>>),
    Inspection(Option<Box<SubagentInspection>>),
    Observation(observation::ObservationEvent),
    Malformed { widget_key: String, message: String },
}

/// One outstanding inspection. The containing resource/surface supplies session identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentInspectRequest {
    pub request_id: String,
    pub async_id: String,
    pub child_id: Option<String>,
    pub lines: usize,
}
impl SubagentInspectRequest {
    pub fn matches(&self, reply: &SubagentInspectReply) -> bool {
        self.request_id == reply.request_id
            && self.child_id == reply.child_id
            && (reply.async_id.as_deref() == Some(self.async_id.as_str())
                || (reply.async_id.is_none() && reply.error.is_some()))
    }
}

/// The facade chooses the wire protocol; presentation identities are never parsed into targets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubagentInspectionTarget {
    Legacy {
        async_id: String,
        child_id: Option<String>,
    },
    Observation(observation::ObservationTarget),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubagentInspectionRequest {
    Legacy(SubagentInspectRequest),
    Observation(observation::ObservationInspectRequest),
}
impl SubagentInspectionRequest {
    pub fn request_id(&self) -> &str {
        match self {
            Self::Legacy(request) => &request.request_id,
            Self::Observation(request) => &request.request_id,
        }
    }
    pub fn target(&self) -> SubagentInspectionTarget {
        match self {
            Self::Legacy(request) => SubagentInspectionTarget::Legacy {
                async_id: request.async_id.clone(),
                child_id: request.child_id.clone(),
            },
            Self::Observation(request) => {
                SubagentInspectionTarget::Observation(request.target.clone())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::event::SessionEvent;
    use crate::{ConversationPhase, ConversationState};
    use serde_json::json;

    fn snapshot(runs: serde_json::Value) -> SubagentSnapshot {
        serde_json::from_value(json!({
            "kind":STATUS_KIND, "version":1, "generatedAt":1,
            "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,
                "maxStringLength":160,"maxSerializedBytes":32768},
            "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
            "runs":runs
        }))
        .unwrap()
    }

    fn settled_with_snapshot(observation: SubagentSnapshot) -> ConversationState {
        let mut state = ConversationState::default();
        state.apply(SessionEvent::Subagents(SubagentEvent::Snapshot(Some(
            Box::new(observation),
        ))));
        assert_eq!(state.phase, ConversationPhase::Settled);
        state
    }

    #[test]
    fn live_descendants_retain_settled_parent_and_require_a_close_decision() {
        for status in ["queued", "running"] {
            for nested in [false, true] {
                let child = json!({
                    "id":"child", "kind":"subagent", "label":"child",
                    "state":status, "children":[]
                });
                let node = if nested {
                    json!({"id":"workflow", "kind":"workflow", "label":"workflow",
                        "state":"complete", "children":[child]})
                } else {
                    child
                };
                let state = settled_with_snapshot(snapshot(json!([node])));
                assert!(state.activities.is_empty());
                assert!(state.is_idle(), "the parent remains settled");
                assert!(
                    state.has_retained_extension_work(),
                    "{status}, nested={nested}"
                );
                assert!(state.blocks_archive(), "{status}, nested={nested}");
            }
        }
    }

    #[test]
    fn terminal_status_trees_allow_normal_idle_retirement() {
        for status in [
            "complete", "failed", "partial", "paused", "stopped", "rejected",
        ] {
            let state = settled_with_snapshot(snapshot(json!([{
                "id":"run", "kind":"subagent", "label":"run",
                "state":status, "children":[]
            }])));
            assert!(state.is_idle(), "{status}");
            assert!(!state.blocks_archive(), "{status}");
        }
    }

    #[test]
    fn omitted_status_work_cannot_admit_parent_retirement() {
        let empty = snapshot(json!([]));
        assert!(!empty.blocks_parent_retirement());
        for field in ["runs", "children", "bytes"] {
            let mut bounded = empty.clone();
            match field {
                "runs" => bounded.omitted.runs = 1,
                "children" => bounded.omitted.children = 1,
                "bytes" => bounded.omitted.byte_limit_exceeded = true,
                _ => unreachable!(),
            }
            assert!(bounded.blocks_parent_retirement(), "{field}");
        }
    }

    #[test]
    fn pending_host_monitor_retains_a_completed_outer_step() {
        for status in ["pending", "running", "done", "cancelled", "error"] {
            let observation = snapshot(json!([{
                "id":"host", "kind":"host-step", "label":"host", "state":"complete",
                "hostStep":{"kind":"command","state":status}, "children":[]
            }]));
            assert_eq!(
                observation.blocks_parent_retirement(),
                matches!(status, "pending" | "running"),
                "{status}"
            );
        }
    }

    #[test]
    fn provider_owns_notices_and_can_settle_a_bounded_status_tree() {
        let mut bounded = snapshot(json!([]));
        bounded.omitted.runs = 97;
        let mut state = settled_with_snapshot(bounded);
        state.apply(SessionEvent::SessionLiveness(SessionLiveness {
            active: true,
            subagents_registered: true,
        }));
        assert!(state.is_idle());
        assert!(state.has_retained_extension_work());
        assert!(state.blocks_archive());
        state.apply(SessionEvent::SessionLiveness(SessionLiveness {
            active: false,
            subagents_registered: false,
        }));
        assert!(
            state.has_retained_extension_work(),
            "an absent provider cannot settle omitted work"
        );
        state.apply(SessionEvent::SessionLiveness(SessionLiveness {
            active: false,
            subagents_registered: true,
        }));
        assert!(state.is_idle());
        assert!(!state.has_retained_extension_work());
        assert!(!state.blocks_archive());
        state.apply(SessionEvent::QueueUpdate {
            steering: vec!["next prompt".into()],
            follow_up: vec![],
        });
        assert!(
            !state.is_idle(),
            "provider quiescence does not settle queued prompts"
        );
    }

    #[test]
    fn a_malformed_status_keeps_unknown_work_live_until_it_is_reconciled() {
        let mut state = settled_with_snapshot(snapshot(json!([])));
        state.apply(SessionEvent::Subagents(SubagentEvent::Malformed {
            widget_key: "subagent-async".into(),
            message: "bad status".into(),
        }));
        assert!(state.subagents.is_none());
        assert!(state.has_retained_extension_work());
        state.apply(SessionEvent::Subagents(SubagentEvent::Snapshot(Some(
            Box::new(snapshot(json!([]))),
        ))));
        assert!(!state.has_retained_extension_work());
        state.apply(SessionEvent::Subagents(SubagentEvent::Malformed {
            widget_key: "subagent-inspect".into(),
            message: "bad inspection".into(),
        }));
        assert!(
            !state.has_retained_extension_work(),
            "inspection errors do not represent execution work"
        );
    }
}
