use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window,
    component::dock::{DockArea, DockAreaState, DockPlacement, DockSkin, InsertTarget, PanelInfo},
    div,
    test::TestWindowExt as _,
};
use octarium_domain::workspace::decode_panel_payload;
use octarium_store::{
    files::WorkspaceService,
    workspaces::dock::{WorkspaceSnapshot, WorkspaceSnapshotAdapter},
};
use octarium_ui_framework::{
    CloseRequest, CloseResolution, DockHost, PanelKey, PanelKind, PanelPresentation,
    PanelRegistration, PanelRegistry, RestoreOutcome, RestoreRequest, dock_from_gpui,
};

struct Page {
    focus: FocusHandle,
    draft: String,
}
impl Focusable for Page {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(("restored-page", cx.entity_id()))
            .track_focus(&self.focus)
            .size_full()
            .child(self.draft.clone())
    }
}
fn content(request: &RestoreRequest, cx: &mut App) -> (Entity<Page>, PanelRegistration) {
    let page = cx.new(|cx| Page {
        focus: cx.focus_handle(),
        draft: format!("draft:{}", request.key().id()),
    });
    let registration = PanelRegistration::new(
        request.key().clone(),
        request.saved_leaf().clone(),
        page.clone(),
        PanelPresentation::new(request.key().id().to_string()),
        cx,
    );
    (page, registration)
}
fn registry() -> PanelRegistry {
    with_codec(PanelRegistry::default())
}
fn with_codec(mut registry: PanelRegistry) -> PanelRegistry {
    registry
        .register_kind(
            PanelKind::new("octarium.sample.v1").unwrap(),
            "Sample",
            |scope, value| {
                decode_panel_payload(value).map_err(|e| e.to_string())?;
                PanelKey::new(
                    scope,
                    PanelKind::new("octarium.sample.v1")?,
                    value["id"].as_str().ok_or("missing id")?,
                )
            },
            |key| Ok(serde_json::json!({"kind":"octarium.sample.v1","id":key.id()})),
        )
        .unwrap();
    registry
}
fn fixture() -> DockAreaState {
    serde_json::from_str(include_str!("fixtures/registered-page-layout.json")).unwrap()
}
fn single() -> DockAreaState {
    let mut state = fixture();
    state.center.children[0].children.truncate(1);
    state.center.children[0].info = PanelInfo::Tabs { active_index: 0 };
    state
}
fn pending_factory(
    mut registry: PanelRegistry,
    events: Arc<Mutex<Vec<RestoreRequest>>>,
) -> PanelRegistry {
    registry
        .register_factory(
            &PanelKind::new("octarium.sample.v1").unwrap(),
            move |request, _, _| {
                events.lock().unwrap().push(request);
                RestoreOutcome::Pending
            },
        )
        .unwrap();
    registry
}
fn validate(state: &DockAreaState, service: &WorkspaceService) -> Result<(), String> {
    let mut snapshot = WorkspaceSnapshot::empty(service).map_err(|e| e.to_string())?;
    snapshot.dock = dock_from_gpui(state);
    WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, service, |_| false)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[gpui_kit::test]
fn full_validation_precedes_ready_pending_and_live_adoption(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("factory", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    let requests = Arc::new(Mutex::new(Vec::<RestoreRequest>::new()));
    let (mut host, pending, peers) = cx.update(|window, cx| {
        let mut registry = registry();
        let events = requests.clone();
        registry
            .register_factory(
                &PanelKind::new("octarium.sample.v1").unwrap(),
                move |request, _, cx| {
                    events.lock().unwrap().push(request.clone());
                    if request.key().id() == "ready" {
                        RestoreOutcome::Ready(content(&request, cx).1)
                    } else {
                        RestoreOutcome::Pending
                    }
                },
            )
            .unwrap();
        let mut host = DockHost::from_area(area.clone(), registry);
        let mut state = fixture();
        let legacy: DockAreaState =
            serde_json::from_str(include_str!("fixtures/legacy-layout.json")).unwrap();
        state.center.children.extend(legacy.center.children);
        if let PanelInfo::Stack { sizes, .. } = &mut state.center.info {
            sizes.push(gpui_kit::px(400.));
        }
        let report = host
            .restore(&state, |state| validate(state, &service), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert_eq!(host.capture(cx), state);
        assert_eq!(requests.lock().unwrap().len(), 2);
        let pending = requests
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.key().id() == "pending")
            .unwrap()
            .clone();
        assert!(host.registry().get(pending.key()).is_none());
        assert!(host.retry_restore(pending.key(), window, cx).is_err());
        let peers = {
            let area = area.read(cx);
            area.layout(DockPlacement::Center)
                .unwrap()
                .panels()
                .map(|id| area.panel(id).unwrap().clone())
                .collect::<Vec<_>>()
        };
        window.render_frame(cx);
        (host, pending, peers)
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let id = peers[1].panel_id(cx);
        let node = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(id)
            .unwrap();
        area.update(cx, |area, cx| {
            area.move_panel(
                id,
                InsertTarget::Tabs {
                    node,
                    ix: Some(3),
                    activate: true,
                },
                window,
                cx,
            )
        });
        let moved = host.capture(cx);
        let (page, registration) = content(&pending, cx);
        peers[1].focus_handle(cx).focus(window, cx);
        assert!(peers[1].focus_handle(cx).is_focused(window));
        assert!(
            host.complete_restore(&pending, registration, window, cx)
                .is_ok()
        );
        assert_eq!(host.capture(cx), moved);
        assert_eq!(page.read(cx).draft, "draft:pending");
        assert!(page.read(cx).focus.is_focused(window));
        assert!(area.read(cx).panel(id).is_none());
        for peer in peers
            .iter()
            .enumerate()
            .filter_map(|(i, peer)| (i != 1).then_some(peer))
        {
            assert!(Arc::ptr_eq(
                peer,
                area.read(cx).panel(peer.panel_id(cx)).unwrap()
            ));
        }
        let (_, duplicate) = content(&pending, cx);
        assert!(
            host.complete_restore(&pending, duplicate, window, cx)
                .is_err()
        );
        assert!(host.restore_failures(cx).is_empty());
    });
}

#[gpui_kit::test]
fn canonical_and_duplicate_rejection_invoke_no_factory(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("factory-preflight", Some(1), window, cx));
    let calls = Arc::new(AtomicUsize::new(0));
    cx.update(|window, cx| {
        let mut registry = registry();
        let count = calls.clone();
        let kind = PanelKind::new("octarium.sample.v1").unwrap();
        registry
            .register_factory(&kind, move |_, _, _| {
                count.fetch_add(1, Ordering::Relaxed);
                RestoreOutcome::Pending
            })
            .unwrap();
        assert!(
            registry
                .register_factory(&kind, |_, _, _| RestoreOutcome::Pending)
                .is_err()
        );
        assert!(
            registry
                .register_factory(&PanelKind::new("unregistered.v1").unwrap(), |_, _, _| {
                    RestoreOutcome::Pending
                })
                .is_err()
        );
        let mut host = DockHost::from_area(area, registry);
        let before = host.capture(cx);
        let mut duplicate = fixture();
        duplicate.center.children[0].children[1] = duplicate.center.children[0].children[0].clone();
        assert!(validate(&duplicate, &service).is_ok()); // Future keys are UI-codec identities.
        let mut oversized = fixture();
        if let PanelInfo::Panel(value) = &mut oversized.center.children[0].children[0].info {
            value["id"] = serde_json::json!("x".repeat(513));
        }
        let mut escaped = fixture();
        if let PanelInfo::Panel(value) = &mut escaped.center.children[0].children[0].info {
            value["path"] = serde_json::json!("../../outside");
        }
        for invalid in [duplicate, oversized, escaped] {
            assert!(
                host.restore(&invalid, |state| validate(state, &service), window, cx)
                    .is_err()
            );
            assert_eq!(calls.load(Ordering::Relaxed), 0);
            assert_eq!(host.capture(cx), before);
        }
    });
}

#[gpui_kit::test]
fn settled_failure_retry_and_close_keep_original_completion_fences(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("restore-fences", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    let requests = Arc::new(Mutex::new(Vec::<RestoreRequest>::new()));
    let closes = Arc::new(Mutex::new(Vec::<CloseRequest>::new()));
    let (mut host, failed) = cx.update(|window, cx| {
        let mut registry = registry();
        let events = requests.clone();
        registry
            .register_factory(
                &PanelKind::new("octarium.sample.v1").unwrap(),
                move |request, _, _| {
                    let mut events = events.lock().unwrap();
                    let first = events.is_empty();
                    events.push(request);
                    if first {
                        RestoreOutcome::Unavailable("owner acquisition failed".into())
                    } else {
                        RestoreOutcome::Pending
                    }
                },
            )
            .unwrap();
        let mut host = DockHost::from_area(area.clone(), registry);
        let events = closes.clone();
        host.set_close_sink(
            Arc::new(move |request, _, _| events.lock().unwrap().push(request)),
            cx,
        );
        let mut state = fixture();
        state.center.children[0].children.truncate(1);
        state.center.children[0].info = PanelInfo::Tabs { active_index: 0 };
        let report = host
            .restore(&state, |state| validate(state, &service), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert_eq!(host.restore_failures(cx)[0].1, "owner acquisition failed");
        let failed = requests.lock().unwrap()[0].clone();
        assert!(
            host.retry_restore(failed.key(), window, cx)
                .unwrap()
                .rejected
                .is_empty()
        );
        window.render_frame(cx);
        (host, failed)
    });
    let current = requests.lock().unwrap()[1].clone();
    let (page, mut registration) = cx.update(|window, cx| {
        let (_, stale) = content(&failed, cx);
        assert!(host.complete_restore(&failed, stale, window, cx).is_err());
        assert!(!host.fail_restore(&failed, "stale failure", cx));
        let view = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .panels()
            .next()
            .unwrap();
        let entity = area.read(cx).panel(view).unwrap().view().entity_id();
        // The dock title reveals its close command on pointer entry; enter the
        // tab before clicking, exactly like an operator moving the pointer.
        window.render_frame(cx);
        window.hover(("framework-tab-title", entity), cx);
        window.render_frame(cx);
        window.click(("framework-tab-close", entity), cx);
        content(&current, cx)
    });
    let closing = closes.lock().unwrap()[0].clone();
    registration = cx.update(|window, cx| {
        let returned = match host.complete_restore(&current, registration, window, cx) {
            Ok(()) => panic!("adopted into closing slot"),
            Err(registration) => registration,
        };
        assert_eq!(returned.key(), current.key());
        assert_eq!(page.read(cx).draft, "draft:ready");
        assert!(host.resolve_close(&closing, CloseResolution::Cancelled, window, cx));
        returned
    });
    cx.update(|window, cx| {
        let external_focus = cx.focus_handle();
        external_focus.focus(window, cx);
        assert!(
            host.complete_restore(&current, registration, window, cx)
                .is_ok()
        );
        assert!(external_focus.is_focused(window));
        assert!(host.restore_failures(cx).is_empty());
        assert!(!host.resolve_close(&closing, CloseResolution::Accepted, window, cx));
        let (_, stale) = content(&current, cx);
        assert!(host.complete_restore(&current, stale, window, cx).is_err());
    });
}

#[gpui_kit::test]
fn accepted_close_reopen_and_other_host_reject_original_late_result(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("late-factory", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    let events = Arc::new(Mutex::new(Vec::new()));
    let closes = Arc::new(Mutex::new(Vec::<CloseRequest>::new()));
    let (mut host, original, page, registration) = cx.update(|window, cx| {
        let mut host =
            DockHost::from_area(area.clone(), pending_factory(registry(), events.clone()));
        let close_events = closes.clone();
        host.set_close_sink(
            Arc::new(move |request, _, _| close_events.lock().unwrap().push(request)),
            cx,
        );
        let report = host
            .restore(&single(), |state| validate(state, &service), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        let request = events.lock().unwrap()[0].clone();
        let (page, registration) = content(&request, cx);
        window.render_frame(cx);
        let id = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .panels()
            .next()
            .unwrap();
        let entity = area.read(cx).panel(id).unwrap().view().entity_id();
        window.render_frame(cx);
        window.hover(("framework-tab-title", entity), cx);
        window.render_frame(cx);
        window.click(("framework-tab-close", entity), cx);
        (host, request, page, registration)
    });
    let close = closes.lock().unwrap()[0].clone();
    cx.update(|window, cx| {
        assert!(host.resolve_close(&close, CloseResolution::Accepted, window, cx));
        assert!(
            host.complete_restore(&original, registration.clone(), window, cx)
                .is_err()
        );
        let report = host
            .restore(&single(), |state| validate(state, &service), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert_eq!(events.lock().unwrap().len(), 2);
        assert!(
            host.complete_restore(&original, registration.clone(), window, cx)
                .is_err()
        );
        assert!(!host.fail_restore(&original, "old failure", cx));
        assert_eq!(page.read(cx).draft, "draft:ready");
        let other_area = cx.new(|cx| DockArea::new("other-factory-host", Some(1), window, cx));
        let other_events = Arc::new(Mutex::new(Vec::new()));
        let other_registry = with_codec(PanelRegistry::new(host.registry().scope()));
        let mut other = DockHost::from_area(
            other_area,
            pending_factory(other_registry, other_events.clone()),
        );
        let report = other
            .restore(&single(), |state| validate(state, &service), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert_eq!(other_events.lock().unwrap()[0].key(), original.key());
        assert!(
            other
                .complete_restore(&original, registration, window, cx)
                .is_err()
        );
        let current = events.lock().unwrap()[1].clone();
        let (_, ready) = content(&current, cx);
        assert!(host.complete_restore(&current, ready, window, cx).is_ok());
        assert!(!host.resolve_close(&close, CloseResolution::Accepted, window, cx));
    });
}

#[gpui_kit::test]
fn synchronous_rejections_survive_later_factory_admission_failure(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("retained-factory-result", Some(1), window, cx)
    });
    let created = Arc::new(Mutex::new(Vec::new()));
    let calls = Arc::new(AtomicUsize::new(0));
    cx.update(|window, cx| {
        let mut registry = registry();
        let target_area = area.clone();
        let weak_pages = created.clone();
        let count = calls.clone();
        registry
            .register_factory(
                &PanelKind::new("octarium.sample.v1").unwrap(),
                move |request, window, cx| {
                    count.fetch_add(1, Ordering::Relaxed);
                    let (page, registration) = content(&request, cx);
                    weak_pages.lock().unwrap().push(page.downgrade());
                    target_area.update(cx, |area, cx| {
                        area.set_center(
                            gpui_kit::component::dock::DockLayout::h_split(),
                            window,
                            cx,
                        )
                    });
                    RestoreOutcome::Ready(registration)
                },
            )
            .unwrap();
        let mut host = DockHost::from_area(area, registry);
        let report = host
            .restore(&fixture(), |state| validate(state, &service), window, cx)
            .unwrap();
        assert_eq!(report.rejected.len(), 1);
        assert_eq!(report.admission_errors.len(), 1);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(report.rejected[0].0.key(), report.rejected[0].1.key());
        assert_eq!(report.rejected[0].0.key().id(), "ready");
        assert_eq!(report.admission_errors[0].0.id(), "pending");
        assert_eq!(
            created.lock().unwrap()[0].upgrade().unwrap().read(cx).draft,
            "draft:ready"
        );
        assert!(host.registry().get(report.rejected[0].0.key()).is_none());
    });
}
