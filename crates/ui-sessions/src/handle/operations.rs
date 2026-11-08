//! Typed feature mutations. Original controller receipts/captures remain owned there.
use std::time::Instant;

use gpui_kit::{AppContext, Window};
use octarium_domain::session::subagents::observation::{
    ObservationSteerRequest, ObservationTarget,
};

use super::{
    super::{
        controller::{
            CloseIntentKey, CommandFeedback, DrainResult, OpenResult, TypedCatalogOutcome,
        },
        resource::{CloseRequest, StopDirective},
    },
    SessionsHandle,
};
use crate::domain::{SessionId, SessionSummary};

impl SessionsHandle {
    /// Retain a panel without selecting its session or changing window focus.
    /// Use the caller's actual Window/App update boundary, as for `open`.
    /// Existing IDs retain their original resource, drafts and initial choices;
    /// `OpenResult::Focused` means already retained and performs no activation.
    pub fn open_retained<C: AppContext>(
        &self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
        window: &mut Window,
        cx: &mut C,
    ) -> Result<OpenResult, CommandFeedback> {
        let id = summary.id.clone();
        let (result, panel) = {
            let mut controller = self
                .controller
                .try_borrow_mut()
                .map_err(|_| CommandFeedback::Busy)?;
            let result = controller.open_retained_initialized(summary, initial, window, cx);
            (result, controller.panel(&id).cloned())
        };
        if result == OpenResult::Opened {
            self.bind_panel_actions(&panel.expect("new retained panel"), cx);
        }
        Ok(result)
    }

    /// Restore-only counterpart to `open_retained`. The optional logging scope
    /// is retained through deferred Backend admission, never used as authority.
    pub fn restore_retained<C: AppContext>(
        &self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
        scope: Option<octarium_logging::LogScope>,
        window: &mut Window,
        cx: &mut C,
    ) -> Result<OpenResult, CommandFeedback> {
        let id = summary.id.clone();
        let (result, panel) = {
            let mut controller = self
                .controller
                .try_borrow_mut()
                .map_err(|_| CommandFeedback::Busy)?;
            let result = controller.restore_retained(summary, initial, scope, window, cx);
            (result, controller.panel(&id).cloned())
        };
        if result == OpenResult::Opened {
            self.bind_panel_actions(&panel.expect("new retained panel"), cx);
        }
        Ok(result)
    }

    /// Seal logging membership after the actual restore queue is exhausted.
    /// Original admitted opens settle independently of Dock/history readiness.
    pub fn seal_restore_logging(&self) {
        if let Ok(mut controller) = self.controller.try_borrow_mut() {
            controller.seal_restore_logging();
        }
    }

    /// Dispatches through the composer's retained typed settings command owner.
    /// The resulting selection is adopted from service observations.
    pub fn settings_intent<C: AppContext>(
        &self,
        id: &SessionId,
        intent: octarium_api::commands::SettingsIntent,
        cx: &mut C,
    ) {
        self.controller.borrow_mut().settings_intent(id, intent, cx);
    }

    /// Admits a dormant display-title update through the retained service owner.
    /// Admission is separate from its terminal receipt and observed title.
    pub fn set_session_title(
        &self,
        id: &SessionId,
        name: Option<String>,
    ) -> Result<(), CommandFeedback> {
        self.controller.borrow_mut().set_session_title(id, name)
    }

    /// Admits post-open process attachment without a prompt or title change.
    /// The original receipt stays owned until settlement; generation and runtime
    /// state are adopted from service observations. Admission is not readiness.
    pub fn ensure_session_runtime(&self, id: &SessionId) -> Result<(), CommandFeedback> {
        self.controller
            .try_borrow_mut()
            .map_err(|_| CommandFeedback::Busy)?
            .ensure_session_runtime(id)
    }

    /// Last observed settings from a retained session, for a pre-session
    /// picker. Pi owns the model catalog, so this is empty until a session has
    /// observed one.
    pub fn known_settings<C: AppContext>(
        &self,
        cx: &C,
    ) -> Option<octarium_api::snapshots::SettingsSnapshot> {
        self.controller.borrow().known_settings(cx)
    }

    /// Seeds the retained panel's prompt draft with a pre-session submission
    /// and runs the normal composer path, so admission, queueing, refusal and
    /// draft restoration are exactly those of a typed message. Returns false
    /// when the panel is not mounted.
    pub fn submit_first_prompt<C: AppContext>(
        &self,
        id: &SessionId,
        text: String,
        images: Vec<octarium_domain::session::PromptImage>,
        window: &mut Window,
        cx: &mut C,
    ) -> bool {
        let Some(panel) = self.panel(id) else {
            return false;
        };
        panel.update(cx, |panel, cx| {
            panel.submit_initial_prompt(text, images, window, cx)
        });
        true
    }

    /// Submits composer text through the retained session's typed command path.
    pub fn submit_prompt<C: AppContext>(
        &self,
        id: &SessionId,
        text: &str,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        self.controller.borrow_mut().submit_prompt(id, text, cx)
    }

    pub(crate) fn queue_action<C: AppContext>(
        &self,
        id: &SessionId,
        target: super::super::controller::QueueTarget,
        action: super::super::controller::QueueAction,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        self.controller
            .borrow_mut()
            .queue_action(id, target, action, cx)
    }
    pub fn open_retained_initialized<C: AppContext>(
        &self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        self.controller
            .borrow_mut()
            .open_retained_initialized(summary, initial, window, cx)
    }

    /// Focuses an existing retained UI session and updates its active presentation.
    pub fn focus<C: AppContext>(&self, id: &SessionId, cx: &mut C) -> bool {
        self.controller.borrow_mut().focus(id, cx)
    }

    /// Record dock selection without changing any tab group's mount state.
    /// The dock's activation callbacks own visibility for each retained panel.
    pub fn focus_docked(&self, id: &SessionId) -> bool {
        self.controller.borrow_mut().focus_docked(id)
    }

    pub fn drain<C: AppContext>(&self, cx: &mut C) -> DrainResult {
        self.controller.borrow_mut().drain(cx)
    }
    /// Reconcile the original controller without panicking while another
    /// retained consumer holds an observation lease. Busy consumes no work.
    pub fn try_drain<C: AppContext>(&self, cx: &mut C) -> Result<DrainResult, CommandFeedback> {
        self.controller
            .try_borrow_mut()
            .map_err(|_| CommandFeedback::Busy)
            .map(|mut controller| controller.drain(cx))
    }
    pub fn suspend_backend_observations(&self) {
        self.controller.borrow_mut().suspend_backend_observations();
    }
    pub fn discover_typed_catalog(
        &self,
        generation: u64,
    ) -> Result<(), octarium_api::BackendError> {
        self.controller
            .borrow_mut()
            .discover_typed_catalog(generation)
    }
    pub fn poll_typed_catalog(&self) -> Option<TypedCatalogOutcome> {
        self.controller.borrow_mut().poll_typed_catalog()
    }
    pub fn request_close<C: AppContext>(
        &self,
        id: &SessionId,
        now: Instant,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        self.controller.borrow_mut().request_close(id, now, cx)
    }
    pub fn request_close_until<C: AppContext>(
        &self,
        id: &SessionId,
        now: Instant,
        deadline: Option<Instant>,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        self.controller
            .borrow_mut()
            .request_close_until(id, now, deadline, cx)
    }
    /// Native all-resource preflight never auto-commits an idle session. The
    /// original preparation must survive capture, cancellation and final commit.
    pub fn prepare_native_close<C: AppContext>(
        &self,
        id: &SessionId,
        now: Instant,
        deadline: Instant,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        self.controller
            .borrow_mut()
            .prepare_native_close(id, now, deadline, cx)
    }
    pub fn cancel_close<C: AppContext>(&self, id: &SessionId, cx: &mut C) -> bool {
        self.controller.borrow_mut().cancel_close(id, cx)
    }
    pub fn confirm_stop_and_close<C: AppContext>(
        &self,
        id: &SessionId,
        now: Instant,
        cx: &mut C,
    ) -> Result<StopDirective, CommandFeedback> {
        self.controller
            .borrow_mut()
            .confirm_stop_and_close(id, now, cx)
    }
    pub fn cancel_close_intent<C: AppContext>(&self, key: &CloseIntentKey, cx: &mut C) -> bool {
        self.controller
            .try_borrow_mut()
            .is_ok_and(|mut controller| controller.cancel_close_intent(key, cx))
    }
    pub fn withdraw_native_preparation<C: AppContext>(&self, id: &SessionId, cx: &mut C) -> bool {
        self.controller
            .borrow_mut()
            .withdraw_native_preparation(id, cx)
    }
    pub fn commit_close_intent<C: AppContext>(
        &self,
        key: &CloseIntentKey,
        now: Instant,
        cx: &mut C,
    ) -> Result<StopDirective, CommandFeedback> {
        self.controller
            .try_borrow_mut()
            .map_err(|_| CommandFeedback::Busy)?
            .commit_close_intent(key, now, cx)
    }
    pub fn commit_prepared_close<C: AppContext>(
        &self,
        key: &CloseIntentKey,
        token: &octarium_api::identity::PreparationToken,
        lease: &Option<octarium_api::identity::RuntimeLease>,
        now: Instant,
        cx: &mut C,
    ) -> Result<StopDirective, CommandFeedback> {
        self.controller
            .borrow_mut()
            .commit_prepared_close(key, token, lease, now, cx)
    }
    pub fn try_cancel_inspection(
        &self,
        id: &SessionId,
        request: &str,
    ) -> Result<(), CommandFeedback> {
        self.controller
            .try_borrow_mut()
            .map_err(|_| CommandFeedback::Busy)?
            .cancel_inspection(id, request);
        Ok(())
    }
    pub fn try_begin_child_steering(
        &self,
        id: &SessionId,
        target: ObservationTarget,
        text: String,
    ) -> Result<ObservationSteerRequest, CommandFeedback> {
        self.controller
            .try_borrow_mut()
            .map_err(|_| CommandFeedback::Busy)?
            .begin_child_steering(id, target, text)
    }
    pub fn try_refresh_child_control_receipt(
        &self,
        id: &SessionId,
        request: &ObservationSteerRequest,
    ) -> Result<(), CommandFeedback> {
        self.controller
            .try_borrow_mut()
            .map_err(|_| CommandFeedback::Busy)?
            .refresh_child_control_receipt(id, request)
    }
}
