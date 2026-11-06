//! Session execution seam: the neutral runtime host and its item types.
//!
//! The `Runtime*` names are the crate-internal spelling of the agent-neutral
//! contracts in `octarium-agent-protocol`, so scheduling code reads as session
//! runtime code without knowing which agent transport is attached.

pub mod host;

pub(crate) use octarium_agent_protocol::{
    AgentCommandError as RuntimeCommandError, AgentEnvelope as RuntimeEvent,
    AgentEvent as RuntimeEventKind, AgentStatus as RuntimeStatus,
    AgentStopOutcome as RuntimeStopOutcome, AgentWake as EventReadyWake,
};
