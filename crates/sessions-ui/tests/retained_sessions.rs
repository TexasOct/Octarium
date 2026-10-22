//! Supplemental normal-library composition; legacy library targets remain required.
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext};
use minipi_domain::session::subagents::SubagentInspectionTarget;
use minipi_sessions_ui::{CommandFeedback, SessionMount, SessionPanel, SessionsHandle};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

mod retained_sessions {
    mod owner;
    pub use owner::Fixture;
}
use retained_sessions::Fixture;

#[path = "retained_sessions/boundary.rs"]
mod drain_boundary;

#[path = "retained_sessions/open.rs"]
mod retained_open;

#[gpui_kit::test]
fn public_feature_retains_original_entities_read_borrows_and_weak_lifetime(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui::theme::register_themes(cx);
        minipi_ui::components::selection::register(cx);
    });
    let mut owner = Fixture::new();
    let handle =
        SessionsHandle::from_backend(owner.backend.handle(), owner.workspace.clone(), None)
            .unwrap();
    let retained = Rc::new(RefCell::new(None::<(SessionsHandle, Entity<SessionPanel>)>));
    let captured = retained.clone();
    let original = handle.clone();
    let summary = owner.summary();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        original.open(summary.clone(), None, SessionMount::Standalone, window, cx);
        let panel = original.panel(&summary.id).unwrap();
        original.bind_panel_actions(&panel, cx);
        *captured.borrow_mut() = Some((original, panel.clone()));
        Root::new(panel, window, cx)
    });
    let (same, panel) = retained.borrow_mut().take().unwrap();
    assert!(handle.same_owner(&same));
    assert!(handle.identity() == same.identity());
    let id = owner.session.clone();
    let resource = handle.read().resource(&id).unwrap().clone();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        owner.worker.pump();
        handle.drain(cx);
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        if handle.read().initial_sessions_ready() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "real opening observation deadline"
        );
        std::thread::yield_now();
    }
    assert!(resource.read_with(cx, |resource, _| resource.conversation().is_some()));
    assert_eq!(owner.starts(), 0);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
    let draft = "  exact 中文 🦀\n\t";
    handle
        .set_draft(
            &id,
            minipi_domain::session::DraftMode::Prompt,
            draft.into(),
            cx,
        )
        .unwrap();
    let read = handle.read();
    assert_eq!(
        handle.set_draft(
            &id,
            minipi_domain::session::DraftMode::Prompt,
            "blocked".into(),
            cx
        ),
        Err(CommandFeedback::Busy)
    );
    assert_eq!(
        read.resource(&id).unwrap().entity_id(),
        resource.entity_id()
    );
    assert_eq!(read.panel(&id).unwrap().entity_id(), panel.entity_id());
    // A selected read is the original actual Ref, so mutation still refuses Busy.
    assert_eq!(
        same.try_cancel_inspection(&id, "absent"),
        Err(CommandFeedback::Busy)
    );
    drop(read);
    assert_eq!(same.try_cancel_inspection(&id, "absent"), Ok(()));
    let sink = same.downgrade().inspection_sink();
    assert_eq!(
        cx.update(|_, cx| sink(
            &id,
            &SubagentInspectionTarget::Legacy {
                async_id: "run".into(),
                child_id: None
            },
            100,
            cx
        )),
        Err(CommandFeedback::NotRunning)
    );
    assert_eq!(cx.read(|cx| handle.summary(&id, cx).unwrap().id), id);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        draft
    );
    assert_eq!(handle.panel(&id).unwrap().entity_id(), panel.entity_id());
    let weak = same.downgrade();
    drop(same);
    assert!(weak.upgrade().is_some());
    drop(handle);
    assert!(
        weak.upgrade().is_none(),
        "retained painted panel cannot retain controller"
    );
    assert_eq!(
        cx.update(|_, cx| sink(
            &id,
            &SubagentInspectionTarget::Legacy {
                async_id: "run".into(),
                child_id: None
            },
            100,
            cx
        )),
        Err(CommandFeedback::NotOpen)
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        draft
    );
    assert_eq!(owner.starts(), 0);
    assert!(owner.commands_empty());
}
