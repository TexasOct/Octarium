//! A selected read lease preserves compound identity checks and Busy chronology.
//! The controller and its mutable implementation never escape the feature.
use super::super::controller::{
    CloseDecisionStatus, CloseIntentKey, CommandFeedback, InspectionDispatchState,
    SessionController,
};
use super::super::{panel::SessionPanel, resource::SessionResource};
use crate::domain::SessionId;
use gpui_kit::{AppContext, Entity};
use std::cell::Ref;

/// Retains the actual client resource while exposing immutable observations only.
#[derive(Clone)]
pub struct SessionObservation(Entity<SessionResource>);

/// Weak identity of the same retained resource, without extending its lifetime.
#[derive(Clone)]
pub struct WeakSessionObservation(gpui_kit::WeakEntity<SessionResource>);

impl WeakSessionObservation {
    pub fn upgrade(&self) -> Option<SessionObservation> {
        self.0.upgrade().map(SessionObservation)
    }
}

impl SessionObservation {
    pub fn downgrade(&self) -> WeakSessionObservation {
        WeakSessionObservation(self.0.downgrade())
    }
    /// Subscribe to changes on the retained resource. Only the consumer's state
    /// and context reach the callback; the producer entity remains private.
    pub fn observe<T: 'static>(
        &self,
        cx: &mut gpui_kit::Context<T>,
        callback: impl Fn(&mut T, &mut gpui_kit::Context<T>) + 'static,
    ) -> gpui_kit::Subscription {
        cx.observe(&self.0, move |consumer, _, cx| callback(consumer, cx))
    }

    pub fn entity_id(&self) -> gpui_kit::EntityId {
        self.0.entity_id()
    }

    pub fn read_with<C: AppContext, R>(
        &self,
        cx: &C,
        observe: impl FnOnce(&SessionResource, &gpui_kit::App) -> R,
    ) -> R {
        self.0.read_with(cx, observe)
    }
}

pub struct SessionsRead<'a> {
    controller: Ref<'a, SessionController>,
}

impl<'a> SessionsRead<'a> {
    pub fn readiness_diagnostic<C: AppContext>(&self, cx: &C) -> String {
        self.controller.readiness_diagnostic(cx)
    }

    pub(super) fn new(controller: Ref<'a, SessionController>) -> Self {
        Self { controller }
    }

    pub fn resource(&self, id: &SessionId) -> Option<SessionObservation> {
        self.controller
            .resource(id)
            .cloned()
            .map(SessionObservation)
    }

    /// Observe the retained resource without exposing its mutable entity handle.
    /// The controller read lease remains held throughout the observation, so
    /// compound identity checks cannot race a controller mutation.
    pub fn observe_resource<C: AppContext, R>(
        &self,
        id: &SessionId,
        cx: &C,
        observe: impl FnOnce(&SessionResource) -> R,
    ) -> Option<R> {
        self.controller
            .resource(id)
            .map(|resource| resource.read_with(cx, |resource, _| observe(resource)))
    }
    pub fn panel(&self, id: &SessionId) -> Option<&Entity<SessionPanel>> {
        self.controller.panel(id)
    }
    /// The owner's selected session, borrowed under this same read lease.
    pub fn focused(&self) -> Option<&SessionId> {
        self.controller.focused()
    }
    /// Last observed command feedback, borrowed from this retained read lease.
    pub fn feedback(&self, id: &SessionId) -> Option<&CommandFeedback> {
        self.controller.feedback(id)
    }
    pub fn open_ids(&self) -> Vec<SessionId> {
        self.controller.open_ids()
    }
    pub fn is_open(&self, id: &SessionId) -> bool {
        self.controller.is_open(id)
    }
    pub fn typed_client_scope(
        &self,
    ) -> Option<(&minipi_api::WorkspaceKey, &minipi_api::ServiceId)> {
        self.controller.typed_client_scope()
    }
    pub fn typed_backend_handle(&self) -> Option<minipi_api::BackendHandle> {
        self.controller.typed_backend_handle()
    }
    pub fn initial_sessions_ready(&self) -> bool {
        self.controller.initial_sessions_ready()
    }
    pub fn opening_binding<C: AppContext>(
        &self,
        id: &SessionId,
        cx: &C,
    ) -> Option<(u64, Option<minipi_api::identity::RuntimeLease>)> {
        self.controller.opening_binding(id, cx)
    }
    pub fn opening_binding_observed<C: AppContext>(&self, id: &SessionId, cx: &C) -> bool {
        self.controller.opening_binding_observed(id, cx)
    }
    pub fn observation_history_loading(&self, id: &SessionId) -> bool {
        self.controller.observation_history_loading(id)
    }
    pub fn backend_close_key(&self, id: &SessionId) -> Option<CloseIntentKey> {
        self.controller.backend_close_key(id)
    }
    pub fn backend_close_status(&self, key: &CloseIntentKey) -> Option<CloseDecisionStatus> {
        self.controller.backend_close_status(key)
    }
    pub fn backend_close_completed(&self, key: &CloseIntentKey) -> bool {
        self.controller.backend_close_completed(key)
    }
    pub fn backend_close_awaits_decision(&self, id: &SessionId) -> bool {
        self.controller.backend_close_awaits_decision(id)
    }
    pub fn child_control_available(&self, id: &SessionId) -> bool {
        self.controller.child_control_available(id)
    }
    pub fn child_control_dispatch(
        &self,
        id: &SessionId,
        request: &str,
    ) -> Option<&InspectionDispatchState> {
        self.controller.child_control_dispatch(id, request)
    }
    pub fn inspection_dispatch(
        &self,
        id: &SessionId,
        request: &str,
    ) -> Option<&InspectionDispatchState> {
        self.controller.inspection_dispatch(id, request)
    }
}

#[cfg(test)]
mod notification_tests {
    use super::*;

    #[derive(Default)]
    struct Consumer {
        syncs: usize,
        draft: String,
    }

    #[gpui_kit::test]
    fn weak_observation_tracks_actual_resource_owner_lifetime(cx: &mut gpui_kit::TestAppContext) {
        let owner = cx.new(|_| {
            SessionResource::new(crate::test_support::pi::session_summary("weak-observed"))
        });
        let observation = SessionObservation(owner.clone());
        let original = observation.entity_id();
        let weak = observation.downgrade();
        drop(observation);
        cx.run_until_parked();
        let retained = weak
            .upgrade()
            .expect("actual resource owner still retains entity");
        assert_eq!(retained.entity_id(), original);
        retained.read_with(cx, |resource, _| {
            assert_eq!(resource.summary().id, SessionId::new("weak-observed"));
            assert!(matches!(
                resource.close_phase(),
                super::super::super::resource::ClosePhase::Open
            ));
        });
        drop(retained);
        drop(owner);
        cx.run_until_parked();
        assert!(
            weak.upgrade().is_none(),
            "last actual strong entity released after GPUI settlement"
        );
    }

    #[gpui_kit::test]
    fn retained_observation_notifications_sync_only_live_consumer_subscription(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let resource =
            cx.new(|_| SessionResource::new(crate::test_support::pi::session_summary("observed")));
        let observation = SessionObservation(resource.clone());
        let original = observation.entity_id();
        let consumer = cx.new(|_| Consumer::default());
        let read = observation.clone();
        let subscription = consumer.update(cx, |_, cx| {
            observation.observe(cx, move |consumer: &mut Consumer, cx| {
                consumer.syncs += 1;
                consumer.draft = read.read_with(cx, |resource, _| resource.drafts().prompt.clone());
                cx.notify();
            })
        });
        cx.run_until_parked();
        resource.update(cx, |resource, cx| {
            resource.drafts_mut().prompt = "original notify".into();
            cx.notify();
        });
        cx.run_until_parked();
        consumer.read_with(cx, |consumer, _| {
            assert_eq!(consumer.syncs, 1);
            assert_eq!(consumer.draft, "original notify");
        });
        drop(subscription);
        resource.update(cx, |resource, cx| {
            resource.drafts_mut().prompt = "after disposal".into();
            cx.notify();
        });
        cx.run_until_parked();
        consumer.read_with(cx, |consumer, _| {
            assert_eq!(consumer.syncs, 1);
            assert_eq!(consumer.draft, "original notify");
        });
        assert_eq!(observation.entity_id(), original);
        assert_eq!(resource.entity_id(), original);
        assert_eq!(
            observation.read_with(cx, |r, _| r.drafts().prompt.clone()),
            "after disposal"
        );
    }
}
