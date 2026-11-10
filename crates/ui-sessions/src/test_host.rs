//! Arena-backed `SessionHost` for tests.
//!
//! Handles are `Copy` indices, so a test's handle passing has the same shape as an
//! `Entity` move in production: a register copy, no `Rc` count, no allocation. The
//! arena is thread-local, which gives nextest's per-process model a fresh state per
//! test for free.

use std::cell::{Cell, RefCell};

use octarium_domain::settings::locale::SupportedLocale;

use crate::{
    host::{QueueCard, SessionHost, SessionPanelPort, SessionResourceHandle},
    resource::SessionResource,
};

/// What one test panel received.
#[derive(Default, Clone, Debug)]
pub(crate) struct PanelRecord {
    pub(crate) failures: Vec<String>,
    pub(crate) prepared: usize,
    pub(crate) cards: Vec<Vec<QueueCard>>,
    pub(crate) locales: Vec<SupportedLocale>,
    pub(crate) finished: usize,
}

#[derive(Default)]
struct Arena {
    resources: RefCell<Vec<SessionResource>>,
    panels: RefCell<Vec<PanelRecord>>,
    notifies: Cell<usize>,
}

thread_local! {
    static ARENA: Arena = Arena::default();
}

/// Resets the arena between tests (a test may drive several probes).
pub(crate) fn reset() {
    ARENA.with(|arena| {
        arena.resources.borrow_mut().clear();
        arena.panels.borrow_mut().clear();
        arena.notifies.set(0);
    });
}

/// Frames requested so far.
pub(crate) fn notify_count() -> usize {
    ARENA.with(|arena| arena.notifies.get())
}

/// The panel created most recently, if any.
pub(crate) fn last_panel() -> Option<PanelRecord> {
    ARENA.with(|arena| arena.panels.borrow().last().cloned())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TestResource(usize);

impl TestResource {
    /// Arena index, for tests that need to reach the same slot directly.
    pub(crate) fn index(self) -> usize {
        self.0
    }
}

impl SessionResourceHandle for TestResource {
    fn read<R>(&self, f: impl FnOnce(&SessionResource) -> R) -> R {
        ARENA.with(|arena| f(&arena.resources.borrow()[self.0]))
    }
    fn update<R>(&self, f: impl FnOnce(&mut SessionResource) -> R) -> R {
        ARENA.with(|arena| f(&mut arena.resources.borrow_mut()[self.0]))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TestPanel(usize);

impl SessionPanelPort for TestPanel {
    fn show_command_failure(&self, detail: &str) {
        ARENA.with(|arena| {
            arena.panels.borrow_mut()[self.0]
                .failures
                .push(detail.to_owned());
        });
    }
    fn prepare_queue_restoration(&self) {
        ARENA.with(|arena| arena.panels.borrow_mut()[self.0].prepared += 1);
    }
    fn set_queue_cards(&self, cards: Vec<QueueCard>, _busy: bool) {
        ARENA.with(|arena| arena.panels.borrow_mut()[self.0].cards.push(cards));
    }
    fn set_locale(&self, locale: SupportedLocale) {
        ARENA.with(|arena| arena.panels.borrow_mut()[self.0].locales.push(locale));
    }
    fn finish_queue_action(&self) {
        ARENA.with(|arena| arena.panels.borrow_mut()[self.0].finished += 1);
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TestHost;

impl TestHost {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl SessionHost for TestHost {
    type Resource = TestResource;
    type Panel = TestPanel;

    fn notify(&self) {
        ARENA.with(|arena| arena.notifies.set(arena.notifies.get() + 1));
    }

    fn create_resource(&self, init: impl FnOnce(&mut SessionResource)) -> Self::Resource {
        // Build outside the arena borrow: the initializer may notify or reach other
        // slots, exactly like the renderer's host does.
        let mut fresh = SessionResource::new(crate::test_host::placeholder_summary());
        init(&mut fresh);
        let index = ARENA.with(|arena| {
            let mut resources = arena.resources.borrow_mut();
            resources.push(fresh);
            resources.len() - 1
        });
        TestResource(index)
    }

    fn create_panel(&self, init: impl FnOnce(&mut Self::Panel)) -> Self::Panel {
        let index = ARENA.with(|arena| {
            let mut panels = arena.panels.borrow_mut();
            panels.push(PanelRecord::default());
            panels.len() - 1
        });
        let mut handle = TestPanel(index);
        init(&mut handle);
        handle
    }
}

/// Minimal session summary for hosts that create a resource before a real open.
pub(crate) fn placeholder_summary() -> octarium_domain::SessionSummary {
    octarium_domain::SessionSummary {
        id: octarium_domain::SessionId::new("test-host"),
        session_file: None,
        workspace_root: std::path::PathBuf::from("/tmp/test-host"),
        name: Some("Test host".into()),
        name_display: None,
        first_message: None,
        last_activity: 0,
        runtime_state: octarium_domain::RuntimeState::Idle,
        unread_activity: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_are_copy_and_deliver_panel_commands() {
        reset();
        let host = TestHost::new();
        let resource = host.create_resource(|resource| resource.draft_loading = true);
        let panel = host.create_panel(|panel| panel.set_locale(SupportedLocale::EnUs));

        let copy = resource;
        assert!(copy.read(|resource| resource.draft_loading));
        resource.update(|resource| resource.draft_loading = false);
        assert!(!copy.read(|resource| resource.draft_loading));

        panel.show_command_failure("busy");
        panel.prepare_queue_restoration();
        panel.set_queue_cards(Vec::new(), true);
        panel.finish_queue_action();

        let record = last_panel().expect("panel created");
        assert_eq!(record.failures, vec!["busy".to_owned()]);
        assert_eq!(record.prepared, 1);
        assert_eq!(record.cards.len(), 1);
        assert_eq!(record.finished, 1);
        assert_eq!(record.locales, vec![SupportedLocale::EnUs]);
    }

    #[test]
    fn notify_is_forwarded_once_per_call() {
        reset();
        let host = TestHost::new();
        host.notify();
        host.notify();
        assert_eq!(notify_count(), 2);
    }

    #[test]
    fn resource_slots_stay_isolated() {
        reset();
        let host = TestHost::new();
        let first = host.create_resource(|_| {});
        let second = host.create_resource(|resource| resource.draft_loading = true);
        assert_ne!(first.index(), second.index());
        assert!(!first.read(|resource| resource.draft_loading));
        assert!(second.read(|resource| resource.draft_loading));
    }
}
