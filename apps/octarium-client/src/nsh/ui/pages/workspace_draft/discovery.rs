//! Settings discovery for the retained draft composer.
use super::*;
use crate::nsh::window::model::Model;

pub(super) fn install(
    model: Signal<Model>,
    selected_project: Signal<Option<(BackendId, ProjectId)>>,
    target: Signal<Option<WorkspaceDraftTarget>>,
    discovery: Signal<Discovery>,
    confirmed_settings: Signal<Option<SettingsRequest>>,
    save_error: SaveFeedback,
    enqueue: impl Fn(SettingsRequest) -> Result<DraftSettingsResult, String> + 'static,
) -> impl Fn() + 'static {
    let discovery_slot: Rc<RefCell<Option<DraftSettingsResult>>> = Rc::default();
    let requested: Rc<RefCell<Option<SettingsRequest>>> = Rc::default();
    let effect_slot = discovery_slot.clone();
    let effect_requested = requested.clone();
    effect(move || {
        let Some((backend, project)) = selected_project.get() else {
            effect_requested.borrow_mut().take();
            effect_slot.borrow_mut().take();
            confirmed_settings.set(None);
            discovery.set(Discovery::Idle);
            return;
        };
        let fence = model.with(|model| {
            if !(model.connected
                && model.registry_request == Some(model.request)
                && model
                    .registry_service
                    .as_ref()
                    .is_some_and(|service| service.backend == backend)
                && model.projects.iter().any(|row| row.id == project))
            {
                return None;
            }
            model
                .registry_service
                .clone()
                .map(|service| (model.request, service))
        });
        let Some((request, service)) = fence else {
            effect_requested.borrow_mut().take();
            effect_slot.borrow_mut().take();
            confirmed_settings.set(None);
            discovery.set(Discovery::Unavailable(
                "The selected project is not from the current registry observation".to_string(),
            ));
            return;
        };
        // Tracked: changing the agent re-runs discovery for the same project.
        let agent = target.get().and_then(|target| match target {
            WorkspaceDraftTarget {
                agent: octarium_api::workspace::drafts::WorkspaceDraftAgent::Session { agent },
                ..
            } => Some(agent),
            _ => None,
        });
        let key = (request, service, project, agent);
        if effect_requested.borrow().as_ref() == Some(&key) {
            return;
        }
        *effect_requested.borrow_mut() = Some(key.clone());
        effect_slot.borrow_mut().take();
        confirmed_settings.set(None);
        match enqueue(key) {
            Ok(slot) => {
                *effect_slot.borrow_mut() = Some(slot);
                discovery.set(Discovery::Loading);
            }
            Err(error) => discovery.set(Discovery::Unavailable(error)),
        }
    });
    let slot = discovery_slot;
    move || {
        let receipt = {
            let borrowed = slot.borrow();
            let Some(result) = borrowed.as_ref() else {
                return;
            };
            let Ok(guard) = result.lock() else {
                return;
            };
            let Some(receipt) = (*guard).clone() else {
                return;
            };
            receipt
        };
        *slot.borrow_mut() = None;
        let Some((backend, project)) = selected_project.get_untracked() else {
            return;
        };
        let agent = target.get_untracked().and_then(|target| match target {
            WorkspaceDraftTarget {
                agent: octarium_api::workspace::drafts::WorkspaceDraftAgent::Session { agent },
                ..
            } => Some(agent),
            _ => None,
        });
        if receipt.backend != backend
            || receipt.project != project.as_path()
            || receipt.agent != agent
        {
            return;
        }
        let ready_now = model.with_untracked(|model| {
            receipt_matches(
                &receipt,
                model.connected,
                model.request,
                model.registry_request,
                model.registry_service.as_ref(),
                &model.projects,
            )
        });
        if !ready_now {
            return;
        }
        // Only consume the mailbox. The settled key stays latched until
        // the project, agent or registry identity actually changes.
        let settings = match receipt.result {
            Ok(settings) => settings,
            Err(error) => {
                discovery.set(Discovery::Unavailable(error));
                return;
            }
        };
        let next = default_target(
            backend,
            project.clone(),
            target.get_untracked().as_ref(),
            &settings,
        );
        let mut confirmed = (receipt.request, receipt.service, project, receipt.agent);
        if confirmed.3.is_none()
            && let Some(next) = &next
            && let octarium_api::workspace::drafts::WorkspaceDraftAgent::Session { agent } =
                &next.agent
            && agent == &settings.selected_agent
        {
            // A default lookup already returned settings for this exact agent.
            // Adopting it must not trigger a second load of those same settings.
            confirmed.3 = Some(agent.clone());
            *requested.borrow_mut() = Some(confirmed.clone());
        }
        batch(|| {
            if let Some(next) = next
                && target.get_untracked().as_ref() != Some(&next)
            {
                target.set(Some(next));
                edited(save_error);
            }
            confirmed_settings.set(Some(confirmed));
            discovery.set(Discovery::Ready(Rc::new(settings)));
        });
    }
}
