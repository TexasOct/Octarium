//! Late registration rebuilds the live tree without reordering retained views.
use crate::registration::PanelRegistry;
use gpui_kit::TestAppContext;
use gpui_kit::component::dock::{DockArea, DockPlacement, PanelInfo, PanelState};

#[gpui_kit::test]
fn late_registration_preserves_pointer_reorder(cx: &mut TestAppContext) {
    use gpui_kit::AppContext as _;
    use gpui_kit::test::TestWindowExt as _;
    use minipi_domain::{
        SessionId,
        workspace::{WorkspacePanelPayload, WorkspaceTabKey},
    };
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("late-test", Some(1), window, cx)
            .with_renderer(gpui_kit::component::dock::DockSkin::new(cx))
    });
    let key = WorkspaceTabKey::session(SessionId::new("late"));
    let known = minipi_ui_framework::encode_panel_state(&WorkspacePanelPayload::Session(
        SessionId::new("late"),
    ));
    let future = PanelState {
        panel_name: "FuturePanel".into(),
        children: vec![],
        info: PanelInfo::Panel(serde_json::json!({"kind":"future","id":"same"})),
    };
    let peer_key = WorkspaceTabKey::session(SessionId::new("peer"));
    let peer_state = minipi_ui_framework::encode_panel_state(&WorkspacePanelPayload::Session(
        SessionId::new("peer"),
    ));
    let state = PanelState {
        panel_name: "TabPanel".into(),
        children: vec![known.clone(), future.clone(), future, peer_state.clone()],
        info: PanelInfo::Tabs { active_index: 2 },
    };
    let mut registry = PanelRegistry::default();
    let peer = cx.update(|_, cx| {
        let panel = cx.new(|cx| crate::registration::placeholder::PlaceholderPanel {
            state: peer_state,
            focus_handle: cx.focus_handle(),
        });
        gpui_kit::component::dock::panel_handle(panel)
    });
    assert!(registry.register(peer_key, peer.clone()));
    cx.update(|window, cx| {
        let layout = registry.restore(&state, cx).unwrap();
        area.update(cx, |area, cx| area.set_center(layout, window, cx));
        window.render_frame(cx);
    });
    let (from, to) = cx.update(|window, _cx| {
        let bar = window.within("tab-bar");
        (
            bar.find(0usize).bounds().center(),
            bar.find(2usize).bounds().center(),
        )
    });
    cx.update(|window, cx| window.drag(from, to, cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("tab-bar").click(3usize, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let focus = peer.focus_handle(cx);
        assert!(focus.is_focused(window));
        let before = area.read(cx).dump(cx);
        assert_ne!(before.center.children[0].children[0], known);
        let ids = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .panels()
            .collect::<Vec<_>>();
        let peers = ids
            .iter()
            .filter(|id| area.read(cx).panel(**id).unwrap().dump(cx) != known)
            .map(|id| area.read(cx).panel(*id).unwrap().clone())
            .collect::<Vec<_>>();
        let panel = cx.new(|cx| crate::registration::placeholder::PlaceholderPanel {
            state: known.clone(),
            focus_handle: cx.focus_handle(),
        });
        assert!(
            registry
                .register_in_live_layout(key, std::sync::Arc::new(panel), &area, window, cx)
                .unwrap()
        );
        window.render_frame(cx);
        assert!(focus.is_focused(window));
        assert!(std::sync::Arc::ptr_eq(
            &peer,
            area.read(cx).panel(peer.panel_id(cx)).unwrap()
        ));
        assert_eq!(
            serde_json::to_value(before).unwrap(),
            serde_json::to_value(area.read(cx).dump(cx)).unwrap()
        );
        for peer in peers {
            let id = peer.panel_id(cx);
            assert!(std::sync::Arc::ptr_eq(
                &peer,
                area.read(cx).panel(id).unwrap()
            ));
        }
    });
}
