//! Workspace display facts. Registry membership does not grant observation authority.
use std::{collections::HashMap, path::PathBuf};

use octarium_api::{
    WorkspaceKey, observe::summary::Activity as MemberActivity, terminal_agents::TerminalAgentKind,
};
use octarium_i18n::message::MessageId;
use octarium_ui_files::git::reader::GitPresence;

use super::binding::Mode;
use crate::nsh::window::model::{Model, WorkspaceRow};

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

    fn observed(model: &Model, key: &WorkspaceKey) -> Self {
        if !model.connected
            || !model
                .registry_service
                .as_ref()
                .is_some_and(|s| s.backend == key.backend)
        {
            return Self::Unobserved;
        }
        match model.member_activity.get(key).map(|row| row.activity) {
            Some(MemberActivity::Error | MemberActivity::NeedsAttention) => Self::Attention,
            Some(MemberActivity::Active) => Self::Active,
            Some(MemberActivity::Completed | MemberActivity::Idle) => Self::Quiet,
            _ => Self::Unobserved,
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct GitFacts {
    pub(super) branch: Option<String>,
    pub(super) worktree: PathBuf,
    pub(super) linked_worktree: bool,
}

impl GitFacts {
    pub(super) fn observed(model: &Model) -> Option<(&WorkspaceKey, Self)> {
        let scope = model.git.scope.as_ref()?;
        if !matches!(model.git.presence, GitPresence::Repository) {
            return None;
        }
        let overview = model.git.overview.as_ref()?;
        let repository = overview.repository()?;
        let status = overview.status()?;
        let service = model.registry_service.as_ref()?;
        if !model.connected
            || scope.request != model.request
            || model.registry_request != Some(model.request)
            || model.selected.as_ref() != Some(&scope.workspace)
            || scope.workspace.backend != service.backend
        {
            return None;
        }
        Some((
            &scope.workspace,
            Self {
                branch: status.head.branch.clone(),
                worktree: repository.worktree_root.clone(),
                linked_worktree: repository.git_directory != repository.common_directory,
            },
        ))
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Summary {
    pub(super) daemon: String,
    pub(super) host_index: usize,
    pub(super) project: Option<String>,
    pub(super) project_title: String,
    pub(super) git: Option<GitFacts>,
    pub(super) agents: Vec<TerminalAgentKind>,
    pub(super) activity: Activity,
}

impl Summary {
    pub(super) fn for_workspace(
        model: &Model,
        row: &WorkspaceRow,
        git: &HashMap<WorkspaceKey, GitFacts>,
        agents: &HashMap<WorkspaceKey, Vec<TerminalAgentKind>>,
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
        let host_index = model
            .daemons
            .iter()
            .position(|d| {
                d.service
                    .as_ref()
                    .is_some_and(|service| service.backend == row.key.backend)
            })
            .unwrap_or(0);
        let fallback_git = model.workspace_git.get(&row.key).map(|item| GitFacts {
            branch: item.branch.clone(),
            worktree: item.worktree.clone(),
            linked_worktree: item.linked_worktree,
        });
        Self {
            daemon,
            host_index,
            project: (mode == Mode::Activity).then(|| row.project.clone()),
            project_title: row.project.clone(),
            git: valid
                .then(|| git.get(&row.key).cloned().or(fallback_git))
                .flatten(),
            agents: if valid {
                agents.get(&row.key).cloned().unwrap_or_default()
            } else {
                Vec::new()
            },
            activity: if valid {
                Activity::observed(model, &row.key)
            } else {
                Activity::Unobserved
            },
        }
    }
}
