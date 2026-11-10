//! Live restore reuses the exact retained entities and rejects mismatched panels.
use gpui_kit::{
    TestAppContext,
    component::dock::{DockArea, DockPlacement, PanelInfo, PanelState},
};

use crate::registration::PanelRegistry;

#[gpui_kit::test]
fn repeated_live_restore_retains_identical_future_entities(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("identity-test", Some(1), window, cx));
    let leaf = PanelState {
        panel_name: "FuturePanel".into(),
        children: vec![],
        info: PanelInfo::Panel(serde_json::json!({"kind":"future","id":"retained"})),
    };
    let state = PanelState {
        panel_name: "TabPanel".into(),
        children: vec![leaf.clone(), leaf],
        info: PanelInfo::Tabs { active_index: 1 },
    };
    let mut registry = PanelRegistry::default();
    cx.update(|window, cx| {
        let layout = registry.restore(&state, cx).unwrap();
        area.update(cx, |area, cx| area.set_center(layout, window, cx));
    });
    let before = cx.read(|cx| {
        let area = area.read(cx);
        area.layout(DockPlacement::Center)
            .unwrap()
            .panels()
            .map(|id| (id, area.panel(id).unwrap().focus_handle(cx)))
            .collect::<Vec<_>>()
    });
    assert_eq!(before.len(), 2);
    assert_ne!(before[0].0, before[1].0);
    cx.update(|window, cx| {
        use gpui_kit::AppContext as _;
        let key = octarium_domain::workspace::WorkspaceTabKey::session(
            octarium_domain::SessionId::new("wrong-target"),
        );
        let saved = area.read(cx).dump(cx);
        let wrong = cx.new(|cx| crate::registration::placeholder::PlaceholderPanel {
            state: state.children[0].clone(),
            focus_handle: cx.focus_handle(),
        });
        assert!(
            registry
                .register_in_live_layout(key.clone(), std::sync::Arc::new(wrong), &area, window, cx)
                .is_err()
        );
        assert!(registry.get(&key).is_none());
        assert_eq!(
            serde_json::to_value(saved).unwrap(),
            serde_json::to_value(area.read(cx).dump(cx)).unwrap()
        );
        let known = octarium_ui_framework::encode_panel_state(
            &octarium_domain::workspace::WorkspacePanelPayload::Session(
                octarium_domain::SessionId::new("different-session"),
            ),
        );
        let mut malformed = known.clone();
        malformed.children.push(state.children[0].clone());
        for invalid in [known, malformed] {
            let saved = serde_json::to_value(area.read(cx).dump(cx)).unwrap();
            let wrong = cx.new(|cx| crate::registration::placeholder::PlaceholderPanel {
                state: invalid,
                focus_handle: cx.focus_handle(),
            });
            assert!(
                registry
                    .register_in_live_layout(
                        key.clone(),
                        std::sync::Arc::new(wrong),
                        &area,
                        window,
                        cx
                    )
                    .is_err()
            );
            assert!(registry.get(&key).is_none());
            assert_eq!(saved, serde_json::to_value(area.read(cx).dump(cx)).unwrap());
        }
    });
    for _ in 0..2 {
        cx.update(|window, cx| {
            let layout = registry.restore_live(&area, cx).unwrap();
            area.update(cx, |area, cx| area.set_center(layout, window, cx));
        });
        cx.read(|cx| {
            let area = area.read(cx);
            let after = area
                .layout(DockPlacement::Center)
                .unwrap()
                .panels()
                .map(|id| (id, area.panel(id).unwrap().focus_handle(cx)))
                .collect::<Vec<_>>();
            assert_eq!(before, after);
            assert_eq!(
                area.dump(cx).center.children[0].info,
                PanelInfo::Tabs { active_index: 1 }
            );
        });
    }
}
