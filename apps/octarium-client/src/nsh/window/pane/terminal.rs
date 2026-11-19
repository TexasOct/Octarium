//! Retained terminal tab projection shared by window state and the dock host.
use nsh_core::prelude::*;
use octarium_ui_terminal::view::{TerminalActions, TerminalTabState};

#[derive(Clone)]
pub(crate) struct Projection {
    pub(crate) request: u64,
    pub(crate) actions: TerminalActions,
    pub(crate) state: Memo<TerminalTabState>,
    pub(crate) agent_kind: Option<octarium_api::terminal_agents::TerminalAgentKind>,
    pub(crate) agent:
        Memo<Option<std::sync::Arc<octarium_api::terminal_agents::TerminalAgentSnapshot>>>,
}
