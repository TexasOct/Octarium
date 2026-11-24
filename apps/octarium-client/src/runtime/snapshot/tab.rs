//! Session facts for tabs, derived from the same admitted snapshot as the row.
use octarium_api::{snapshots::SessionSnapshot, terminal_agents::TerminalAgentKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NativeTab {
    pub(crate) agent: Option<TerminalAgentKind>,
    /// Exact advertised agent; the icon intentionally groups native and ACP Codex.
    pub(crate) settings_agent: Option<String>,
    pub(crate) history_loading: bool,
    pub(crate) completion: Option<(String, Outcome)>,
    pub(crate) unread: bool,
    /// Producer-reported epoch seconds. `None` is unknown; it is never rendered
    /// as an elapsed/relative time or as an invented current time.
    pub(crate) last_activity: Option<u64>,
}

impl NativeTab {
    pub(crate) fn from_snapshot(snapshot: &SessionSnapshot) -> Self {
        let agent = match snapshot.settings.agent.as_deref() {
            Some("pi") => Some(TerminalAgentKind::Pi),
            Some("codex" | "codex-acp") => Some(TerminalAgentKind::Codex),
            Some("claude" | "claude-code" | "claude-acp") => Some(TerminalAgentKind::ClaudeCode),
            Some("opencode" | "opencode-acp") => Some(TerminalAgentKind::OpenCode),
            _ => None,
        };
        let completion = snapshot.conversation.work_completion.map(|work| {
            (
                format!("work:{}", work.duration.as_nanos()),
                if work.failed {
                    Outcome::Error
                } else {
                    Outcome::Success
                },
            )
        });
        Self {
            settings_agent: snapshot.settings.agent.clone(),
            history_loading: snapshot
                .opening
                .as_ref()
                .is_some_and(|opening| opening.history_loading),
            agent,
            completion,
            unread: snapshot.summary.unread_activity,
            last_activity: (snapshot.summary.last_activity != 0)
                .then_some(snapshot.summary.last_activity),
        }
    }
}
