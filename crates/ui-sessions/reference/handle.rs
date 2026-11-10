//! Selected production feature operations over the one retained UI controller.
//! Workspace owns catalog/dock placement; this owner binds presentation actions.
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use gpui_kit::{App, AppContext, Entity, Window, component::dock::BasePanel as _};

use super::{
    controller::{CommandFeedback, SessionController},
    panel::SessionPanel,
};
use crate::domain::{SessionId, SessionSummary};

mod operations;
mod read;
pub use read::{SessionObservation, SessionsRead, WeakSessionObservation};

/// Opaque equality token for existing retained dialog captures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionsOwnerId(usize);

/// Weak feature identity for surfaces retained beyond their workspace mount.
#[derive(Clone, Default)]
pub struct WeakSessionsHandle {
    controller: Weak<RefCell<SessionController>>,
}

impl WeakSessionsHandle {
    pub fn upgrade(&self) -> Option<SessionsHandle> {
        self.controller
            .upgrade()
            .map(|controller| SessionsHandle { controller })
    }

    pub fn inspection_sink(&self) -> super::controller::SubagentInspectionSink {
        SessionController::inspection_sink(self.controller.clone())
    }
}

#[derive(Clone, Copy)]
pub enum SessionMount {
    Docked,
    Standalone,
}

/// Clones share the same controller, panels, observation intake and client drafts.
/// There is no Deref, raw controller getter, execution worker or second reducer.
#[derive(Clone)]
pub struct SessionsHandle {
    controller: Rc<RefCell<SessionController>>,
}

/// One explicit rediscovery's original command receipt. Backend completes it
/// after observation recovery or terminal failure, not merely dispatch. Completion
/// is published through the session observation; reading never sends a command.
/// There is no terminal registry: the caller and the bounded command queue own it.
#[derive(Clone)]
pub struct ObservationRefreshReceipt {
    pub(crate) request: octarium_api::RequestId,
    pub(crate) lease: octarium_api::identity::RuntimeLease,
    pub(crate) outcome: Rc<RefCell<Option<Result<(), octarium_api::BackendError>>>>,
}

impl ObservationRefreshReceipt {
    pub fn request_id(&self) -> &octarium_api::RequestId {
        &self.request
    }

    pub fn generation(&self) -> u64 {
        self.lease.generation
    }

    pub fn outcome(&self) -> Option<Result<(), octarium_api::BackendError>> {
        self.outcome.borrow().clone()
    }
}

impl SessionsHandle {
    pub fn try_refresh_subagent_observation(
        &self,
        id: &SessionId,
    ) -> Result<ObservationRefreshReceipt, CommandFeedback> {
        self.controller
            .try_borrow_mut()
            .map_err(|_| CommandFeedback::Busy)?
            .refresh_subagent_observation(id)
    }
    /// Edit an unsubmitted draft on the existing retained client owner.
    pub fn set_draft<C: AppContext>(
        &self,
        id: &SessionId,
        mode: octarium_domain::session::DraftMode,
        text: String,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        let controller = self
            .controller
            .try_borrow_mut()
            .map_err(|_| CommandFeedback::Busy)?;
        let resource = controller.resource(id).ok_or(CommandFeedback::NotOpen)?;
        resource.update(cx, |resource, cx| {
            if !matches!(resource.close_phase(), super::ClosePhase::Open) {
                return Err(CommandFeedback::Stopping);
            }
            if !resource.drafts_ready() {
                return Err(CommandFeedback::Busy);
            }
            resource.set_draft(mode, text);
            cx.notify();
            Ok(())
        })
    }

    pub fn from_backend(
        backend: octarium_api::BackendHandle,
        workspace: octarium_api::WorkspaceKey,
        wake: Option<octarium_api::Wake>,
    ) -> Result<Self, octarium_api::BackendError> {
        SessionController::from_backend(backend, workspace, wake).map(|controller| Self {
            controller: Rc::new(RefCell::new(controller)),
        })
    }

    /// Bind client-local draft storage before retaining any panels. Registration
    /// and polling do not wait for disk IO; loading gates composer mutation.
    pub fn from_backend_with_drafts(
        backend: octarium_api::BackendHandle,
        workspace: octarium_api::WorkspaceKey,
        wake: Option<octarium_api::Wake>,
        drafts: std::sync::Arc<dyn octarium_api::SessionDraftPersistence>,
    ) -> Result<Self, octarium_api::BackendError> {
        SessionController::from_backend_with_drafts(backend, workspace, wake, drafts).map(
            |controller| Self {
                controller: Rc::new(RefCell::new(controller)),
            },
        )
    }

    pub fn same_owner(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.controller, &other.controller)
    }

    pub fn identity(&self) -> SessionsOwnerId {
        SessionsOwnerId(Rc::as_ptr(&self.controller) as usize)
    }

    pub fn downgrade(&self) -> WeakSessionsHandle {
        WeakSessionsHandle {
            controller: Rc::downgrade(&self.controller),
        }
    }

    pub fn read(&self) -> SessionsRead<'_> {
        SessionsRead::new(self.controller.borrow())
    }

    pub fn try_read(&self) -> Result<SessionsRead<'_>, std::cell::BorrowError> {
        self.controller.try_borrow().map(SessionsRead::new)
    }

    pub fn summary(&self, id: &SessionId, cx: &App) -> Option<SessionSummary> {
        let resource = self.controller.borrow().resource(id).cloned()?;
        Some(resource.read_with(cx, |resource, _| resource.summary().clone()))
    }

    pub fn open<C: AppContext>(
        &self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
        mount: SessionMount,
        window: &mut Window,
        cx: &mut C,
    ) {
        let id = summary.id.clone();
        match mount {
            SessionMount::Docked => {
                let mut controller = self.controller.borrow_mut();
                match initial {
                    Some(initial) => {
                        controller.open_retained_initialized(summary, Some(initial), window, cx);
                    }
                    None => {
                        controller.open_retained(summary, window, cx);
                    }
                }
                controller.focus_docked(&id);
            }
            SessionMount::Standalone => {
                if let Some(previous) = self.controller.borrow().focused().cloned()
                    && previous != id
                    && let Some(panel) = self.controller.borrow().panel(&previous).cloned()
                {
                    panel.update(cx, |panel, cx| panel.set_active(false, window, cx));
                }
                let mut controller = self.controller.borrow_mut();
                match initial {
                    Some(initial) => {
                        controller.open_or_focus_initialized(summary, Some(initial), window, cx);
                    }
                    None => {
                        controller.open_or_focus(summary, window, cx);
                    }
                }
            }
        }
    }

    /// Selected retained view access for the current in-crate dock adapter.
    pub fn panel(&self, id: &SessionId) -> Option<Entity<SessionPanel>> {
        self.controller.borrow().panel(id).cloned()
    }

    /// Re-localize every retained session panel in place. Entities, drafts and
    /// runtime ownership stay untouched; only resolved copy changes.
    pub fn set_locale(
        &self,
        locale: crate::domain::settings::locale::SupportedLocale,
        window: &mut Window,
        cx: &mut App,
    ) {
        let panels = {
            let mut controller = self.controller.borrow_mut();
            controller.set_locale(locale);
            controller.panels()
        };
        for panel in panels {
            panel.update(cx, |panel, cx| panel.set_locale(locale, window, cx));
        }
    }

    /// Bind actual typed feature intents. Closures hold weak ownership only,
    /// so a retained dock panel cannot keep an outgoing workspace alive.
    pub fn bind_panel_actions(&self, panel: &Entity<SessionPanel>, cx: &mut impl AppContext) {
        let submit_owner = Rc::downgrade(&self.controller);
        let submit: super::panel::SubmitSink = Rc::new(move |id, message, cx| {
            submit_owner.upgrade().is_some_and(|owner| {
                matches!(
                    owner.borrow_mut().submit_prompt(id, &message, cx),
                    Ok(_) | Err(CommandFeedback::Deferred)
                )
            })
        });
        let image_owner = Rc::downgrade(&self.controller);
        let images: super::panel::ImageSubmitSink = Rc::new(move |id, message, images, cx| {
            image_owner.upgrade().is_some_and(|owner| {
                matches!(
                    owner
                        .borrow_mut()
                        .submit_prompt_with_images(id, &message, images, cx),
                    Ok(_) | Err(CommandFeedback::Deferred)
                )
            })
        });
        let extension_owner = Rc::downgrade(&self.controller);
        let extension: super::panel::ExtensionSink = Rc::new(move |id, answer, cx| {
            extension_owner.upgrade().is_some_and(|owner| {
                owner
                    .borrow_mut()
                    .respond_to_extension(id, answer, cx)
                    .is_ok()
            })
        });
        let stop_owner = Rc::downgrade(&self.controller);
        let queue_owner = self.downgrade();
        let queue: super::panel::QueueSink = Rc::new(move |id, target, action, cx| {
            queue_owner
                .upgrade()
                .is_some_and(|owner| owner.queue_action(id, target, action, cx).is_ok())
        });
        let settings_owner = Rc::downgrade(&self.controller);
        let settings: super::panel::SettingsSink = Rc::new(move |id, intent, cx| {
            if let Some(owner) = settings_owner.upgrade() {
                owner.borrow_mut().settings_intent(id, intent, cx);
            }
        });
        let stop: super::panel::StopSink = Rc::new(move |id, cx| {
            let owner = stop_owner.clone();
            let id = id.clone();
            cx.defer(move |cx| {
                if let Some(owner) = owner.upgrade() {
                    let failure = owner.borrow_mut().stop_queue_work(&id, cx).err();
                    if let Some(error) = failure {
                        let panel = owner.borrow().panel(&id).cloned();
                        if let Some(panel) = panel {
                            panel.update(cx, |panel, cx| {
                                panel.show_command_failure(
                                    format!("Could not stop session: {error:?}; retry /abort"),
                                    cx,
                                );
                            });
                        }
                    }
                }
            });
        });
        let rename_owner = Rc::downgrade(&self.controller);
        let rename = Rc::new(move |id: &SessionId, name: String, cx: &mut App| {
            rename_owner.upgrade().is_some_and(|owner| {
                let saved = owner
                    .borrow()
                    .resource(id)
                    .is_some_and(|resource| resource.read(cx).summary().session_file.is_some());
                owner.borrow_mut().rename_session(id, name, saved).is_ok()
            })
        });
        panel.update(cx, |panel, cx| {
            panel.rename_sink = Some(rename);
            panel.completion_backend = {
                let controller = self.controller.borrow();
                controller
                    .typed_backend_handle()
                    .zip(controller.backend_key(&panel.session_id).ok())
            };
            panel.prune_permission_responses(cx);
            panel.sync_completion_runtime(cx);
            panel.set_submit_sink(submit);
            panel.set_image_submit_sink(images);
            panel.set_settings_sink(settings);
            panel.set_extension_sink(extension);
            panel.set_stop_sink(stop);
            panel.set_queue_sink(queue);
        });
    }
}
