//! Presentation and explicit admission for the window-owned first prompt.
use octarium_api::workspace::drafts::{WorkspaceDraftAgent, WorkspaceProvisioningId};
use octarium_i18n::message::UiText;
use octarium_ui_theme::{design::FeedbackLevel, occlusion::Occlusion};

use super::*;
use crate::{
    WorkspaceExecutionOutcome, WorkspaceProvisioningOutcome,
    nsh::{
        ui::notifications::Notifications,
        window::{
            Page,
            model::Model,
            provisioning::{self, ProvisioningFailure, ProvisioningObserver, ProvisioningReport},
        },
    },
};

mod navigation;

#[derive(Clone, Copy)]
pub(super) struct Input {
    pub editor: LocalDraftEditor,
    pub body: Signal<String>,
    pub entries: Signal<Vec<DraftAttachment>>,
    pub target: Signal<Option<WorkspaceDraftTarget>>,
    pub save: SaveFeedback,
    pub discovery: Signal<Discovery>,
    pub confirmed_settings: Signal<Option<SettingsRequest>>,
    pub picking_images: Signal<bool>,
    pub sending: Signal<bool>,
}

fn scope(model: &Model) -> Option<(u64, ServiceId)> {
    if !model.connected || model.registry_request != Some(model.request) {
        return None;
    }
    let service = model.registry_service.as_ref()?;
    (service.epoch != 0).then(|| (model.request, service.clone()))
}

pub(super) fn confirmed_pi_target(
    target: &WorkspaceDraftTarget,
    scope: &(u64, ServiceId),
    confirmed: Option<&SettingsRequest>,
    discovery: &Discovery,
    images: bool,
) -> bool {
    let (Some((request, service, project, agent)), Discovery::Ready(settings)) =
        (confirmed, discovery)
    else {
        return false;
    };
    let Some(model) = &target.settings.model else {
        return false;
    };
    if *request != scope.0
        || service != &scope.1
        || target.backend != service.backend
        || &target.project != project
        || agent.as_deref() != Some("pi")
        || !matches!(&target.agent, WorkspaceDraftAgent::Session { agent } if agent == "pi")
        || settings.selected_agent != "pi"
        || !settings
            .agents
            .iter()
            .any(|agent| agent.key == "pi" && agent.available)
    {
        return false;
    }
    settings.settings.models.iter().any(|option| {
        option.identity.provider == model.provider
            && option.identity.id == model.id
            && (!images || option.supports_image_input)
            && target
                .settings
                .thinking
                .as_ref()
                .is_none_or(|thinking| option.levels.iter().any(|value| &value.0 == thinking))
    })
}

fn editor_ready(input: Input) -> bool {
    input.body.with(|body| input.editor.ready_for_text(body))
}

type Scope = (u64, ServiceId);

pub(super) fn actions(state: ViewState, copy: Copy, input: Input) -> impl IntoElement {
    let model = state.model;
    let page = state.page;
    let composing = state.draft_composing;
    let occlusion = use_context::<Occlusion>();
    let notifications = use_context::<Notifications>();
    let connected = signal(None::<(Scope, bool, bool)>);
    let pending = input.sending;
    let observer = Rc::new(RefCell::new(
        None::<(navigation::Intent, ProvisioningObserver)>,
    ));
    let navigation = Rc::new(RefCell::new(None::<navigation::Destination>));
    {
        let observer = observer.clone();
        let state = state.clone();
        let connection = state.connection.clone();
        let navigation = navigation.clone();
        set_interval(Duration::from_millis(16), move || {
            let connection_scope = model.with_untracked(scope).and_then(|current| {
                let authority = connection
                    .as_ref()?
                    .draft_authority(current.0, &current.1)?;
                let send = authority.control.supports_workspace_provisioning_reserve()
                    && authority.control.supports_workspace_execution();
                let images = authority.control.supports_workspace_image_execution();
                Some((current, send, images))
            });
            connected.set(connection_scope);
            let result = observer
                .borrow()
                .as_ref()
                .map(|(intent, observer)| (intent.clone(), observer.try_poll()));
            if let Some((intent, Some(report))) = result {
                observer.borrow_mut().take();
                pending.set(false);
                if let Some(destination) = intent.destination(&report) {
                    // The accepted prompt now lives in the real session: reset
                    // the form unless the user already started a new one.
                    if input.save.revision.get_untracked() == intent.edit_revision
                        && !composing.get_untracked()
                        && editor_ready(input)
                    {
                        let label = tr(copy, MessageId::WorkspaceDraftEditorLabel);
                        if input.editor.restore_text(String::new(), &label) {
                            input.body.set(String::new());
                            input.entries.set(Vec::new());
                        }
                    }
                    if let Some(connection) = connection.as_ref() {
                        let (request, service) = &intent.scope;
                        connection.refresh_draft_registry(
                            *request,
                            service.clone(),
                            intent.operation.clone(),
                        );
                    }
                    navigation.replace(Some(destination));
                }
                let (message, level) = feedback(report);
                notify(notifications, message, level);
            }
            if let Some(mut destination) = navigation.take()
                && !destination.poll(&state, input.save, occlusion)
            {
                navigation.replace(Some(destination));
            }
        });
    }

    let can_send = computed(move || {
        if page.get() != Page::LocalDraft
            || occlusion.is_some_and(Occlusion::blocked)
            || composing.get()
            || pending.get()
            || input.picking_images.get()
            || input.save.error.with(Option::is_some)
            || (input.body.with(|body| body.trim().is_empty()) && input.entries.with(Vec::is_empty))
            || input.entries.with(|entries| {
                entries.iter().any(|entry| {
                    !matches!(&entry.attachment, WorkspaceDraftAttachment::Image { .. })
                })
            })
        {
            return false;
        }
        let Some((captured, true, image_route)) = connected.get() else {
            return false;
        };
        let images = input.entries.with(|entries| !entries.is_empty());
        if images && !image_route {
            return false;
        }
        model.with(|model| {
            scope(model).as_ref() == Some(&captured)
                && input.target.with(|target| {
                    target.as_ref().is_some_and(|target| {
                        model.projects.iter().any(|row| row.id == target.project)
                            && confirmed_pi_target(
                                target,
                                &captured,
                                input.confirmed_settings.get().as_ref(),
                                &input.discovery.get(),
                                images,
                            )
                    })
                })
        }) && editor_ready(input)
    });
    let send = move || {
        if !can_send.get_untracked() {
            return;
        }
        let Some((request, service)) = model.with_untracked(scope) else {
            return;
        };
        let Some(authority) = state
            .connection
            .as_ref()
            .and_then(|connection| connection.draft_authority(request, &service))
        else {
            notify(
                notifications,
                MessageId::WorkspaceDraftSendUnavailable,
                FeedbackLevel::Warning,
            );
            return;
        };
        let (Some(target), Ok(operation)) = (
            input.target.get_untracked(),
            WorkspaceProvisioningId::generate(),
        ) else {
            notify(
                notifications,
                MessageId::WorkspaceDraftSendFailed,
                FeedbackLevel::Error,
            );
            return;
        };
        let payload = input.entries.with_untracked(|entries| {
            content(
                input.body.get_untracked(),
                entries,
                &Some(target.clone()),
                None,
            )
            .payload
        });
        match provisioning::provision(target, payload, operation.clone(), authority) {
            Ok(next) => {
                navigation.take();
                *observer.borrow_mut() = Some((
                    navigation::Intent {
                        scope: (request, service),
                        operation,
                        edit_revision: input.save.revision.get_untracked(),
                        overlay: occlusion.and_then(Occlusion::acquisition),
                        foreground: state
                            .tab_foreground
                            .get_untracked()
                            .then(|| state.tab_foreground_revision.get_untracked()),
                    },
                    next,
                ));
                pending.set(true);
            }
            Err(_) => notify(
                notifications,
                MessageId::WorkspaceDraftSendFailed,
                FeedbackLevel::Error,
            ),
        }
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(space::SM))
        .child(
            text(move || {
                if pending.get() {
                    tr(copy, MessageId::WorkspaceDraftSendPending)
                } else if input.entries.with(|entries| {
                    entries.iter().any(|entry| {
                        !matches!(&entry.attachment, WorkspaceDraftAttachment::Image { .. })
                    })
                }) {
                    tr(copy, MessageId::WorkspaceDraftSendImagesOnly)
                } else if input.entries.with(|entries| !entries.is_empty()) {
                    match (connected.get(), input.target.get(), input.discovery.get()) {
                        (Some((_, true, false)), _, _) => {
                            tr(copy, MessageId::WorkspaceDraftSendImageUpgrade)
                        }
                        (_, Some(target), Discovery::Ready(settings))
                            if target.settings.model.as_ref().is_some_and(|model| {
                                settings.settings.models.iter().any(|option| {
                                    option.identity.provider == model.provider
                                        && option.identity.id == model.id
                                        && !option.supports_image_input
                                })
                            }) =>
                        {
                            tr(copy, MessageId::WorkspaceDraftSendImageModel)
                        }
                        _ => String::new(),
                    }
                } else {
                    String::new()
                }
            })
            .modern_secondary(),
        )
        .child(
            style::send_action_with_availability(computed(move || !can_send.get()))
                .disabled(move || !can_send.get())
                .accessibility_label(move || {
                    Some(tr(copy, MessageId::WorkspaceDraftSendAccessibility).into())
                })
                .on_press(send),
        )
}

fn notify(notifications: Option<Notifications>, message: MessageId, level: FeedbackLevel) {
    if let Some(notifications) = notifications {
        notifications.publish_at(UiText::message(message), level);
    }
}

fn feedback(report: ProvisioningReport) -> (MessageId, FeedbackLevel) {
    use FeedbackLevel::{Error, Info, Warning};
    use MessageId::*;
    match report.outcome {
        Ok(WorkspaceExecutionOutcome::Accepted(_)) => (WorkspaceDraftSendAccepted, Info),
        Ok(WorkspaceExecutionOutcome::Missing) => (WorkspaceDraftSendMissing, Warning),
        Ok(WorkspaceExecutionOutcome::Reserved | WorkspaceExecutionOutcome::Pending) => {
            (WorkspaceDraftSendPending, Info)
        }
        Ok(WorkspaceExecutionOutcome::Unknown(_) | WorkspaceExecutionOutcome::Busy(_))
        | Err(ProvisioningFailure::Reservation(
            WorkspaceProvisioningOutcome::Unknown(_) | WorkspaceProvisioningOutcome::Busy(_),
        )) => (WorkspaceDraftSendUnknown, Warning),
        Err(ProvisioningFailure::InvalidPrompt(error)) => {
            let message = if error.code == octarium_api::ErrorCode::Oversized {
                WorkspaceDraftSendImagesTooLarge
            } else {
                WorkspaceDraftSendInvalidImage
            };
            (message, Error)
        }
        Err(ProvisioningFailure::Local(error)) => {
            eprintln!("first send failed locally: {error}");
            (WorkspaceDraftSendFailed, Error)
        }
        Err(ProvisioningFailure::Reservation(_)) | Ok(WorkspaceExecutionOutcome::Refused(_)) => {
            (WorkspaceDraftSendFailed, Error)
        }
    }
}
