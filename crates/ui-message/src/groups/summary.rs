//! Small factual summaries derived from displayed operations, not their prose
//! or raw envelopes. Activity-only updates replace one cached contribution.
use std::collections::{BTreeMap, HashMap};

use super::super::{
    locale::SessionLocale,
    presentation::{DisplayBody, DisplayRow, InformationKind},
};
use crate::{
    domain::ActivityState,
    i18n::message::{MessageId, UiValue},
};

#[derive(Clone, Copy)]
enum Action {
    Read,
    Edit,
    Write,
    Search,
    Command,
    Agent,
    Think,
    Review,
    Other,
}

impl Action {
    const ALL: [Self; 9] = [
        Self::Read,
        Self::Edit,
        Self::Write,
        Self::Search,
        Self::Command,
        Self::Agent,
        Self::Think,
        Self::Review,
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
            Self::Review => (
                MessageId::SessionActionsReviewing,
                MessageId::SessionActionsReviews,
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
    counts: [usize; 9],
    entries: HashMap<usize, Action>,
    active: BTreeMap<usize, ActivityState>,
}

impl Summary {
    pub(in super::super) fn update(&mut self, index: usize, row: &DisplayRow) {
        let DisplayBody::Information(info) = &row.body else {
            return;
        };
        let action = match info.kind {
            InformationKind::Terminal => Action::Command,
            InformationKind::Thinking => Action::Think,
            InformationKind::Tool => match info.summary.category {
                octarium_domain::session::tool::ToolCategory::Read => Action::Read,
                octarium_domain::session::tool::ToolCategory::Write => Action::Write,
                octarium_domain::session::tool::ToolCategory::Edit => Action::Edit,
                octarium_domain::session::tool::ToolCategory::Search => Action::Search,
                octarium_domain::session::tool::ToolCategory::Execute => Action::Command,
                octarium_domain::session::tool::ToolCategory::Delegate => Action::Agent,
                octarium_domain::session::tool::ToolCategory::Review => Action::Review,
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
        if let Some((index, _)) = self.active.iter().next_back() {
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
