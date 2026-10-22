//! Small factual summaries derived from displayed operations, not their prose
//! or raw envelopes. Activity-only updates replace one cached contribution.
use super::super::locale::SessionLocale;
use super::super::presentation::{DisplayBody, DisplayRow, InformationKind};
use crate::domain::ActivityState;
use crate::i18n::message::{MessageId, UiValue};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy)]
enum Action {
    Read,
    Edit,
    Write,
    Search,
    Command,
    Agent,
    Think,
    Other,
}

impl Action {
    const ALL: [Self; 8] = [
        Self::Read,
        Self::Edit,
        Self::Write,
        Self::Search,
        Self::Command,
        Self::Agent,
        Self::Think,
        Self::Other,
    ];

    fn copy(self) -> (MessageId, MessageId) {
        match self {
            Self::Read => (
                MessageId::SessionActionsReading,
                MessageId::SessionActionsReads,
            ),
            Self::Edit => (
                MessageId::SessionActionsEditing,
                MessageId::SessionActionsEdits,
            ),
            Self::Write => (
                MessageId::SessionActionsWriting,
                MessageId::SessionActionsWrites,
            ),
            Self::Search => (
                MessageId::SessionActionsSearching,
                MessageId::SessionActionsSearches,
            ),
            Self::Command => (
                MessageId::SessionActionsExecuting,
                MessageId::SessionActionsCommands,
            ),
            Self::Agent => (
                MessageId::SessionActionsDelegating,
                MessageId::SessionActionsAgents,
            ),
            Self::Think => (
                MessageId::SessionActionsThinking,
                MessageId::SessionActionsThoughts,
            ),
            Self::Other => (
                MessageId::SessionActionsWorking,
                MessageId::SessionActionsRecords,
            ),
        }
    }
}

#[derive(Default)]
pub(in super::super) struct Summary {
    counts: [usize; 8],
    entries: HashMap<usize, Action>,
    active: BTreeMap<usize, ActivityState>,
}

impl Summary {
    pub(in super::super) fn update(&mut self, index: usize, row: &DisplayRow) {
        let DisplayBody::Information(info) = &row.body else {
            return;
        };
        let name = info.label.as_deref().unwrap_or_default();
        let action = match info.kind {
            InformationKind::Terminal => Action::Command,
            InformationKind::Thinking => Action::Think,
            InformationKind::Tool => match name.rsplit('.').next().unwrap_or(name) {
                "read" | "Read" => Action::Read,
                "edit" | "Edit" | "apply_patch" => Action::Edit,
                "write" | "Write" => Action::Write,
                "grep" | "rg" | "find" | "search" | "symbol_search" | "ast_grep_search"
                | "pi-worker-search" => Action::Search,
                "bash" | "Bash" | "exec" | "execute" | "ctx_execute" | "ctx_batch_execute" => {
                    Action::Command
                }
                "subagent" | "agent" | "task" | "pi-worker" | "jev-agents" => Action::Agent,
                _ => Action::Other,
            },
            _ => Action::Other,
        };
        let active = match info.state {
            Some(
                state @ (ActivityState::Running
                | ActivityState::Queued
                | ActivityState::WaitingForInput),
            ) => Some(state),
            None if row
                .sources
                .iter()
                .any(|source| source.timeline_index.is_none()) =>
            {
                Some(ActivityState::Running)
            }
            _ => None,
        };
        if let Some(old) = self.entries.insert(index, action) {
            self.counts[old as usize] -= 1;
        }
        self.counts[action as usize] += 1;
        if let Some(state) = active {
            self.active.insert(index, state);
        } else {
            self.active.remove(&index);
        }
    }

    pub(in super::super) fn is_active(&self) -> bool {
        !self.active.is_empty()
    }

    pub(in super::super) fn text(&self, locale: &SessionLocale) -> String {
        if let Some((index, _)) = self.active.last_key_value() {
            return locale.text(self.entries[index].copy().0);
        }
        let mut actions = Action::ALL
            .into_iter()
            .filter(|action| self.counts[*action as usize] > 0)
            .collect::<Vec<_>>();
        actions.sort_by_key(|action| std::cmp::Reverse(self.counts[*action as usize]));
        let more = actions.len() >= 3;
        let parts = actions
            .into_iter()
            .take(3)
            .map(|action| locale.text(action.copy().1))
            .collect::<Vec<_>>();
        let summary = parts.join(&locale.text(MessageId::SessionActionsSeparator));
        if more {
            locale.tr(
                MessageId::SessionActionsMore,
                &[("summary", UiValue::Text(summary))],
            )
        } else {
            summary
        }
    }
}
