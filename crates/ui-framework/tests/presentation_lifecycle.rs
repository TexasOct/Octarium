#[path = "support/close.rs"]
mod close_support;

use std::sync::{Arc, Mutex};

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window,
    component::{
        button::Button,
        dock::{DockArea, DockPlacement, DockSkin, InsertTarget, PanelInfo, PanelState},
    },
    div,
    test::TestWindowExt as _,
};
use octarium_ui_framework::{
    CloseRequest, CloseResolution, DockHost, HostScope, PanelKey, PanelKind, PanelPresentation,
    PanelRegistration, PanelRegistry,
};

// Deliberately no Kit Panel or EventEmitter implementation.
struct DraftPage {
    focus: FocusHandle,
    draft: String,
}
impl Focusable for DraftPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Render for DraftPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(("draft-page", cx.entity_id()))
            .track_focus(&self.focus)
            .size_full()
            .child(self.draft.clone())
            .child(
                Button::new(("edit-draft", cx.entity_id()))
                    .label("Edit draft")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.draft = "edited draft".into();
                        cx.notify();
                    })),
            )
    }
}

fn registry(scope: Option<HostScope>) -> PanelRegistry {
    let mut registry = scope.map(PanelRegistry::new).unwrap_or_default();
    registry
        .register_kind(
            PanelKind::new("sample").unwrap(),
            "Sample",
            |scope, value| {
                PanelKey::new(
                    scope,
                    PanelKind::new("sample")?,
                    value["id"].as_str().ok_or("missing id")?,
                )
            },
            |key| Ok(serde_json::json!({"kind":"sample","id":key.id()})),
        )
        .unwrap();
    registry
}

fn page(
    host: &DockHost,
    id: &str,
    presentation: PanelPresentation,
    cx: &mut App,
) -> (Entity<DraftPage>, PanelRegistration) {
    let key = PanelKey::new(
        host.registry().scope(),
        PanelKind::new("sample").unwrap(),
        id,
    )
    .unwrap();
    let state = host.registry().encode_key(&key).unwrap();
    let content = cx.new(|cx| DraftPage {
        focus: cx.focus_handle(),
        draft: "original draft".into(),
    });
    let registration = PanelRegistration::new(key, state, content.clone(), presentation, cx);
    (content, registration)
}

#[gpui_kit::test]
fn late_open_respects_placeholder_close_until_cancel_or_accept(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("late-open-close", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    let requests = Arc::new(Mutex::new(Vec::<CloseRequest>::new()));
    cx.update(|window, cx| {
        let mut host = DockHost::from_area(area.clone(), registry(None));
        let events = requests.clone();
        host.set_close_sink(
            Arc::new(move |request, _, _| events.lock().unwrap().push(request)),
            cx,
        );
        let (_, registration) = page(&host, "late", PanelPresentation::new("Late"), cx);
        let mut saved = host.capture(cx);
        saved.center = PanelState {
            panel_name: "TabPanel".into(),
            children: vec![host.registry().encode_key(registration.key()).unwrap()],
            info: PanelInfo::Tabs { active_index: 0 },
        };
        for resolution in [CloseResolution::Cancelled, CloseResolution::Accepted] {
            let report = host.restore(&saved, |_| Ok(()), window, cx).unwrap();
            assert!(report.rejected.is_empty());
            let placeholder = area
                .read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .panels()
                .next()
                .unwrap();
            let placeholder = area.read(cx).panel(placeholder).unwrap().clone();
            window.render_frame(cx);
            close_support::click(
                window,
                ("framework-tab-close", placeholder.view().entity_id()),
                cx,
            );
            let request = requests.lock().unwrap().last().unwrap().clone();
            assert!(request.is_unavailable());
            let before = host.capture(cx);
            assert!(host.open(registration.clone(), window, cx).is_err());
            assert_eq!(host.capture(cx), before);
            assert!(host.registry().get(registration.key()).is_none());
            assert!(host.resolve_close(&request, resolution, window, cx));
            assert!(host.open(registration.clone(), window, cx).unwrap());
            // Retire the admitted view so the next iteration restores a placeholder.
            let close = host.request_close(&registration, cx).unwrap();
            assert!(host.resolve_close(&close, CloseResolution::Accepted, window, cx));
        }
    });
}

#[gpui_kit::test]
fn detached_retirement_releases_only_the_exact_unmounted_registration(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("detached-retirement", Some(1), window, cx));
    let (host, weak, replacement_key) = cx.update(|window, cx| {
        let mut host = DockHost::from_area(area, registry(None));
        let empty = host.capture(cx);
        let (content, original) = page(&host, "same", PanelPresentation::new("Original"), cx);
        let weak = content.downgrade();
        host.open(original.clone(), window, cx).unwrap();
        assert!(!host.retire_detached(&original, cx));
        assert!(
            host.restore(&empty, |_| Ok(()), window, cx)
                .unwrap()
                .rejected
                .is_empty()
        );
        let (_, replacement) = page(&host, "same", PanelPresentation::new("Replacement"), cx);
        assert!(!host.retire_detached(&replacement, cx));
        assert!(host.retire_detached(&original, cx));
        assert!(!host.retire_detached(&original, cx));
        host.open(replacement.clone(), window, cx).unwrap();
        assert!(
            host.restore(&empty, |_| Ok(()), window, cx)
                .unwrap()
                .rejected
                .is_empty()
        );
        assert!(!host.retire_detached(&original, cx));
        assert!(host.registry().get(replacement.key()).is_some());
        (host, weak, replacement.key().clone())
    });
    cx.run_until_parked();
    cx.update(|_, _| {
        assert!(host.registry().get(&replacement_key).is_some());
        assert!(weak.upgrade().is_none());
    });
}

#[gpui_kit::test]
fn plain_page_retains_draft_focus_and_activation_with_painted_close(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("plain-page", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    let requests = Arc::new(Mutex::new(Vec::<CloseRequest>::new()));
    let edges = Arc::new(Mutex::new(Vec::new()));
    let log = edges.clone();
    let presentation = PanelPresentation::new("Draft")
        .on_active(move |active, _, _| log.lock().unwrap().push(active));
    let (mut host, content, registration, other) = cx.update(|window, cx| {
        let mut host = DockHost::from_area(area.clone(), registry(None));
        let events = requests.clone();
        host.set_close_sink(
            Arc::new(move |request, _, _| events.lock().unwrap().push(request)),
            cx,
        );
        let (content, registration) = page(&host, "draft", presentation.clone(), cx);
        let (_, other) = page(&host, "other", PanelPresentation::new("Other"), cx);
        host.open(registration.clone(), window, cx).unwrap();
        window.render_frame(cx);
        window.click(("edit-draft", content.entity_id()), cx);
        (host, content, registration, other)
    });
    cx.run_until_parked();
    assert_eq!(edges.lock().unwrap().last(), Some(&true));
    cx.update(|window, cx| {
        assert_eq!(content.read(cx).draft, "edited draft");
        host.open(other, window, cx).unwrap();
        window.render_frame(cx);
    });
    cx.run_until_parked();
    assert_eq!(edges.lock().unwrap().last(), Some(&false));
    let retained = cx.update(|window, cx| {
        assert!(host.select(registration.key(), window, cx));
        window.render_frame(cx);
        assert!(content.read(cx).focus.is_focused(window));
        assert_eq!(content.read(cx).draft, "edited draft");
        host.registry().get(registration.key()).unwrap().clone()
    });
    cx.run_until_parked();
    assert_eq!(edges.lock().unwrap().last(), Some(&true));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let button = ("framework-tab-close", retained.view().entity_id());
        close_support::click(window, button, cx);
        close_support::click(window, button, cx);
    });
    assert_eq!(requests.lock().unwrap().len(), 1);
    let first = requests.lock().unwrap()[0].clone();
    assert_eq!(first.key(), Some(registration.key()));
    assert!(!first.is_unavailable());
    cx.update(|window, cx| {
        assert!(host.resolve_close(&first, CloseResolution::Pending, window, cx));
        assert!(area.read(cx).panel(retained.panel_id(cx)).is_some());
        assert!(host.resolve_close(&first, CloseResolution::Cancelled, window, cx));
        assert!(!host.resolve_close(&first, CloseResolution::Accepted, window, cx));
        presentation.update("Renamed", "Fermer");
        host.refresh_presentation(cx);
        window.render_frame(cx);
        let button = ("framework-tab-close", retained.view().entity_id());
        assert_eq!(window.find(button).label(), Some("Fermer"));
        assert!(Arc::ptr_eq(
            &retained,
            host.registry().get(registration.key()).unwrap()
        ));
        close_support::click(window, button, cx);
    });
    assert_eq!(requests.lock().unwrap().len(), 2);
    let refused = requests.lock().unwrap()[1].clone();
    cx.update(|window, cx| {
        assert!(host.resolve_close(&refused, CloseResolution::Refused, window, cx));
        assert_eq!(content.read(cx).draft, "edited draft");
        window.render_frame(cx);
        close_support::click(
            window,
            ("framework-tab-close", retained.view().entity_id()),
            cx,
        );
    });
    assert_eq!(requests.lock().unwrap().len(), 3);
    let accepted = requests.lock().unwrap()[2].clone();
    cx.update(|window, cx| {
        assert!(host.resolve_close(&accepted, CloseResolution::Accepted, window, cx));
        assert!(!host.resolve_close(&accepted, CloseResolution::Accepted, window, cx));
        assert!(area.read(cx).panel(retained.panel_id(cx)).is_none());
        assert!(host.registry().get(registration.key()).is_none());
        assert_eq!(content.read(cx).draft, "edited draft");
    });
}

#[gpui_kit::test]
fn remount_keeps_original_content_and_retires_old_requests_across_hosts(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("remount", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    cx.update(|window, cx| {
        let mut host = DockHost::from_area(area.clone(), registry(None));
        let empty = host.capture(cx);
        let (content, original) = page(&host, "same", PanelPresentation::new("Original"), cx);
        host.open(original.clone(), window, cx).unwrap();
        content.update(cx, |page, _| page.draft = "retained draft".into());
        let view = host.registry().get(original.key()).unwrap().clone();
        let pending = host.request_close(&original, cx).unwrap();
        assert!(
            host.restore(&empty, |_| Ok(()), window, cx)
                .unwrap()
                .rejected
                .is_empty()
        );
        let (replacement, replacement_registration) =
            page(&host, "same", PanelPresentation::new("Replacement"), cx);
        assert!(host.open(replacement_registration, window, cx).unwrap());
        assert!(Arc::ptr_eq(
            &view,
            area.read(cx).panel(view.panel_id(cx)).unwrap()
        ));
        assert_eq!(content.read(cx).draft, "retained draft");
        assert_eq!(replacement.read(cx).draft, "original draft");
        assert!(content.read(cx).focus.is_focused(window));
        let next_focus = cx.focus_handle();
        content.update(cx, |page, cx| {
            page.focus = next_focus.clone();
            cx.notify();
        });
        window.render_frame(cx);
        assert!(host.select(original.key(), window, cx));
        assert!(next_focus.is_focused(window));
        assert!(!host.resolve_close(&pending, CloseResolution::Accepted, window, cx));
        let current = host.request_close(&original, cx).unwrap();
        let other_area = cx.new(|cx| DockArea::new("other-host", Some(1), window, cx));
        let mut other =
            DockHost::from_area(other_area.clone(), registry(Some(host.registry().scope())));
        assert!(other.open(original.clone(), window, cx).is_err());
        let (_, other_registration) =
            page(&other, "same", PanelPresentation::new("Other host"), cx);
        other.open(other_registration.clone(), window, cx).unwrap();
        assert!(!other.resolve_close(&current, CloseResolution::Accepted, window, cx));
        assert!(
            other_area
                .read(cx)
                .panel(
                    other
                        .registry()
                        .get(other_registration.key())
                        .unwrap()
                        .panel_id(cx)
                )
                .is_some()
        );
        assert!(host.resolve_close(&current, CloseResolution::Accepted, window, cx));
        let (_, reopened) = page(&host, "same", PanelPresentation::new("Reopened"), cx);
        host.open(reopened.clone(), window, cx).unwrap();
        assert!(!host.resolve_close(&current, CloseResolution::Accepted, window, cx));
        assert!(!host.resolve_close(&pending, CloseResolution::Accepted, window, cx));
        assert!(host.request_close(&reopened, cx).is_some());
    });
}

#[gpui_kit::test]
fn painted_controls_do_not_retain_a_dropped_host(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("dropped-host", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    let requests = Arc::new(Mutex::new(Vec::<CloseRequest>::new()));
    let (host, button, position) = cx.update(|window, cx| {
        let mut host = DockHost::from_area(area, registry(None));
        let events = requests.clone();
        host.set_close_sink(
            Arc::new(move |request, _, _| events.lock().unwrap().push(request)),
            cx,
        );
        let (_, registration) = page(&host, "drop", PanelPresentation::new("Drop"), cx);
        host.open(registration.clone(), window, cx).unwrap();
        window.render_frame(cx);
        let view = host.registry().get(registration.key()).unwrap();
        let button = ("framework-tab-close", view.view().entity_id());
        let position = window.find(button).bounds().center();
        (host, button, position)
    });
    drop(host);
    cx.update(|window, cx| {
        use gpui_kit::{
            InputEvent as _, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
        };
        // Dispatch against the original painted frame. TestWindowExt::click
        // would repaint first and correctly find that this control is gone.
        window.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers: Default::default(),
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseDownEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                first_mouse: false,
                modifiers: Default::default(),
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseUpEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                modifiers: Default::default(),
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
        assert!(window.try_find(button).is_none());
    });
    assert!(requests.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn targeted_open_preserves_other_groups_selection(cx: &mut TestAppContext) {
    use gpui_kit::component::dock::PaneRef;

    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("targeted-selection", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    cx.update(|window, cx| {
        let mut host = DockHost::from_area(area.clone(), registry(None));
        let mut registrations = Vec::new();
        for id in ["left-first", "left-middle", "left-last", "right"] {
            let (_, registration) = page(&host, id, PanelPresentation::new(id), cx);
            host.open(registration.clone(), window, cx).unwrap();
            registrations.push(registration);
        }
        let middle = host
            .registry()
            .get(registrations[1].key())
            .unwrap()
            .panel_id(cx);
        let right_panel = host
            .registry()
            .get(registrations[3].key())
            .unwrap()
            .panel_id(cx);
        let left = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(middle)
            .unwrap();
        area.update(cx, |area, cx| {
            area.move_panel(
                right_panel,
                InsertTarget::Split {
                    node: left,
                    placement: gpui_kit::base::Placement::Right,
                    size: None,
                },
                window,
                cx,
            )
        });
        let right = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(right_panel)
            .unwrap();
        host.select(registrations[1].key(), window, cx);
        host.select(registrations[3].key(), window, cx);
        let (content, new) = page(&host, "new", PanelPresentation::new("New"), cx);
        host.open_at(new.clone(), right, window, cx).unwrap();
        let tree = area.read(cx).layout(DockPlacement::Center).unwrap();
        let PaneRef::Tabs { panels, active_ix } = tree.find_node(left).unwrap().kind() else {
            panic!("left group must remain tabs");
        };
        assert_eq!(
            active_ix, 1,
            "opening in right must preserve left selection"
        );
        assert_eq!(panels.get(active_ix), Some(&middle));
        let PaneRef::Tabs { panels, active_ix } = tree.find_node(right).unwrap().kind() else {
            panic!("right group must remain tabs");
        };
        assert_eq!(
            panels.get(active_ix),
            Some(&host.registry().get(new.key()).unwrap().panel_id(cx))
        );
        assert!(content.read(cx).focus.is_focused(window));
    });
}

#[gpui_kit::test]
fn targeted_open_uses_original_group_and_refuses_foreign_or_retired_targets(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("targeted-open", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    cx.update(|window, cx| {
        let mut host = DockHost::from_area(area.clone(), registry(None));
        let (_, a) = page(&host, "a", PanelPresentation::new("A"), cx);
        let (_, b) = page(&host, "b", PanelPresentation::new("B"), cx);
        host.open(a.clone(), window, cx).unwrap();
        host.open(b.clone(), window, cx).unwrap();
        let aid = host.registry().get(a.key()).unwrap().panel_id(cx);
        let bid = host.registry().get(b.key()).unwrap().panel_id(cx);
        let node = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(aid)
            .unwrap();
        area.update(cx, |area, cx| {
            area.move_panel(
                bid,
                InsertTarget::Split {
                    node,
                    placement: gpui_kit::base::Placement::Right,
                    size: None,
                },
                window,
                cx,
            )
        });
        let (left, right) = {
            let area = area.read(cx);
            let tree = area.layout(DockPlacement::Center).unwrap();
            (
                tree.find_panel_node(aid).unwrap(),
                tree.find_panel_node(bid).unwrap(),
            )
        };
        assert_ne!(left, right);
        let other_area = cx.new(|cx| DockArea::new("foreign-target", Some(1), window, cx));
        let mut other = DockHost::from_area(other_area.clone(), registry(None));
        let (_, foreign) = page(&other, "foreign", PanelPresentation::new("Foreign"), cx);
        other.open(foreign.clone(), window, cx).unwrap();
        let foreign_node = other_area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(other.registry().get(foreign.key()).unwrap().panel_id(cx))
            .unwrap();
        let (content, c) = page(&host, "c", PanelPresentation::new("C"), cx);
        let before = host.capture(cx);
        assert!(!host.has_target(foreign_node, cx));
        assert!(host.open_at(c.clone(), foreign_node, window, cx).is_err());
        assert!(host.registry().get(c.key()).is_none());
        assert_eq!(host.capture(cx), before);
        assert!(host.has_target(right, cx));
        assert!(host.open_at(c.clone(), right, window, cx).unwrap());
        let cid = host.registry().get(c.key()).unwrap().panel_id(cx);
        let tree = area.read(cx).layout(DockPlacement::Center).unwrap();
        assert_eq!(tree.find_panel_node(cid), Some(right));
        assert_eq!(tree.find_panel_node(aid), Some(left));
        assert!(content.read(cx).focus.is_focused(window));
        let inserted = host.capture(cx);
        let (_, replacement) = page(&host, "c", PanelPresentation::new("Replacement"), cx);
        assert!(!host.open_at(replacement, left, window, cx).unwrap());
        assert_eq!(host.capture(cx), inserted);
        host.rebuild(window, cx).unwrap();
        assert!(!host.has_target(right, cx));
        let before = host.capture(cx);
        let (_, d) = page(&host, "d", PanelPresentation::new("D"), cx);
        assert!(host.open_at(d.clone(), right, window, cx).is_err());
        assert!(host.registry().get(d.key()).is_none());
        assert_eq!(host.capture(cx), before);
    });
}

#[gpui_kit::test]
fn equal_unknown_leaves_close_exact_instances_after_movement(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("unknown-close", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    let requests = Arc::new(Mutex::new(Vec::<CloseRequest>::new()));
    let unknown = PanelState {
        panel_name: "Unregistered".into(),
        children: vec![],
        info: PanelInfo::Panel(
            serde_json::json!({"kind":"unregistered.v1","id":"equal","path":"missing.txt"}),
        ),
    };
    let (mut host, views, known_key) = cx.update(|window, cx| {
        let mut host = DockHost::from_area(area.clone(), registry(None));
        let events = requests.clone();
        host.set_close_sink(
            Arc::new(move |request, _, _| events.lock().unwrap().push(request)),
            cx,
        );
        let key = PanelKey::new(
            host.registry().scope(),
            PanelKind::new("sample").unwrap(),
            "missing",
        )
        .unwrap();
        let known = host.registry().encode_key(&key).unwrap();
        let mut state = host.capture(cx);
        state.center.children = vec![PanelState {
            panel_name: "TabPanel".into(),
            children: vec![unknown.clone(), unknown.clone(), known],
            info: PanelInfo::Tabs { active_index: 0 },
        }];
        if let PanelInfo::Stack { sizes, .. } = &mut state.center.info {
            *sizes = vec![gpui_kit::px(0.)];
        }
        assert!(
            host.restore(&state, |_| Ok(()), window, cx)
                .unwrap()
                .rejected
                .is_empty()
        );
        window.render_frame(cx);
        let live = area.read(cx);
        let views = live
            .layout(DockPlacement::Center)
            .unwrap()
            .panels()
            .map(|id| live.panel(id).unwrap().clone())
            .collect::<Vec<_>>();
        (host, views, key)
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_ne!(views[0].panel_id(cx), views[1].panel_id(cx));
        host.unavailable_presentation().set_close_label("Fermer");
        host.refresh_presentation(cx);
        window.render_frame(cx);
        let button = ("framework-tab-close", views[0].view().entity_id());
        assert_eq!(window.find(button).label(), Some("Fermer"));
        close_support::click(window, button, cx);
    });
    let first = requests.lock().unwrap()[0].clone();
    assert!(first.key().is_none());
    assert!(first.is_unavailable());
    assert_eq!(first.saved_leaf(), &unknown);
    cx.update(|window, cx| {
        let node = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(views[0].panel_id(cx))
            .unwrap();
        area.update(cx, |area, cx| {
            area.move_panel(
                views[0].panel_id(cx),
                InsertTarget::Tabs {
                    node,
                    ix: Some(1),
                    activate: true,
                },
                window,
                cx,
            )
        });
        host.rebuild(window, cx).unwrap();
        assert!(host.resolve_close(&first, CloseResolution::Accepted, window, cx));
        assert!(!host.resolve_close(&first, CloseResolution::Accepted, window, cx));
        assert!(area.read(cx).panel(views[0].panel_id(cx)).is_none());
        assert!(Arc::ptr_eq(
            &views[1],
            area.read(cx).panel(views[1].panel_id(cx)).unwrap()
        ));
        assert_eq!(views[1].dump(cx), unknown);
        window.render_frame(cx);
        close_support::click(
            window,
            ("framework-tab-close", views[2].view().entity_id()),
            cx,
        );
    });
    assert_eq!(requests.lock().unwrap().len(), 2);
    let known = requests.lock().unwrap()[1].clone();
    assert!(known.is_unavailable());
    assert_eq!(known.key(), Some(&known_key));
    cx.update(|window, cx| {
        assert!(host.resolve_close(&known, CloseResolution::Accepted, window, cx));
        assert!(area.read(cx).panel(views[2].panel_id(cx)).is_none());
        assert!(Arc::ptr_eq(
            &views[1],
            area.read(cx).panel(views[1].panel_id(cx)).unwrap()
        ));
    });
}
