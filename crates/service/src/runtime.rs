//! Agent-neutral live-session names the state machine reads at `crate::runtime`.
#[cfg_attr(
    not(test),
    allow(
        unused_imports,
        reason = "the command and status names are only read by the test fixture here"
    )
)]
pub(crate) use octarium_agent_protocol::{
    AgentCommandError as RuntimeCommandError, AgentEnvelope as RuntimeEvent,
    AgentEvent as RuntimeEventKind, AgentStatus as RuntimeStatus,
    AgentStopOutcome as RuntimeStopOutcome, AgentWake as EventReadyWake,
};
