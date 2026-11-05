//! Agent-neutral live-session names the state machine reads at `crate::runtime`.
//! `minipi-backend` keeps the same aliases for the app and terminal layers.
#[cfg_attr(
    not(test),
    allow(
        unused_imports,
        reason = "the command and status names are only read by the test fixture here"
    )
)]
pub(crate) use minipi_agent_protocol::{
    AgentCommandError as RuntimeCommandError, AgentEnvelope as RuntimeEvent,
    AgentEvent as RuntimeEventKind, AgentStatus as RuntimeStatus,
    AgentStopOutcome as RuntimeStopOutcome, AgentWake as EventReadyWake,
};
