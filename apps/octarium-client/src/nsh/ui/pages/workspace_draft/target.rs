//! Project switching, target derivation and agent labelling for the draft.

use super::*;

pub(super) fn choose_project(
    state: &ViewState,
    selected_project: Signal<Option<(BackendId, ProjectId)>>,
    target: Signal<Option<WorkspaceDraftTarget>>,
    dirty: Signal<bool>,
    project: ProjectRow,
) -> bool {
    let backend = state.model.with_untracked(|model| {
        (model.connected
            && model.registry_request == Some(model.request)
            && model.projects.iter().any(|row| row.id == project.id))
        .then(|| {
            model
                .registry_service
                .as_ref()
                .map(|service| service.backend.clone())
        })
        .flatten()
    });
    let Some(backend) = backend else {
        return false;
    };
    // Persist the explicit project choice immediately, not only after settings
    // discovery succeeds; an unavailable backend then cannot leave the old
    // project in the saved payload.
    let next = target
        .get_untracked()
        .map(|prior| retarget(prior, backend.clone(), project.id.clone()));
    dirty.set(true);
    selected_project.set(Some((backend, project.id)));
    target.set(next);
    true
}

/// A project switch never carries the old project's advertised settings. The
/// prior agent key is retained until discovery advertises one for the new
/// project, so the saved target still identifies the explicit choice.
pub(super) fn retarget(
    target: WorkspaceDraftTarget,
    backend: BackendId,
    project: ProjectId,
) -> WorkspaceDraftTarget {
    if target.backend == backend && target.project == project {
        return target;
    }
    WorkspaceDraftTarget {
        backend,
        project,
        agent: target.agent,
        settings: WorkspaceDraftSettings::default(),
    }
}

pub(super) fn default_target(
    backend: BackendId,
    project: ProjectId,
    prior: Option<&WorkspaceDraftTarget>,
    settings: &ProjectAgentSettings,
) -> Option<WorkspaceDraftTarget> {
    let same_project =
        prior.is_some_and(|target| target.backend == backend && target.project == project);
    let agent = if same_project {
        prior.unwrap().agent.clone()
    } else {
        let option = settings
            .agents
            .iter()
            .find(|option| option.key == settings.selected_agent && option.available)
            .or_else(|| settings.agents.iter().find(|option| option.available))?;
        octarium_api::workspace::drafts::WorkspaceDraftAgent::Session {
            agent: option.key.clone(),
        }
    };
    let prior_settings = same_project
        .then(|| prior.map(|target| target.settings.clone()))
        .flatten()
        .unwrap_or_default();
    let displayed = settings.settings.displayed();
    let model = prior_settings.model.or_else(|| {
        displayed
            .and_then(|selection| selection.model.as_ref())
            .map(|choice| WorkspaceDraftModel {
                provider: choice.provider.clone(),
                id: choice.id.clone(),
            })
    });
    let thinking = prior_settings.thinking.or_else(|| {
        displayed.and_then(|selection| selection.thinking.as_ref().map(|choice| choice.0.clone()))
    });
    Some(WorkspaceDraftTarget {
        backend,
        project,
        agent,
        settings: WorkspaceDraftSettings { model, thinking },
    })
}

pub(super) fn agent_label(agent: &octarium_api::workspace::drafts::WorkspaceDraftAgent) -> String {
    match agent {
        octarium_api::workspace::drafts::WorkspaceDraftAgent::Session { agent } => agent.clone(),
        octarium_api::workspace::drafts::WorkspaceDraftAgent::Terminal { product } => {
            product.name().to_string()
        }
    }
}
