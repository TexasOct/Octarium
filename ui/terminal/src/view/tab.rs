//! Localized Dock labels and agent evidence for one exact terminal observation.
use std::{sync::Arc, time::Duration};

use nsh_core::prelude::*;
use octarium_api::terminal_agents::{TerminalAgentKind, TerminalAgentSnapshot};
use octarium_i18n::{I18n, message::MessageId};

use super::{TerminalPageText, TerminalTabState, localize_terminal_page_text};
use crate::controller::TerminalController;

pub fn observe_terminal_tab_agent(
    controller: TerminalController,
) -> Memo<Option<Arc<TerminalAgentSnapshot>>> {
    let agent = signal(controller.latest().and_then(|view| view.agent.clone()));
    // Tabs observe failed and exited outcomes too. A busy latest()
    // leaves the last observation intact. Agent kind is tab metadata, not an
    // animation: a slow rate is enough and keeps the engine out of 60 Hz.
    let period = if crate::perf::legacy() {
        Duration::from_millis(16)
    } else {
        Duration::from_millis(200)
    };
    let polling = set_interval(period, move || {
        crate::perf::count(crate::perf::Counter::AgentTick);
        if let Some(view) = controller.latest()
            && agent.get_untracked() != view.agent
        {
            agent.set(view.agent.clone());
        }
    });
    cleanup(move || polling.cancel());
    computed(move || agent.get())
}

pub struct TerminalTabLabel {
    pub title: String,
    pub close_title: String,
    pub accessibility: String,
    pub agent: Option<TerminalAgentKind>,
}

/// Intent supplies the brand until observed metadata arrives. Work and turn
/// status always come from the observation.
pub fn terminal_tab_label(
    copy: &mut I18n,
    state: TerminalTabState,
    intent: Option<TerminalAgentKind>,
    observed: Option<&TerminalAgentSnapshot>,
) -> TerminalTabLabel {
    let (close_title, status, agent) = match observed {
        Some(agent) => {
            let (title, status) = agent_label(copy, agent);
            (title, status, Some(agent.kind))
        }
        None => (
            intent.map(agent_product_name).unwrap_or_default().into(),
            localize_terminal_page_text(copy, state_copy(state)),
            intent,
        ),
    };
    let title = if close_title.is_empty() {
        localize_terminal_page_text(copy, TerminalPageText::Title)
    } else {
        close_title.clone()
    };
    TerminalTabLabel {
        accessibility: format!("{title} · {status}"),
        title,
        close_title,
        agent,
    }
}

pub fn agent_product_name(kind: TerminalAgentKind) -> &'static str {
    use TerminalAgentKind as K;
    match kind {
        K::ClaudeCode => "Claude Code",
        K::Codex => "Codex",
        K::OpenCode => "OpenCode",
        K::Pi => "Pi",
    }
}

fn agent_label(copy: &mut I18n, agent: &TerminalAgentSnapshot) -> (String, String) {
    use octarium_api::terminal_agents::{
        TerminalAgentCoverage as C, TerminalAgentLifecycle as L, TerminalAgentWork as W,
    };
    let title = agent
        .session_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| agent_product_name(agent.kind).into());
    let work = match agent.lifecycle {
        L::Starting => MessageId::TerminalAgentStarting,
        L::Stopping => MessageId::TerminalAgentStopping,
        L::Exited => MessageId::TerminalAgentExited,
        L::StartFailed => MessageId::TerminalAgentStartFailed,
        L::Alive => {
            if matches!(agent.coverage, C::Disconnected | C::Unsupported) {
                MessageId::TerminalAgentUnknown
            } else {
                match agent.work {
                    W::Unknown => MessageId::TerminalAgentUnknown,
                    W::Ready => MessageId::TerminalAgentReady,
                    W::Working => MessageId::TerminalAgentWorking,
                    W::WaitingForInput => MessageId::TerminalAgentWaitingForInput,
                    W::WaitingForPermission => MessageId::TerminalAgentWaitingForPermission,
                }
            }
        }
    };
    let coverage = match agent.coverage {
        C::Healthy => None,
        C::Partial => Some(MessageId::TerminalAgentPartial),
        C::Disconnected => Some(MessageId::TerminalAgentDisconnected),
        C::Unsupported => Some(MessageId::TerminalAgentUnsupported),
    };
    let work = copy.tr(work, &[]);
    let status = match coverage {
        Some(id) => format!("{work} · {}", copy.tr(id, &[])),
        None => work,
    };
    use octarium_api::terminal_agents::TerminalAgentTurn as T;
    let turn = match agent.last_turn {
        T::Unknown => MessageId::TerminalAgentTurnUnknown,
        T::InProgress => MessageId::TerminalAgentTurnInProgress,
        T::Ended => MessageId::TerminalAgentTurnEnded,
        T::Failed => MessageId::TerminalAgentTurnFailed,
        T::Interrupted => MessageId::TerminalAgentTurnInterrupted,
    };
    (title, format!("{status} · {}", copy.tr(turn, &[])))
}

fn state_copy(state: TerminalTabState) -> TerminalPageText {
    use TerminalPageText as P;
    use TerminalTabState as T;
    match state {
        T::NotStarted => P::NotStarted,
        T::Starting => P::Starting,
        T::Running => P::Running,
        T::Closing => P::Closing,
        T::Exited => P::Exited(None),
        T::Failed => P::Failed,
    }
}

#[cfg(test)]
mod tests;
