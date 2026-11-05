//! Backend names for the agent-neutral live-session contract.
#[cfg_attr(
    not(test),
    allow(
        unused_imports,
        reason = "the state machine that read the event kind lives in minipi-service"
    )
)]
pub use minipi_agent_protocol::{
    AgentCommandError as RuntimeCommandError, AgentEnvelope as RuntimeEvent,
    AgentEvent as RuntimeEventKind, AgentStatus as RuntimeStatus,
    AgentStopOutcome as RuntimeStopOutcome, AgentWake as EventReadyWake,
};
