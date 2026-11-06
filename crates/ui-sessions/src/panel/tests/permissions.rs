//! Painted permission controls consume real typed observations and retain the
//! original public command completion; the controlled peer is not an ACP run.
use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, component::Root,
    test::TestWindowExt as _,
};
use octarium_agent_protocol::{AgentEnvelope, AgentEvent, AgentObservation};
use octarium_api::{
    Backend as _, Command, CommandResult, ErrorCode,
    identity::{ResourceKey, RuntimeLease},
};
use octarium_domain::session::permission::{
    PermissionDecision, PermissionOption, PermissionOptionKind, PermissionRequest,
};
use octarium_test_support::backend::ControlledBackend;

use super::{
    SessionPanel, SessionResource, activate, focus_composer, paint, summary, visible_draft,
};

type Source = octarium_sessions::SessionResource;
fn event(source: &mut Source, kind: AgentEvent) {
    source.route_runtime_event(AgentEnvelope {
        session_id: source.summary().id.clone(),
        generation: 7,
        observation: AgentObservation::synthetic(),
        kind,
    });
}
fn publish(
    backend: &Arc<ControlledBackend>,
    key: &octarium_api::SessionKey,
    source: &Source,
    target: &Entity<SessionResource>,
    cx: &mut VisualTestContext,
) {
    backend.publish_session(octarium_service::session_snapshot(
        source,
        key,
        backend.service(),
        None,
        None,
        None,
        false,
    ));
    let bootstrap = backend
        .snapshot_subscribe(vec![ResourceKey::Session(key.clone())], None)
        .unwrap();
    let snapshot = bootstrap
        .snapshot
        .sessions
        .into_iter()
        .find(|snapshot| &snapshot.key == key)
        .unwrap();
    target.update(cx, |resource, cx| {
        resource
            .adopt_typed_observation(bootstrap.snapshot.cursor, snapshot)
            .unwrap();
        cx.notify();
    });
    cx.run_until_parked();
}
#[allow(clippy::type_complexity)]
fn setup(
    cx: &mut TestAppContext,
) -> (
    Arc<ControlledBackend>,
    octarium_api::SessionKey,
    Source,
    Entity<SessionResource>,
    Entity<SessionPanel>,
    &mut VisualTestContext,
) {
    crate::test_support::app::init_sessions_app(cx);
    let summary = summary("Permission controls");
    let key = octarium_api::SessionKey {
        workspace: octarium_api::WorkspaceKey {
            backend: octarium_api::BackendId::parse("permission-panel").unwrap(),
            workspace: octarium_domain::workspace::WorkspaceId::parse("permission-panel").unwrap(),
        },
        session: summary.id.clone(),
    };
    let backend = ControlledBackend::for_workspace(16, key.workspace.clone());
    let mut source = Source::new(summary.clone());
    source.attach_runtime(7).unwrap();
    source.set_runtime_state(crate::domain::RuntimeState::Running);
    event(
        &mut source,
        AgentEvent::PermissionRequested(PermissionRequest::new(
            "p".into(),
            "shell-42".into(),
            "Run shell command?".into(),
            vec![
                PermissionOption::new(
                    "allow".into(),
                    "Allow".into(),
                    PermissionOptionKind::AllowOnce,
                ),
                PermissionOption::new(
                    "always".into(),
                    "Allow".into(),
                    PermissionOptionKind::AllowAlways,
                ),
                PermissionOption::new(
                    "deny".into(),
                    "Reject".into(),
                    PermissionOptionKind::RejectOnce,
                ),
                PermissionOption::new(
                    "never".into(),
                    "Reject".into(),
                    PermissionOptionKind::RejectAlways,
                ),
            ],
        )),
    );
    let saved = Rc::new(RefCell::new(None));
    let capture = saved.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let resource = cx.new(|_| SessionResource::new(summary));
        let panel = cx.new(|cx| {
            SessionPanel::new(
                resource.read(cx).session_id().clone(),
                resource.clone(),
                window,
                cx,
            )
        });
        *capture.borrow_mut() = Some((resource, panel.clone()));
        Root::new(panel, window, cx)
    });
    let (resource, panel) = saved.borrow_mut().take().unwrap();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(800.)));
    publish(&backend, &key, &source, &resource, cx);
    panel.update(cx, |panel, cx| {
        panel.completion_backend = Some((backend.handle(), key.clone()));
        cx.notify();
    });
    activate(&panel, true, cx);
    for _ in 0..4 {
        paint(&panel, cx);
        cx.run_until_parked();
    }
    (backend, key, source, resource, panel, cx)
}
#[gpui_kit::test]
fn permission_buttons_require_the_observed_full_lease_and_uncertain_replies_cannot_be_replayed(
    cx: &mut TestAppContext,
) {
    let (backend, key, mut source, resource, panel, cx) = setup(cx);
    panel.update(cx, |panel, cx| {
        let mut foreign = key.clone();
        foreign.session = crate::domain::SessionId::new("foreign");
        panel.completion_backend = Some((backend.handle(), foreign));
        cx.notify();
    });
    paint(&panel, cx);
    cx.update(|window, cx| {
        assert_eq!(
            window.find("permission-option-1-p-allow").disabled(),
            Some(true)
        );
        window.click("permission-option-1-p-allow", cx);
    });
    assert!(backend.try_next().is_none());
    panel.update(cx, |panel, cx| {
        panel.completion_backend = Some((backend.handle(), key.clone()));
        cx.notify();
    });
    focus_composer(&panel, cx);
    cx.update(|window, cx| {
        window.input("draft remains editable", cx);
        window.press("enter", cx);
    });
    assert!(
        backend.try_next().is_none(),
        "editor Enter cannot approve a permission"
    );
    paint(&panel, cx);
    cx.update(|window, cx| window.click("permission-option-1-p-allow", cx));
    let admitted = backend.next();
    assert!(
        matches!(&admitted.payload, Command::DecidePermission { lease, request, decision } if lease == &RuntimeLease { service: backend.identity(), session: key.clone(), generation: 7 } && request == "p" && decision == &PermissionDecision::Select("allow".into()))
    );
    admitted
        .completion
        .complete(Err(octarium_api::BackendError::new(
            ErrorCode::UnknownOutcome,
            "reply uncertain",
        )))
        .unwrap();
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, cx| {
        assert_eq!(
            window.find("permission-option-1-p-allow").disabled(),
            Some(true)
        );
        assert_eq!(window.find("permission-cancel-p").disabled(), Some(true));
        window.click("permission-cancel-p", cx);
    });
    assert!(backend.try_next().is_none());
    assert_eq!(visible_draft(&panel, cx), "draft remains editable");
    publish(&backend, &key, &source, &resource, cx);
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.permission_uncertain.len()),
        1
    );
    event(
        &mut source,
        AgentEvent::PermissionSettled {
            request: "p".into(),
            timed_out: false,
        },
    );
    publish(&backend, &key, &source, &resource, cx);
    paint(&panel, cx);
    assert!(panel.read_with(cx, |panel, _| panel.permission_uncertain.is_empty()));
    cx.update(|window, _| assert!(window.try_find("session-permissions").is_none()));
}
#[gpui_kit::test]
fn coalesced_permission_timeout_is_localized_and_announced_once_without_stealing_input(
    cx: &mut TestAppContext,
) {
    let (backend, key, mut source, resource, panel, cx) = setup(cx);
    event(
        &mut source,
        AgentEvent::PermissionSettled {
            request: "p".into(),
            timed_out: false,
        },
    );
    publish(&backend, &key, &source, &resource, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("retain timeout draft", cx));
    for (locale, request, expected) in [
        (
            crate::domain::settings::locale::SupportedLocale::EnUs,
            "expired-en",
            "Permission request timed out.",
        ),
        (
            crate::domain::settings::locale::SupportedLocale::ZhCn,
            "expired-zh",
            "权限请求已超时。",
        ),
    ] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        // Both facts reach the consumer in one snapshot; disappearance alone
        // cannot distinguish timeout from a successful decision.
        event(
            &mut source,
            AgentEvent::PermissionRequested(PermissionRequest::new(
                request.into(),
                "shell-42".into(),
                "Run?".into(),
                vec![],
            )),
        );
        event(
            &mut source,
            AgentEvent::PermissionSettled {
                request: request.into(),
                timed_out: true,
            },
        );
        publish(&backend, &key, &source, &resource, cx);
        paint(&panel, cx);
        cx.update(|window, cx| {
            assert_eq!(window.find("session-notice").label(), Some(expected));
            assert!(window.try_find("session-permissions").is_none());
            assert!(panel.read(cx).composer_focus_handle(cx).is_focused(window));
        });
        assert_eq!(visible_draft(&panel, cx), "retain timeout draft");
        assert!(
            backend.try_next().is_none(),
            "feedback cannot replay a decision"
        );
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(6));
        cx.run_until_parked();
        publish(&backend, &key, &source, &resource, cx);
        paint(&panel, cx);
        cx.update(|window, _| {
            assert!(
                window.try_find("session-notice").is_none(),
                "a repeated snapshot cannot announce the same expiry twice"
            )
        });
    }
}

#[gpui_kit::test]
fn permission_ack_does_not_optimistically_remove_the_request_or_enable_another_reply(
    cx: &mut TestAppContext,
) {
    let (backend, key, mut source, resource, panel, cx) = setup(cx);
    cx.update(|window, cx| window.click("permission-option-1-p-deny", cx));
    let admitted = backend.next();
    admitted
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, cx| {
        assert!(window.try_find("session-permission-p").is_some());
        assert_eq!(window.find("permission-cancel-p").disabled(), Some(true));
        window.click("permission-cancel-p", cx);
    });
    assert!(backend.try_next().is_none());
    event(
        &mut source,
        AgentEvent::PermissionSettled {
            request: "p".into(),
            timed_out: false,
        },
    );
    publish(&backend, &key, &source, &resource, cx);
    assert!(panel.read_with(cx, |panel, _| panel.permission_pending.is_empty()));
}
