//! Workspace display facts. Registry membership does not grant observation authority.
use std::{collections::HashMap, path::PathBuf};

use octarium_api::WorkspaceKey;
use octarium_domain::RuntimeState;
use octarium_i18n::message::MessageId;

use super::binding::Mode;
use crate::nsh::window::model::{Model, Status, WorkspaceRow};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Activity {
    Attention,
    Active,
    Quiet,
    Unobserved,
}

impl Activity {
    pub(super) fn message(self) -> MessageId {
        match self {
            Self::Attention => MessageId::NavigatorActivityAttention,
            Self::Active => MessageId::NavigatorActivityActive,
            Self::Quiet => MessageId::NavigatorActivityQuiet,
            Self::Unobserved => MessageId::NavigatorActivityUnobserved,
        }
    }

    fn from_session(state: &RuntimeState, pending_permission: bool) -> Self {
        if pending_permission
            || matches!(
                state,
                RuntimeState::WaitingForInput | RuntimeState::Crashed { .. }
            )
        {
            return Self::Attention;
        }
        match state {
            RuntimeState::Starting
            | RuntimeState::Running
            | RuntimeState::Retrying
            | RuntimeState::Compacting
            | RuntimeState::Stopping => Self::Active,
            _ => Self::Quiet,
        }
    }

    fn observed(model: &Model, key: &WorkspaceKey) -> Self {
        if !model.connected
            || !matches!(model.status, Status::Observing)
            || model.selected.as_ref() != Some(key)
            || !model
                .service
                .as_ref()
                .is_some_and(|service| service.backend == key.backend)
        {
            return Self::Unobserved;
        }
        model
            .sessions
            .iter()
            .filter(|row| &row.key.workspace == key)
            .map(|row| Self::from_session(&row.state, !row.permissions.is_empty()))
            .min()
            .unwrap_or(Self::Quiet)
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct GitFacts {
    pub(super) branch: Option<String>,
    pub(super) worktree: PathBuf,
}

impl GitFacts {
    pub(super) fn observed(model: &Model) -> Option<(&WorkspaceKey, Self)> {
        let scope = model.git.scope.as_ref()?;
        let snapshot = model.git.snapshot.as_ref()?;
        let service = model.registry_service.as_ref()?;
        if !model.connected
            || model.git.error.is_some()
            || scope.request != model.request
            || model.registry_request != Some(model.request)
            || model.selected.as_ref() != Some(&scope.workspace)
            || snapshot.workspace != scope.workspace
            || scope.workspace.backend != service.backend
        {
            return None;
        }
        Some((
            &scope.workspace,
            Self {
                branch: snapshot.value.status.head.branch.clone(),
                worktree: snapshot.repository.worktree_root.clone(),
            },
        ))
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Summary {
    pub(super) daemon: String,
    pub(super) project: Option<String>,
    pub(super) git: Option<GitFacts>,
    pub(super) activity: Activity,
}

impl Summary {
    pub(super) fn for_workspace(
        model: &Model,
        row: &WorkspaceRow,
        git: &HashMap<WorkspaceKey, GitFacts>,
        mode: Mode,
        valid: bool,
    ) -> Self {
        let daemon = model
            .registry_service
            .as_ref()
            .filter(|service| service.backend == row.key.backend)
            .and_then(|_| model.server_hostname.as_ref())
            .cloned()
            .unwrap_or_else(|| row.key.backend.as_str().to_owned());
        Self {
            daemon,
            project: (mode == Mode::Activity).then(|| row.project.clone()),
            git: valid.then(|| git.get(&row.key).cloned()).flatten(),
            activity: if valid {
                Activity::observed(model, &row.key)
            } else {
                Activity::Unobserved
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attention_wins_over_active_and_quiet_sessions() {
        use RuntimeState::*;
        assert_eq!(Activity::from_session(&Running, true), Activity::Attention);
        assert_eq!(
            Activity::from_session(&WaitingForInput, false),
            Activity::Attention
        );
        assert_eq!(Activity::from_session(&Idle, false), Activity::Quiet);
        let summary = [Idle, Compacting, WaitingForInput]
            .iter()
            .map(|state| Activity::from_session(state, false))
            .min();
        assert_eq!(summary, Some(Activity::Attention));
    }
}
