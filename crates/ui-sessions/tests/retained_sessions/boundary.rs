//! Actual mounted consumer reads during notification and painting.
use gpui_kit::{AppContext, Context, IntoElement, ParentElement, Render, Subscription, Window};
use octarium_ui_sessions::{SessionObservation, WeakSessionsHandle};

use super::*;

const DRAFT: &str = "  exact 中文 🦀\n\t";

struct Consumer {
    owner: WeakSessionsHandle,
    id: octarium_domain::SessionId,
    observation: SessionObservation,
    panel: Entity<SessionPanel>,
    notifications: usize,
    ready_paints: usize,
    subscription: Option<Subscription>,
}

impl Consumer {
    fn read_original(&self, cx: &gpui_kit::App) -> bool {
        let owner = self.owner.upgrade().unwrap();
        let read = owner.read();
        assert_eq!(
            read.resource(&self.id).unwrap().entity_id(),
            self.observation.entity_id()
        );
        assert_eq!(
            self.observation
                .read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            DRAFT
        );
        read.initial_sessions_ready()
    }
}

impl Render for Consumer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.read_original(cx) {
            self.ready_paints += 1;
        }
        gpui_kit::div().child(self.panel.clone())
    }
}

#[gpui_kit::test]
fn actual_outer_window_update_releases_drain_before_notifications_and_paint(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
    let mut fixture = Fixture::new();
    let handle =
        SessionsHandle::from_backend(fixture.backend.handle(), fixture.workspace.clone(), None)
            .unwrap();
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let owner = handle.clone();
    let summary = fixture.summary();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        owner.open(summary.clone(), None, SessionMount::Standalone, window, cx);
        owner
            .set_draft(
                &summary.id,
                octarium_domain::session::DraftMode::Prompt,
                DRAFT.into(),
                cx,
            )
            .unwrap();
        let panel = owner.panel(&summary.id).unwrap();
        let observation = owner.read().resource(&summary.id).unwrap();
        let consumer = cx.new(|cx| {
            let subscription = observation.observe(cx, |consumer: &mut Consumer, cx| {
                consumer.read_original(cx);
                consumer.notifications += 1;
                cx.notify();
            });
            Consumer {
                owner: owner.downgrade(),
                id: summary.id,
                observation,
                panel,
                notifications: 0,
                ready_paints: 0,
                subscription: Some(subscription),
            }
        });
        *capture.borrow_mut() = Some(consumer.clone());
        Root::new(consumer, window, cx)
    });
    let consumer = captured.borrow_mut().take().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        fixture.worker.pump();
        // The real public outer update owns effects until drain's RefMut ends.
        cx.update(|_, app| handle.drain(app));
        cx.run_until_parked();
        cx.update(|window, app| window.render_frame(app));
        if consumer.read_with(cx, |consumer, _| {
            consumer.notifications > 0 && consumer.ready_paints > 0
        }) {
            break;
        }
        assert!(Instant::now() < deadline, "mounted readiness deadline");
        std::thread::yield_now();
    }
    consumer.read_with(cx, |consumer, app| {
        assert!(consumer.read_original(app));
        assert!(consumer.subscription.is_some());
    });
    assert_eq!(fixture.starts(), 0);
    assert!(fixture.commands_empty());
}
