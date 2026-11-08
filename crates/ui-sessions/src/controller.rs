//! Retained Sessions presentation and typed Backend requests/receipts.
//! Backend owns execution, history, reducers, leases, deadlines and release.
//! This controller retains GPUI entities, client drafts and bounded observation
//! intake; dropping a view or an observation cannot release backend execution.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui_kit::{AppContext, Entity, Window};

use crate::{
    domain::{SessionId, SessionSummary},
    panel::SessionPanel,
    resource::{ClosePhase, CloseRequest, ComposerMode, SessionResource, StopDirective},
};

const EVENT_BUDGET: Duration = Duration::from_millis(4);
const EVENT_QUOTA: usize = 64;
// Bound UI receipt/cancellation intake independently of observation traffic.
const LIFECYCLE_QUOTA: usize = 2;
// Existing close intent deadline; Backend still owns actual stop execution.
const STOP_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandFeedback {
    NotOpen,
    NotRunning,
    Starting,
    Deferred,
    Stopping,
    Busy,
    Backpressure,
    Disconnected,
    InvalidCommand,
    ExpiredExtension,
    NoExtensionRequest,
    StartFailed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenResult {
    Opened,
    Focused,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrainResult {
    pub processed: usize,
    pub deferred: usize,
    pub poll_scheduled: bool,
    pub needs_frame: bool,
    /// Earliest recovery retry. Hosts may coalesce this with their regular tick.
    pub next_retry: Option<Instant>,
}

struct OwnedSession {
    resource: Entity<SessionResource>,
    panel: Entity<SessionPanel>,
    feedback: Option<CommandFeedback>,
    open_token: u64,
    initial_state: Option<octarium_api::commands::SessionInitialState>,
    // Capture once: presentation adoption or catalog refresh cannot change retry intent.
    opening_source: Result<octarium_api::commands::SessionOpenSource, octarium_api::BackendError>,
    opening_workspace_root: std::path::PathBuf,
    history_loading: bool,
    history_loaded: bool,
    open_log_scope: Option<octarium_logging::LogScope>,
}

pub(crate) struct SessionController {
    inspections: HashMap<(SessionId, String), inspection::PendingInspection>,
    typed_client: Option<typed_client::TypedSessionClient>,
    backend_authority: Option<authority::BackendAuthority>,
    draft_persistence: Option<drafts::DraftPersistence>,
    sessions: HashMap<SessionId, OwnedSession>,
    focused: Option<SessionId>,
    locale: crate::domain::settings::locale::SupportedLocale,
    next_load_token: u64,
    restore_batch: Option<restoration::RestoreBatch>,
    #[cfg(test)]
    performance: ControllerPerformance,
}

#[cfg(test)]
#[derive(Default)]
struct ControllerPerformance {
    batches: Vec<(usize, Duration)>,
    peak_queue: usize,
}

mod authority;
pub use authority::{CloseDecisionStatus, CloseIntentKey};
mod commands;
mod drafts;
mod inspection;
pub use inspection::{InspectionDispatchState, SubagentInspectionSink};
mod lifecycle;
mod opening;
mod projection;
mod queue;
mod restoration;
pub(crate) use queue::{QueueAction, QueueCard, QueueTarget};
mod runtime;
mod settings;
pub(crate) mod typed_client;
pub use typed_client::TypedCatalogOutcome;

impl SessionController {
    /// Bind real authority before retaining any presentation entities.
    pub(crate) fn from_backend(
        backend: octarium_api::BackendHandle,
        workspace: octarium_api::WorkspaceKey,
        wake: Option<octarium_api::Wake>,
    ) -> Result<Self, octarium_api::BackendError> {
        let mut controller = Self {
            inspections: HashMap::new(),
            typed_client: None,
            backend_authority: None,
            draft_persistence: None,
            sessions: HashMap::new(),
            focused: None,
            locale: Default::default(),
            next_load_token: 0,
            restore_batch: None,
            #[cfg(test)]
            performance: ControllerPerformance::default(),
        };
        controller.bind_backend_authority(backend, workspace, wake)?;
        Ok(controller)
    }

    pub(crate) fn from_backend_with_drafts(
        backend: octarium_api::BackendHandle,
        workspace: octarium_api::WorkspaceKey,
        wake: Option<octarium_api::Wake>,
        drafts: std::sync::Arc<dyn octarium_api::SessionDraftPersistence>,
    ) -> Result<Self, octarium_api::BackendError> {
        let mut controller = Self::from_backend(backend, workspace, wake.clone())?;
        controller.draft_persistence = Some(drafts::DraftPersistence::new(drafts, wake));
        Ok(controller)
    }

    pub(crate) fn typed_client_scope(
        &self,
    ) -> Option<(&octarium_api::WorkspaceKey, &octarium_api::ServiceId)> {
        self.typed_client
            .as_ref()
            .map(|client| (client.workspace(), client.service()))
    }
    pub(crate) fn typed_backend_handle(&self) -> Option<octarium_api::BackendHandle> {
        self.typed_client.as_ref().map(|client| client.backend())
    }
    pub(crate) fn initial_sessions_ready(&self) -> bool {
        self.sessions
            .values()
            .all(|owned| owned.history_loaded && !owned.history_loading)
    }
    pub(crate) fn opening_binding<C: AppContext>(
        &self,
        id: &SessionId,
        cx: &C,
    ) -> Option<(u64, Option<octarium_api::identity::RuntimeLease>)> {
        self.resource(id)?.read_with(cx, |resource, _| {
            resource.typed_observation().and_then(|observation| {
                observation
                    .opening_incarnation
                    .map(|incarnation| (incarnation, observation.lease.clone()))
            })
        })
    }
    pub(crate) fn readiness_diagnostic<C: AppContext>(&self, cx: &C) -> String {
        format!(
            "{:?}",
            self.sessions
                .iter()
                .map(|(id, owned)| (
                    id,
                    owned.history_loaded,
                    owned.history_loading,
                    &owned.feedback,
                    owned
                        .resource
                        .read_with(cx, |resource, _| resource.typed_observation().map(
                            |observation| {
                                (
                                    observation.lease.clone(),
                                    observation.opening_incarnation,
                                    observation.initial_ready,
                                )
                            }
                        ))
                ))
                .collect::<Vec<_>>()
        )
    }
    pub(crate) fn opening_binding_observed<C: AppContext>(&self, id: &SessionId, cx: &C) -> bool {
        self.resource(id).is_some_and(|resource| {
            resource.read_with(cx, |resource, _| resource.typed_observation().is_some())
        })
    }
    pub(crate) fn suspend_backend_observations(&mut self) {
        if let Some(client) = self.typed_client.as_mut() {
            client.refresh_observations();
        }
    }
    pub(crate) fn discover_typed_catalog(
        &mut self,
        generation: u64,
    ) -> Result<(), octarium_api::BackendError> {
        self.typed_client
            .as_mut()
            .ok_or_else(|| {
                octarium_api::BackendError::new(
                    octarium_api::ErrorCode::NotFound,
                    "no typed catalog binding",
                )
            })?
            .start_catalog(generation)
    }
    pub(crate) fn poll_typed_catalog(&mut self) -> Option<TypedCatalogOutcome> {
        self.typed_client.as_mut()?.take_catalog()
    }
    pub(crate) fn focused(&self) -> Option<&SessionId> {
        self.focused.as_ref()
    }
    pub(crate) fn resource(&self, id: &SessionId) -> Option<&Entity<SessionResource>> {
        self.sessions.get(id).map(|owned| &owned.resource)
    }
    /// Last observed settings from a retained session. Pi owns the model
    /// catalog, so a fresh client without sessions has none; the focused
    /// session wins over any resident fallback.
    pub(crate) fn known_settings<C: AppContext>(
        &self,
        cx: &C,
    ) -> Option<octarium_api::snapshots::SettingsSnapshot> {
        let mut fallback = None;
        for (id, owned) in &self.sessions {
            let Some(settings) = owned
                .resource
                .read_with(cx, |resource, _| resource.settings().cloned())
            else {
                continue;
            };
            if settings.models.is_empty() {
                continue;
            }
            if self.focused.as_ref() == Some(id) {
                return Some(settings);
            }
            if fallback.is_none() {
                fallback = Some(settings);
            }
        }
        fallback
    }
    pub(crate) fn panel(&self, id: &SessionId) -> Option<&Entity<SessionPanel>> {
        self.sessions.get(id).map(|owned| &owned.panel)
    }
    pub(crate) fn set_locale(&mut self, locale: crate::domain::settings::locale::SupportedLocale) {
        self.locale = locale;
    }

    /// Retained panels in stable open order, cloned so a caller can re-localize
    /// them after dropping this controller borrow.
    pub(crate) fn panels(&self) -> Vec<Entity<SessionPanel>> {
        let mut ids = self.open_ids();
        ids.sort_by(|left, right| left.0.cmp(&right.0));
        ids.iter()
            .filter_map(|id| self.panel(id).cloned())
            .collect()
    }
    pub(crate) fn feedback(&self, id: &SessionId) -> Option<&CommandFeedback> {
        self.sessions.get(id)?.feedback.as_ref()
    }
    pub(crate) fn is_open(&self, id: &SessionId) -> bool {
        self.sessions.contains_key(id)
    }
    #[cfg(test)]
    pub(crate) fn open_count(&self) -> usize {
        self.sessions.len()
    }
    pub(crate) fn open_ids(&self) -> Vec<SessionId> {
        self.sessions.keys().cloned().collect()
    }
    pub(crate) fn open_or_focus<C: AppContext>(
        &mut self,
        summary: SessionSummary,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        self.open_or_focus_initialized(summary, None, window, cx)
    }
    pub(crate) fn open_or_focus_initialized<C: AppContext>(
        &mut self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        let id = summary.id.clone();
        let result = self.open_retained_initialized(summary, initial, window, cx);
        self.focus(&id, cx);
        result
    }
    pub(crate) fn focus_docked(&mut self, id: &SessionId) -> bool {
        if !self.sessions.contains_key(id) {
            return false;
        }
        self.focused = Some(id.clone());
        true
    }
    pub(crate) fn observation_history_loading(&self, id: &SessionId) -> bool {
        self.sessions
            .get(id)
            .is_some_and(|owned| owned.history_loading)
    }
    pub(crate) fn focus<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) -> bool {
        if !self.sessions.contains_key(id) {
            return false;
        }
        if self.focused.as_ref() != Some(id)
            && let Some(previous) = self.focused.clone().and_then(|previous| {
                self.sessions
                    .get(&previous)
                    .map(|owned| owned.resource.clone())
            })
        {
            previous.update(cx, |resource, cx| {
                resource.set_active(false);
                cx.notify();
            });
        }
        self.focused = Some(id.clone());
        if let Some(resource) = self.sessions.get(id).map(|owned| owned.resource.clone()) {
            resource.update(cx, |resource, cx| {
                resource.set_active(true);
                cx.notify();
            });
        }
        true
    }
}

#[cfg(test)]
mod tests;
