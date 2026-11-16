//! Owned informational display facts. No producer schema or control authority.
use octarium_domain::session::message as domain;
use serde::{Deserialize, Serialize};

use crate::clock::WireElapsedMs;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireMessageNotice {
    pub kind: WireMessageNoticeKind,
    pub summary: Vec<WireMessageNoticeFact>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireMessageNoticeKind {
    Info,
    Attention,
    LongRunning,
    Result,
    DeliveryFailed,
    DeliveryPartial,
    DeliveryRecovered,
}

unit_enum_conversions!(
    WireMessageNoticeKind,
    domain::MessageNoticeKind,
    [
        Info,
        Attention,
        LongRunning,
        Result,
        DeliveryFailed,
        DeliveryPartial,
        DeliveryRecovered
    ]
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireMessageNoticeFact {
    Text {
        text: String,
    },
    Duration {
        elapsed_ms: WireElapsedMs,
    },
    Outcome {
        subject: String,
        outcome: WireMessageNoticeOutcome,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireMessageNoticeOutcome {
    Completed,
    Failed,
    Paused,
    Stopped,
}

unit_enum_conversions!(
    WireMessageNoticeOutcome,
    domain::MessageNoticeOutcome,
    [Completed, Failed, Paused, Stopped]
);

impl From<&domain::MessageNotice> for WireMessageNotice {
    fn from(value: &domain::MessageNotice) -> Self {
        Self {
            kind: value.kind.into(),
            summary: value
                .summary
                .iter()
                .map(|fact| match fact {
                    domain::MessageNoticeFact::Text(text) => {
                        WireMessageNoticeFact::Text { text: text.clone() }
                    }
                    domain::MessageNoticeFact::Duration(duration) => {
                        WireMessageNoticeFact::Duration {
                            elapsed_ms: WireElapsedMs::saturating(*duration),
                        }
                    }
                    domain::MessageNoticeFact::Outcome { subject, outcome } => {
                        WireMessageNoticeFact::Outcome {
                            subject: subject.clone(),
                            outcome: (*outcome).into(),
                        }
                    }
                })
                .collect(),
        }
    }
}

impl From<WireMessageNotice> for domain::MessageNotice {
    fn from(value: WireMessageNotice) -> Self {
        Self {
            kind: value.kind.into(),
            summary: value
                .summary
                .into_iter()
                .map(|fact| match fact {
                    WireMessageNoticeFact::Text { text } => domain::MessageNoticeFact::Text(text),
                    WireMessageNoticeFact::Duration { elapsed_ms } => {
                        domain::MessageNoticeFact::Duration(elapsed_ms.duration())
                    }
                    WireMessageNoticeFact::Outcome { subject, outcome } => {
                        domain::MessageNoticeFact::Outcome {
                            subject,
                            outcome: outcome.into(),
                        }
                    }
                })
                .collect(),
        }
    }
}

/// Historical request information, never a live reply capability.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSupervisorNotice {
    pub reason: WireSupervisorNoticeReason,
    pub expects_reply: Option<bool>,
    pub agent: String,
    pub request_body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireSupervisorNoticeReason {
    Decision,
    Interview,
    Progress,
}

unit_enum_conversions!(
    WireSupervisorNoticeReason,
    domain::SupervisorNoticeReason,
    [Decision, Interview, Progress]
);

impl From<&domain::SupervisorNotice> for WireSupervisorNotice {
    fn from(value: &domain::SupervisorNotice) -> Self {
        Self {
            reason: value.reason.into(),
            expects_reply: value.expects_reply,
            agent: value.agent.clone(),
            request_body: value.request_body.clone(),
        }
    }
}

impl From<WireSupervisorNotice> for domain::SupervisorNotice {
    fn from(value: WireSupervisorNotice) -> Self {
        Self {
            reason: value.reason.into(),
            expects_reply: value.expects_reply,
            agent: value.agent,
            request_body: value.request_body,
        }
    }
}

#[cfg(test)]
mod tests;
