//! Backend names for the agent-neutral live-session contract.
pub use minipi_agent_protocol::{
    AgentCommandError as RuntimeCommandError, AgentEnvelope as RuntimeEvent,
    AgentEvent as RuntimeEventKind, AgentStatus as RuntimeStatus,
    AgentStopOutcome as RuntimeStopOutcome, AgentWake as EventReadyWake,
};
