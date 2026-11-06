//! Saved unavailable leaves close by their exact mounted identity.
use gpui_kit::{TestAppContext, component::dock::PanelState};

use super::support::click_close;
use crate::dock::WorkspaceDockHandle;

#[gpui_kit::test]
fn unavailable_saved_keys_per_name_locale_and_identity_preflight(cx: &mut TestAppContext) {
    use std::sync::{Arc, Mutex};

    use gpui_kit::{
        component::dock::{DockPlacement, InsertTarget, PaneRef, PanelInfo},
        test::TestWindowExt as _,
    };

    use crate::dock::presentation::{PlaceholderPresentation, PresentationLabels};
    fn formatter(
        locale: crate::domain::settings::locale::SupportedLocale,
    ) -> Arc<crate::dock::presentation::UnavailableTitleFormatter> {
        Arc::new(move |name| {
            crate::i18n::I18n::new(locale)
                .tr(
                    crate::i18n::message::MessageId::WorkspacePanelUnavailable,
                    &[("panel", crate::i18n::message::UiValue::Text(name.into()))],
                )
                .into()
        })
    }
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::register_themes(cx);
    });
    let labels = PresentationLabels::new("Close".into(), None);
    labels.update_formatter(
        "Close".into(),
        formatter(crate::domain::settings::locale::SupportedLocale::EnUs),
    );
    let targets = crate::dock::presentation::MaterialCloseTargets::default();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let sink = requests.clone();
    let config = PlaceholderPresentation {
        labels: labels.clone(),
        close_targets: targets.clone(),
        sink: Arc::new(move |request, _, _| sink.lock().unwrap().push(request)),
    };
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = captured.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let area = crate::dock::material::material_area_with_close_targets(
            crate::dock::MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
            targets,
            window,
            cx,
        );
        *slot.borrow_mut() = Some(area.clone());
        gpui_kit::component::Root::new(area, window, cx)
    });
    let area = captured.borrow_mut().take().unwrap();
    let mut dock = WorkspaceDockHandle::from_area_with_placeholders(area.clone(), config);
    let session = octarium_domain::workspace::WorkspacePanelPayload::Session(
        octarium_domain::SessionId::new("pending"),
    );
    let file = octarium_domain::workspace::WorkspacePanelPayload::File(
        octarium_domain::workspace::WorkspaceFileId::new("pending.rs").unwrap(),
    );
    let future = |name: &str| PanelState {
        panel_name: name.into(),
        children: vec![],
        info: PanelInfo::Panel(
            serde_json::json!({"kind":"future-v99","id":"未来 中文","path":"future/raw"}),
        ),
    };
    let leaves = vec![
        octarium_ui_framework::encode_panel_state(&session),
        octarium_ui_framework::encode_panel_state(&file),
        future("First 中文"),
        future("Second 😀"),
    ];
    let mut saved = cx.read(|cx| dock.capture(cx));
    saved.center = PanelState {
        panel_name: "StackPanel".into(),
        children: leaves
            .chunks(2)
            .map(|children| PanelState {
                panel_name: "TabPanel".into(),
                children: children.to_vec(),
                info: PanelInfo::Tabs { active_index: 0 },
            })
            .collect(),
        info: PanelInfo::Stack {
            sizes: vec![gpui_kit::px(400.), gpui_kit::px(500.)],
            axis: 0,
        },
    };
    cx.update(|window, cx| dock.restore(&saved, window, cx).unwrap());
    cx.run_until_parked();
    let views = cx.read(|cx| {
        let area = area.read(cx);
        area.layout(DockPlacement::Center)
            .unwrap()
            .panels()
            .map(|id| area.panel(id).unwrap().clone())
            .collect::<Vec<_>>()
    });
    let focuses = cx.read(|cx| {
        views
            .iter()
            .map(|view| view.focus_handle(cx))
            .collect::<Vec<_>>()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        for (view, leaf) in views.iter().zip(&leaves) {
            assert_eq!(
                window
                    .find(("workspace-unavailable-title", view.view().entity_id()))
                    .value(),
                Some(format!("Unavailable: {}", leaf.panel_name).as_str())
            );
        }
        labels.update_formatter(
            "关闭".into(),
            formatter(crate::domain::settings::locale::SupportedLocale::ZhCn),
        );
        window.render_frame(cx);
        for (view, leaf) in views.iter().zip(&leaves) {
            assert_eq!(
                window
                    .find(("workspace-unavailable-title", view.view().entity_id()))
                    .value(),
                Some(format!("不可用：{}", leaf.panel_name).as_str())
            );
            assert_eq!(view.dump(cx), *leaf);
            click_close(window, ("workspace-tab-close", view.view().entity_id()), cx);
        }
    });
    cx.run_until_parked();
    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 4);
    assert_eq!(
        requests
            .iter()
            .map(|request| request.unavailable_saved_key().cloned())
            .collect::<Vec<_>>(),
        vec![Some(session.key()), Some(file.key()), None, None]
    );
    cx.update(|window, cx| {
        for (ix, request) in requests.iter().enumerate() {
            assert!(request.key.is_none() && request.is_unavailable());
            assert!(dock.is_current_request(request, cx));
            assert_eq!(focuses[ix], views[ix].focus_handle(cx));
        }
        let destination = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .node_ids()
            .into_iter()
            .find(|node| {
                matches!(
                    area.read(cx)
                        .layout(DockPlacement::Center)
                        .unwrap()
                        .find_node(*node)
                        .unwrap()
                        .kind(),
                    PaneRef::Tabs { .. }
                )
            })
            .unwrap();
        area.update(cx, |area, cx| {
            area.move_panel(
                requests[2].panel,
                InsertTarget::Tabs {
                    node: destination,
                    ix: None,
                    activate: false,
                },
                window,
                cx,
            );
        });
        assert!(dock.is_current_request(&requests[2], cx));
        assert!(dock.remove_accepted_unavailable(&requests[0], window, cx));
        assert!(!dock.is_current_request(&requests[0], cx));
        dock.restore(&saved, window, cx).unwrap();
        for request in &requests {
            assert!(!dock.is_current_request(request, cx));
        }
    });
}

#[gpui_kit::test]
fn restored_duplicate_unavailable_close_preserves_exact_target(cx: &mut TestAppContext) {
    use std::sync::{Arc, Mutex};

    use gpui_kit::{
        component::dock::{DockPlacement, PanelInfo},
        test::TestWindowExt as _,
    };
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::register_themes(cx);
    });
    let targets = crate::dock::presentation::MaterialCloseTargets::default();
    let labels = crate::dock::presentation::PresentationLabels::new(
        "Close".into(),
        Some("Unavailable Future 中文".into()),
    );
    let requests = Arc::new(Mutex::new(Vec::new()));
    let sink = requests.clone();
    let scopes = Arc::new(Mutex::new(Vec::new()));
    let captured_scopes = scopes.clone();
    let acquired_scope = "workspace/acquisition-1";
    let config = crate::dock::presentation::PlaceholderPresentation {
        labels: labels.clone(),
        close_targets: targets.clone(),
        sink: Arc::new(move |request, _, _| {
            captured_scopes.lock().unwrap().push(acquired_scope);
            sink.lock().unwrap().push(request);
        }),
    };
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = captured.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let area = crate::dock::material::material_area_with_close_targets(
            crate::dock::MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
            targets,
            window,
            cx,
        );
        *slot.borrow_mut() = Some(area.clone());
        gpui_kit::component::Root::new(area, window, cx)
    });
    let area = captured.borrow_mut().take().unwrap();
    let mut dock = WorkspaceDockHandle::from_area_with_placeholders(area.clone(), config);
    let mut saved = cx.read(|cx| dock.capture(cx));
    let future = PanelState {
        panel_name: "Future 中文".into(),
        children: vec![],
        info: PanelInfo::Panel(
            serde_json::json!({"kind":"future-v99","id":"重复 中文","path":"future/raw"}),
        ),
    };
    saved.center = PanelState {
        panel_name: "TabPanel".into(),
        children: vec![future.clone(), future],
        info: PanelInfo::Tabs { active_index: 1 },
    };
    cx.update(|window, cx| dock.restore(&saved, window, cx).unwrap());
    cx.run_until_parked();
    let (first, second, focus, original) = cx.read(|cx| {
        let tree = area.read(cx).layout(DockPlacement::Center).unwrap();
        let ids: Vec<_> = tree.panels().collect();
        assert_ne!(ids[0], ids[1]);
        let first = area.read(cx).panel(ids[0]).unwrap().clone();
        (
            first.clone(),
            area.read(cx).panel(ids[1]).unwrap().clone(),
            first.focus_handle(cx),
            dock.capture(cx),
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let id = first.view().entity_id();
        assert_eq!(
            window.find(("workspace-unavailable-title", id)).value(),
            Some("Unavailable Future 中文")
        );
        labels.update("Fermer".into(), Some("Indisponible 中文".into()));
        window.render_frame(cx);
        assert_eq!(
            window.find(("workspace-unavailable-title", id)).value(),
            Some("Indisponible 中文")
        );
        assert_eq!(
            window.find(("workspace-tab-close", id)).label(),
            Some("Fermer")
        );
        click_close(window, ("workspace-tab-close", id), cx);
    });
    cx.run_until_parked();
    let request = requests.lock().unwrap()[0].clone();
    assert_eq!(*scopes.lock().unwrap(), vec!["workspace/acquisition-1"]);
    assert!(request.key.is_none());
    assert!(request.group.is_some());
    cx.update(|window, cx| {
        assert_eq!(request.panel, first.panel_id(cx));
        assert!(Arc::ptr_eq(
            &first,
            area.read(cx).panel(request.panel).unwrap()
        ));
        assert_eq!(focus, first.focus_handle(cx));
        assert_eq!(
            serde_json::to_vec(&original).unwrap(),
            serde_json::to_vec(&dock.capture(cx)).unwrap()
        );
        assert!(dock.remove_accepted_unavailable(&request, window, cx));
        assert!(area.read(cx).panel(first.panel_id(cx)).is_none());
        assert!(Arc::ptr_eq(
            &second,
            area.read(cx).panel(second.panel_id(cx)).unwrap()
        ));
        assert!(!dock.remove_accepted_unavailable(&request, window, cx));
        dock.restore(&saved, window, cx).unwrap();
        assert!(!dock.remove_accepted_unavailable(&request, window, cx));
        window.render_frame(cx);
        assert_eq!(
            serde_json::to_vec(&original).unwrap(),
            serde_json::to_vec(&dock.capture(cx)).unwrap()
        );
    });
}
