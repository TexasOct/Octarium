//! Window-local tab read receipts. Labels and generic snapshot revisions are
//! deliberately not activity or completion identities.
use std::collections::HashMap;

use octarium_api::{
    ServiceId, WorkspaceKey,
    terminal_agents::{
        TerminalAgentKind, TerminalAgentLifecycle as L, TerminalAgentRunId, TerminalAgentSnapshot,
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
    Program(TerminalAgentKind),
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
    pub(crate) fn terminal(
        agent: Option<&TerminalAgentSnapshot>,
        program: Option<&octarium_ui_terminal::pty::ProgramStatus>,
    ) -> Option<Self> {
        use octarium_ui_terminal::pty::ProgramState as P;
        let reported = program
            .and_then(|report| TerminalAgentKind::from_program_status_app(report.app.as_deref()?));
        let (scope, kind) = match agent {
            Some(agent) => (Scope::Terminal(agent.run.clone()), agent.kind),
            None => (Scope::Program(reported?), reported?),
        };
        // A program report only speaks for the product it names.
        let osc = program.filter(|_| reported == Some(kind));
        // PTY lifecycle is not activity: a failed start or a non-zero exit
        // stays authoritative even if the program also claims to be working.
        let start_failed = agent.is_some_and(|agent| agent.lifecycle == L::StartFailed);
        let failed_exit = agent.is_some_and(|agent| agent.exit_code.is_some_and(|code| code != 0));
        let native_active = agent.is_some_and(|agent| {
            matches!(agent.lifecycle, L::Starting | L::Stopping)
                || (agent.lifecycle == L::Alive && agent.work == W::Working)
        });
        let native_waiting = agent.is_some_and(|agent| {
            matches!(agent.work, W::WaitingForInput | W::WaitingForPermission)
        });
        let native_outcome = agent.and_then(|agent| {
            if native_active {
                None
            } else if start_failed || failed_exit || agent.last_turn == T::Failed {
                Some(Outcome::Error)
            } else if agent.last_turn == T::Ended {
                Some(Outcome::Success)
            } else {
                None
            }
        });
        // The protocol is the baseline once a program speaks it; native
        // observation supplies the fallback until then.
        let (active, waiting, outcome) = match osc {
            Some(report) => {
                let reported = match report.state {
                    P::Done => Some(Outcome::Success),
                    P::Error => Some(Outcome::Error),
                    _ => None,
                };
                (
                    matches!(
                        report.state,
                        P::Working
                            | P::WaitingForInput
                            | P::WaitingForPermission
                            | P::WaitingForAuth
                    ),
                    matches!(report.state, P::WaitingForInput | P::WaitingForPermission),
                    (start_failed || failed_exit)
                        .then_some(Outcome::Error)
                        .or(reported),
                )
            }
            None => (native_active, native_waiting, native_outcome),
        };
        Some(Self {
            scope,
            active,
            waiting,
            outcome,
            receipt: None, // Revision also changes for names/coverage: not a turn ID.
            initially_unread: true,
        })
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
    /// Done and error are one-shot: they last only until the tab is read.
    /// Ongoing work outranks an unread older result, and failure outranks both
    /// so a crash is never hidden behind a pulse.
    fn status(&self) -> StatusLight {
        self.status_with(self.unread)
    }
    fn status_with(&self, unread: Option<Outcome>) -> StatusLight {
        match unread {
            Some(Outcome::Error) => StatusLight::Error,
            _ if self.observed.active || self.observed.waiting => StatusLight::Running,
            Some(Outcome::Success) => StatusLight::Done,
            _ => StatusLight::Normal,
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
    /// A terminal that lost its source (interrupted program, returned shell)
    /// is no longer working. Its unread result stays until it is read.
    pub(crate) fn release(&mut self, key: &TabKey) {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.observed.active = false;
            entry.observed.waiting = false;
            entry.observed.outcome = None;
        }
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
    /// Every workspace with a retained tab, so a light can be published for it.
    pub(crate) fn workspaces(&self) -> impl Iterator<Item = &WorkspaceKey> {
        self.entries.keys().map(|(workspace, _)| workspace)
    }
    /// A workspace shows the strongest state of its own tabs. Reading the
    /// workspace acknowledges its results, so done and error decay here too.
    pub(crate) fn workspace(&self, key: &WorkspaceKey, reading: bool) -> StatusLight {
        self.entries
            .iter()
            .filter(|((workspace, _), _)| workspace == key)
            .map(|(_, entry)| entry.status_with(if reading { None } else { entry.unread }))
            .fold(StatusLight::Normal, |strongest, status| match status {
                StatusLight::Error => StatusLight::Error,
                _ if strongest == StatusLight::Error => strongest,
                StatusLight::Running => StatusLight::Running,
                _ if strongest == StatusLight::Running => strongest,
                StatusLight::Done => StatusLight::Done,
                StatusLight::Normal => strongest,
            })
    }
}

#[cfg(test)]
mod tests;
