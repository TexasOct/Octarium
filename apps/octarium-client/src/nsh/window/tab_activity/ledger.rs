//! Window-local tab read receipts. Labels and generic snapshot revisions are
//! deliberately not activity or completion identities.
use std::collections::HashMap;

use octarium_api::{
    ServiceId, WorkspaceKey,
    terminal_agents::{
        TerminalAgentLifecycle as L, TerminalAgentRunId, TerminalAgentSnapshot,
        TerminalAgentTurn as T, TerminalAgentWork as W,
    },
};
use octarium_domain::RuntimeState;
use octarium_ui_theme::style::StatusLight;

use crate::runtime::snapshot::NativeTab;
pub(crate) use crate::runtime::snapshot::Outcome;
use octarium_ui_surface::window::resource::ResourceKey;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    Native(ServiceId, Option<u64>),
    Terminal(TerminalAgentRunId),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Observation {
    pub(crate) scope: Scope,
    pub(crate) active: bool,
    pub(crate) waiting: bool,
    pub(crate) outcome: Option<Outcome>,
    pub(crate) receipt: Option<String>,
    pub(crate) initially_unread: bool,
}
impl Observation {
    pub(crate) fn native(
        service: ServiceId,
        incarnation: Option<u64>,
        runtime: &RuntimeState,
        facts: &NativeTab,
    ) -> Self {
        Self {
            scope: Scope::Native(service, incarnation),
            active: matches!(
                runtime,
                RuntimeState::Starting
                    | RuntimeState::Running
                    | RuntimeState::Retrying
                    | RuntimeState::Compacting
                    | RuntimeState::Stopping
            ),
            waiting: matches!(runtime, RuntimeState::WaitingForInput),
            outcome: if matches!(runtime, RuntimeState::Crashed { .. }) {
                Some(Outcome::Error)
            } else {
                facts.completion.as_ref().map(|(_, outcome)| *outcome)
            },
            receipt: facts.completion.as_ref().map(|(id, _)| id.clone()),
            initially_unread: facts.unread || matches!(runtime, RuntimeState::Crashed { .. }),
        }
    }
    pub(crate) fn terminal(agent: &TerminalAgentSnapshot) -> Self {
        let active = matches!(agent.lifecycle, L::Starting | L::Stopping)
            || (agent.lifecycle == L::Alive && agent.work == W::Working);
        Self {
            scope: Scope::Terminal(agent.run.clone()),
            active,
            waiting: matches!(agent.work, W::WaitingForInput | W::WaitingForPermission),
            outcome: if active {
                None
            } else if agent.lifecycle == L::StartFailed
                || agent.exit_code.is_some_and(|code| code != 0)
                || agent.last_turn == T::Failed
            {
                Some(Outcome::Error)
            } else if agent.last_turn == T::Ended {
                Some(Outcome::Success)
            } else {
                None
            },
            receipt: None, // Revision also changes for names/coverage: not a turn ID.
            initially_unread: true,
        }
    }
}

/// What a tab shows: the one status light plus the unread turn receipt that
/// the tab's accessible name reports. Reading, not the light, acknowledges
/// a result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Indicator {
    pub(crate) status: StatusLight,
    pub(crate) unread: Option<Outcome>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    observed: Observation,
    completed_receipt: Option<String>,
    unread: Option<Outcome>,
}
pub(crate) type TabKey = (WorkspaceKey, ResourceKey);
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ledger {
    entries: HashMap<TabKey, Entry>,
}
impl Entry {
    /// A failed turn outranks ongoing work, so an error is never hidden behind
    /// a running light. A turn blocked on the user is still open, so waiting
    /// keeps the running light instead of a fourth state.
    fn status(&self) -> StatusLight {
        if self.unread == Some(Outcome::Error) || self.observed.outcome == Some(Outcome::Error) {
            StatusLight::Error
        } else if self.observed.active || self.observed.waiting {
            StatusLight::Running
        } else {
            StatusLight::Normal
        }
    }
}
impl Ledger {
    pub(crate) fn observe(&mut self, key: TabKey, observed: Observation, reading: bool) {
        let previous = self
            .entries
            .get(&key)
            .filter(|entry| entry.observed.scope == observed.scope);
        let completed = observed.outcome.is_some()
            && previous.map_or(observed.initially_unread, |entry| {
                if observed.receipt.is_some() {
                    entry.completed_receipt != observed.receipt
                } else {
                    entry.observed.active || entry.observed.outcome != observed.outcome
                }
            });
        let completed_receipt = observed
            .receipt
            .clone()
            .or_else(|| previous.and_then(|entry| entry.completed_receipt.clone()));
        let unread = if reading {
            None
        } else if completed {
            observed.outcome
        } else {
            previous.and_then(|entry| entry.unread)
        };
        self.entries.insert(
            key,
            Entry {
                observed,
                completed_receipt,
                unread,
            },
        );
    }
    pub(crate) fn read(&mut self, key: &TabKey) {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.unread = None;
        }
    }
    pub(crate) fn close(&mut self, key: &TabKey) {
        self.entries.remove(key);
    }
    pub(crate) fn indicator(&self, key: &TabKey) -> Indicator {
        self.entries
            .get(key)
            .map_or(Indicator::default(), |entry| Indicator {
                status: entry.status(),
                unread: entry.unread,
            })
    }
}

#[cfg(test)]
mod tests;
