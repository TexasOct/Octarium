//! Persist admission and its eventual native locator, not each stream update.
use super::*;

impl<R: Send + 'static, T: octarium_ui_terminal::runtime::TerminalRuntime> AppView<R, T> {
    fn scoped_session_observation(
        &self,
        scope: &std::rc::Rc<()>,
        id: &octarium_domain::SessionId,
        cx: &gpui_kit::App,
    ) -> Option<octarium_ui_sessions::SessionObservation> {
        let features = if self
            .selected_scope
            .as_ref()
            .is_some_and(|current| std::rc::Rc::ptr_eq(current, scope))
        {
            self.selected.as_ref()?
        } else {
            &self
                .residents
                .values()
                .find(|resident| std::rc::Rc::ptr_eq(&resident.scope, scope))?
                .features
        };
        let key = octarium_ui_sessions::session_key(features.dock.registry().scope(), id).ok()?;
        let registration = features.registrations.get(&key)?;
        if !features.dock.is_mounted(registration, cx) {
            return None;
        }
        features.sessions.read().resource(id)
    }

    pub(super) fn capture_admitted_session(
        &mut self,
        scope: &std::rc::Rc<()>,
        id: &octarium_domain::SessionId,
        cx: &mut Context<Self>,
    ) {
        let Some(persist) = self.persist_session_scope else {
            return;
        };
        persist(self, scope, cx);
        self.observe_session_locator(scope, id, cx);
    }

    pub(super) fn observe_session_locator(
        &mut self,
        scope: &std::rc::Rc<()>,
        id: &octarium_domain::SessionId,
        cx: &mut Context<Self>,
    ) {
        if self.persist_session_scope.is_none() {
            return;
        }
        let Some(observation) = self.scoped_session_observation(scope, id, cx) else {
            return;
        };
        let entity = observation.entity_id();
        if self.session_capture_observers.contains_key(&entity) {
            return;
        }
        let previous = std::rc::Rc::new(std::cell::RefCell::new(
            observation.read_with(cx, |resource, _| resource.summary().session_file.clone()),
        ));
        let weak = observation.downgrade();
        let scope = scope.clone();
        let id = id.clone();
        let subscription = observation.observe(cx, move |_root, cx| {
            let Some(observation) = weak.upgrade() else {
                return;
            };
            let current =
                observation.read_with(cx, |resource, _| resource.summary().session_file.clone());
            if *previous.borrow() == current {
                return;
            }
            *previous.borrow_mut() = current;
            // Resource notification can occur while its controller is reducing
            // a typed snapshot. Capture fresh state after that borrow ends.
            let scope = scope.clone();
            let id = id.clone();
            let root = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = root.update(cx, |root, cx| {
                    if root
                        .scoped_session_observation(&scope, &id, cx)
                        .is_some_and(|current| current.entity_id() == entity)
                        && let Some(persist) = root.persist_session_scope
                    {
                        persist(root, &scope, cx);
                    }
                });
            });
        });
        self.session_capture_observers
            .insert(entity, (observation.downgrade(), subscription));
    }
}
