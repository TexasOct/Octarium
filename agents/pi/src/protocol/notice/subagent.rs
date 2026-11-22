//! Native pi-subagents 0.88.1 detail shapes. Prose and command hints are never
//! classifiers or controls; unsupported payloads retain the generic source path.
use octarium_domain::session::message::{
    MessageNotice, MessageNoticeFact as Fact, MessageNoticeKind as Kind, MessageNoticeOutcome,
    MessageRole,
};
use serde::Deserialize;
use serde_json::Value;

pub(super) fn decode(role: &MessageRole, raw: &Value) -> Option<MessageNotice> {
    let MessageRole::Custom(kind) = role else {
        return None;
    };
    if raw.get("role")?.as_str()? != "custom"
        || raw.get("customType")?.as_str()? != kind
        || !super::textual_content(raw)
    {
        return None;
    }
    let details = raw.get("details")?;
    match kind.as_str() {
        "subagent_control_notice" => {
            let notice: ControlDetails = serde_json::from_value(details.clone()).ok()?;
            let event = notice.event;
            if event.kind != event.to || !nonempty(&event.agent) || !nonempty(&event.run_id) {
                return None;
            }
            let mut summary = vec![Fact::Text(event.agent)];
            if let Some(elapsed) = event.elapsed_ms {
                summary.push(Fact::Duration(std::time::Duration::from_millis(elapsed)));
            }
            if !event.message.trim().is_empty() {
                summary.push(Fact::Text(event.message));
            }
            Some(MessageNotice {
                kind: match event.kind {
                    ControlKind::NeedsAttention => Kind::Attention,
                    ControlKind::LongRunning => Kind::LongRunning,
                },
                summary,
            })
        }
        "subagent-notify" => {
            let notice: ResultDetails = serde_json::from_value(details.clone()).ok()?;
            if notice.runs.is_empty() || notice.runs.iter().any(|run| !nonempty(&run.agent)) {
                return None;
            }
            Some(MessageNotice {
                kind: Kind::Result,
                summary: notice
                    .runs
                    .into_iter()
                    .map(|run| Fact::Outcome {
                        subject: run.agent,
                        outcome: run.status.into(),
                    })
                    .collect(),
            })
        }
        "subagent_steering_notice" => {
            let notice: SteeringDetails = serde_json::from_value(details.clone()).ok()?;
            if notice.kind != "subagent.steering.notice"
                || !nonempty(&notice.run_id)
                || !nonempty(&notice.request_id)
            {
                return None;
            }
            Some(MessageNotice {
                kind: match notice.state {
                    SteeringState::Failed => Kind::DeliveryFailed,
                    SteeringState::Partial => Kind::DeliveryPartial,
                    SteeringState::Recovered => Kind::DeliveryRecovered,
                },
                summary: vec![Fact::Text(notice.message)],
            })
        }
        "subagent-incremental-child-notify" => {
            let notice: ChildDetails = serde_json::from_value(details.clone()).ok()?;
            if !nonempty(&notice.workflow_run_id) || !nonempty(&notice.child_key) {
                return None;
            }
            Some(MessageNotice {
                kind: Kind::Result,
                summary: vec![Fact::Outcome {
                    subject: notice.child_key,
                    outcome: notice.outcome.into(),
                }],
            })
        }
        _ => None,
    }
}

fn nonempty(text: &str) -> bool {
    !text.trim().is_empty()
}

#[derive(Deserialize)]
struct ControlDetails {
    event: ControlEvent,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ControlEvent {
    #[serde(rename = "type")]
    kind: ControlKind,
    to: ControlKind,
    #[serde(rename = "ts")]
    _ts: u64,
    run_id: String,
    agent: String,
    message: String,
    elapsed_ms: Option<u64>,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
enum ControlKind {
    #[serde(rename = "needs_attention")]
    NeedsAttention,
    #[serde(rename = "active_long_running")]
    LongRunning,
}

#[derive(Deserialize)]
struct ResultDetails {
    runs: Vec<RunDetails>,
}

#[derive(Deserialize)]
struct RunDetails {
    agent: String,
    status: Outcome,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SteeringDetails {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "ts")]
    _ts: u64,
    run_id: String,
    request_id: String,
    state: SteeringState,
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum SteeringState {
    Failed,
    Partial,
    Recovered,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChildDetails {
    workflow_run_id: String,
    child_key: String,
    outcome: Outcome,
    #[serde(rename = "workflowRunning")]
    _workflow_running: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Completed,
    Failed,
    Paused,
    Stopped,
}

impl From<Outcome> for MessageNoticeOutcome {
    fn from(value: Outcome) -> Self {
        match value {
            Outcome::Completed => Self::Completed,
            Outcome::Failed => Self::Failed,
            Outcome::Paused => Self::Paused,
            Outcome::Stopped => Self::Stopped,
        }
    }
}

#[cfg(test)]
mod tests;
