//! ACP client connections backed by the official Agent Client Protocol SDK.

pub mod agent;
mod connection;
mod driver;
mod history;
mod permissions;
mod process;
mod storage;
mod stream;

pub use agent_client_protocol as protocol;
pub use connection::{
    AcpConnection, ConfigurationError, ConnectionError, Event, EventWake, SessionOptions,
};
use octarium_domain::session::activity::ActivityState;
use protocol::schema::v1::ToolCallStatus;
pub use stream::{AcpStream, StreamError, StreamEvent, StreamProjection};

/// ACP output content does not imply completion. Only the explicit status does.
pub fn tool_state(status: ToolCallStatus) -> ActivityState {
    match status {
        ToolCallStatus::Pending => ActivityState::Queued,
        ToolCallStatus::InProgress => ActivityState::Running,
        ToolCallStatus::Completed => ActivityState::Succeeded,
        ToolCallStatus::Failed => ActivityState::Failed,
        _ => ActivityState::Running,
    }
}

/// Use an installed, existing Codex ACP server. Does not install software or
/// change the user's Codex configuration during construction.
pub fn codex_config() -> protocol::AcpAgentConfig {
    protocol::AcpAgentConfig::new(
        std::env::var_os("OCTARIUM_CODEX_ACP_PATH")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "codex-acp".into()),
    )
}
