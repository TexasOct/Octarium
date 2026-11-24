//! Read-only plan observations. Step state is reported, never inferred from turn settlement.
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PlanStepStatus {
    Pending,
    Running,
    Completed,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct PlanStep {
    pub text: String,
    pub status: PlanStepStatus,
}
impl PlanStep {
    pub fn new(text: String, status: PlanStepStatus) -> Self {
        Self { text, status }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct SessionPlan {
    pub turn_id: String,
    pub explanation: Option<String>,
    pub steps: Vec<PlanStep>,
    pub raw: Value,
}
impl SessionPlan {
    pub fn new(
        turn_id: String,
        explanation: Option<String>,
        steps: Vec<PlanStep>,
        raw: Value,
    ) -> Self {
        Self {
            turn_id,
            explanation,
            steps,
            raw,
        }
    }
}
