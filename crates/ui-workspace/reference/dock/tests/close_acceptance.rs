//! Close acceptance keeps the exact mounted panel and captured wrapper scope.
use gpui_kit::TestAppContext;

use super::support::{ResourcePanel, click_close};
use crate::dock::WorkspaceDockHandle;

#[gpui_kit::test]
fn mounted_labels_and_cancel_keep_exact_panel_and_close_scope(cx: &mut TestAppContext) {
    use std::sync::{Arc, Mutex};

    use gpui_kit::{AppContext as _, test::TestWindowExt as _};
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::register_themes(cx);
    });
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let labels = crate::dock::presentation::PresentationLabels::new(
        "Close".into(),
        Some("Unavailable".into()),
    );
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = captured.clone();
    let targets = crate::dock::presentation::MaterialCloseTargets::default();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let area = crate::dock::material::material_area_with_close_targets(
            crate::dock::MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
            targets.clone(),
            window,
            cx,
        );
        *slot.borrow_mut() = Some(area.clone());
        gpui_kit::component::Root::new(area, window, cx)
    });
    let area = captured.borrow_mut().take().unwrap();
    let (payload, panel, focus, view, mut dock) = cx.update(|window, cx| {
        let payload = octarium_domain::workspace::WorkspacePanelPayload::Session(
            octarium_domain::SessionId::new("labels"),
        );
        let panel = cx.new(|cx| ResourcePanel {
            state: octarium_ui_framework::encode_panel_state(&payload),
            focus: cx.focus_handle(),
        });
        let focus = panel.read(cx).focus.clone();
        let view = crate::dock::presentation::panel_view_with_menu(
            panel.clone(),
            Some(payload.key()),
            labels.clone(),
            Arc::new(move |request, _, _| sink.lock().unwrap().push(request)),
            &targets,
        );
        let mut dock = WorkspaceDockHandle::from_area(area.clone());
        dock.insert(payload.key(), view.clone(), None, window, cx)
            .unwrap();
        (payload, panel, focus, view, dock)
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let button = ("workspace-tab-close", panel.entity_id());
        assert_eq!(window.find(button).label(), Some("Close"));
        labels.update("Fermer".into(), Some("Indisponible".into()));
        window.render_frame(cx);
        assert_eq!(window.find(button).label(), Some("Fermer"));
        click_close(window, button, cx);
        let requests = events.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].key, Some(payload.key()));
        assert_eq!(requests[0].panel, panel.entity_id().into());
        assert!(requests[0].group.is_some());
        drop(requests);
        window.click("menu", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut menu = window.within("popup-menu");
        let close = (0..5)
            .find(|ix| {
                menu.try_find(*ix)
                    .is_some_and(|item| item.label() == Some("Close tab"))
            })
            .expect("typed close menu item");
        menu.click(close, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(events.lock().unwrap().len(), 2);
        // Cancellation is an application decision: no acceptance is sent.
        assert!(Arc::ptr_eq(
            &view,
            area.read(cx).panel(panel.entity_id().into()).unwrap()
        ));
        assert_eq!(focus, view.focus_handle(cx));
        window.click("menu", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let _close = {
            let menu = window.within("popup-menu");
            (0..5)
                .find(|ix| {
                    menu.try_find(*ix)
                        .is_some_and(|item| item.label() == Some("Close tab"))
                })
                .expect("old open close menu")
        };
        let request = events.lock().unwrap()[1].clone();
        let original_callback = targets
            .action(request.panel, request.group.unwrap(), cx)
            .expect("original production menu callback");
        assert!(dock.remove_accepted_request(&request, panel.clone(), window, cx));
        let rewrapped = crate::dock::presentation::panel_view_with_menu(
            panel.clone(),
            Some(payload.key()),
            labels.clone(),
            Arc::new(|_, _, _| {}),
            &targets,
        );
        dock.insert(payload.key(), rewrapped.clone(), None, window, cx)
            .unwrap();
        // Even the same key, resource entity and slot cannot revive an
        // acceptance captured from a retired wrapper registration.
        assert!(!dock.remove_accepted_request(&request, panel.clone(), window, cx));
        assert!(Arc::ptr_eq(
            &rewrapped,
            area.read(cx).panel(panel.entity_id().into()).unwrap()
        ));
        // Kit dismisses the old popup during retirement. Invoke its exact
        // retained production action, not a new pointer-tree lookup.
        original_callback(window, cx);
        assert_eq!(events.lock().unwrap().len(), 2);
        assert!(dock.remove_accepted(&payload.key(), panel.clone(), window, cx));
        let replacement = cx.new(|cx| ResourcePanel {
            state: octarium_ui_framework::encode_panel_state(&payload),
            focus: cx.focus_handle(),
        });
        let replacement_view = gpui_kit::component::dock::panel_handle(replacement.clone());
        dock.insert(payload.key(), replacement_view.clone(), None, window, cx)
            .unwrap();
        assert!(!dock.remove_accepted(&payload.key(), panel, window, cx));
        assert!(Arc::ptr_eq(
            &replacement_view,
            area.read(cx).panel(replacement.entity_id().into()).unwrap()
        ));
    });
}

#[gpui_kit::test]
fn opaque_registered_acceptance_moves_and_refuses_retired_wrappers(cx: &mut TestAppContext) {
    use std::sync::{Arc, Mutex};

    use gpui_kit::{
        AppContext as _,
        component::dock::{DockLayout, DockPlacement, InsertTarget, PaneRef},
        test::TestWindowExt as _,
    };
    cx.update(gpui_kit::init);
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = captured.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let area = crate::dock::material::material_area(
            crate::dock::MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
            window,
            cx,
        );
        *slot.borrow_mut() = Some(area.clone());
        gpui_kit::component::Root::new(area, window, cx)
    });
    let area = captured.borrow_mut().take().unwrap();
    let mut dock = WorkspaceDockHandle::from_area(area.clone());
    let payload = octarium_domain::workspace::WorkspacePanelPayload::Session(
        octarium_domain::SessionId::new("opaque"),
    );
    let panel = cx.update(|_, cx| {
        cx.new(|cx| ResourcePanel {
            state: octarium_ui_framework::encode_panel_state(&payload),
            focus: cx.focus_handle(),
        })
    });
    let sink = events.clone();
    let view = crate::dock::presentation::panel_view(
        panel.clone(),
        Some(payload.key()),
        "Close".into(),
        Arc::new(move |request, _, _| sink.lock().unwrap().push(request)),
    );
    cx.update(|window, cx| {
        dock.insert(payload.key(), view.clone(), None, window, cx)
            .unwrap();
        let peer_payload = octarium_domain::workspace::WorkspacePanelPayload::Session(
            octarium_domain::SessionId::new("opaque-peer"),
        );
        let peer = cx.new(|cx| ResourcePanel {
            state: octarium_ui_framework::encode_panel_state(&peer_payload),
            focus: cx.focus_handle(),
        });
        let peer = gpui_kit::component::dock::panel_handle(peer);
        dock.insert(peer_payload.key(), peer.clone(), None, window, cx)
            .unwrap();
        area.update(cx, |area, cx| {
            area.set_center(
                DockLayout::h_split()
                    .child(DockLayout::tabs().panel_view(view.clone(), cx), None)
                    .child(DockLayout::tabs().panel_view(peer, cx), None),
                window,
                cx,
            )
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        click_close(window, ("workspace-tab-close", panel.entity_id()), cx);
    });
    let request = events.lock().unwrap()[0].clone();
    cx.update(|window, cx| {
        assert!(dock.is_current_request(&request, cx));
        let origin = request.group.expect("actual mounted origin group");
        assert_eq!(
            area.read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(request.panel),
            Some(origin)
        );
        let destination = {
            let tree = area.read(cx).layout(DockPlacement::Center).unwrap();
            tree.node_ids()
                .into_iter()
                .find(|node| {
                    *node != origin
                        && matches!(tree.find_node(*node).unwrap().kind(), PaneRef::Tabs { .. })
                })
                .unwrap()
        };
        area.update(cx, |area, cx| {
            area.move_panel(
                request.panel,
                InsertTarget::Tabs {
                    node: destination,
                    ix: None,
                    activate: true,
                },
                window,
                cx,
            );
        });
        assert_ne!(origin, destination);
        assert_eq!(
            area.read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(request.panel),
            Some(destination)
        );
        assert!(dock.is_current_request(&request, cx));
        assert!(Arc::ptr_eq(
            &view,
            area.read(cx).panel(request.panel).unwrap()
        ));
        assert!(dock.remove_accepted_registered(&request, window, cx));
        assert!(area.read(cx).panel(request.panel).is_none());
        assert!(dock.registry.get(&payload.key()).is_none());
        assert!(!dock.remove_accepted_registered(&request, window, cx));
        let rewrapped = crate::dock::presentation::panel_view(
            panel.clone(),
            Some(payload.key()),
            "Close".into(),
            Arc::new(|_, _, _| {}),
        );
        dock.insert(payload.key(), rewrapped.clone(), None, window, cx)
            .unwrap();
        let before = serde_json::to_value(dock.capture(cx)).unwrap();
        assert!(!dock.is_current_request(&request, cx));
        assert!(!dock.remove_accepted_registered(&request, window, cx));
        assert_eq!(before, serde_json::to_value(dock.capture(cx)).unwrap());
        assert!(Arc::ptr_eq(
            &rewrapped,
            area.read(cx).panel(request.panel).unwrap()
        ));
        assert!(Arc::ptr_eq(
            &rewrapped,
            dock.registry.get(&payload.key()).unwrap()
        ));
        assert!(dock.remove_accepted(&payload.key(), panel, window, cx));
        let replacement = cx.new(|cx| ResourcePanel {
            state: octarium_ui_framework::encode_panel_state(&payload),
            focus: cx.focus_handle(),
        });
        let replacement = gpui_kit::component::dock::panel_handle(replacement);
        dock.insert(payload.key(), replacement.clone(), None, window, cx)
            .unwrap();
        assert!(!dock.remove_accepted_registered(&request, window, cx));
        assert!(Arc::ptr_eq(
            &replacement,
            dock.registry.get(&payload.key()).unwrap()
        ));
        assert!(Arc::ptr_eq(
            &replacement,
            area.read(cx).panel(replacement.panel_id(cx)).unwrap()
        ));
    });
}
