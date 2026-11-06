//! Live slot query follows the mounted tree, not the registry.
use gpui_kit::{
    TestAppContext,
    component::dock::{DockArea, PanelState},
};

use super::support::ResourcePanel;
use crate::dock::WorkspaceDockHandle;

#[gpui_kit::test]
fn slot_query_tracks_live_moved_placeholder_not_registry(cx: &mut TestAppContext) {
    use gpui_kit::{
        AppContext as _,
        component::dock::{DockLayout, DockPlacement, InsertTarget, PaneRef, PanelInfo},
    };
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| DockArea::new("slots", Some(1), window, cx));
    let mut dock = WorkspaceDockHandle::from_area(area.clone());
    cx.update(|window, cx| {
        let payload = octarium_domain::workspace::WorkspacePanelPayload::Session(
            octarium_domain::SessionId::new("saved"),
        );
        let key = payload.key();
        let state = octarium_ui_framework::encode_panel_state(&payload);
        let resource = cx.new(|cx| ResourcePanel {
            state: state.clone(),
            focus: cx.focus_handle(),
        });
        dock.insert(
            key.clone(),
            gpui_kit::component::dock::panel_handle(resource),
            None,
            window,
            cx,
        )
        .unwrap();
        assert!(dock.contains_slot(&key, cx));
        area.update(cx, |area, cx| {
            area.set_center(DockLayout::h_split(), window, cx)
        });
        assert!(!dock.contains_slot(&key, cx));
        // Restore with an empty registry: this is a saved placeholder, not
        // the resource retained by the first handle's registry.
        let fresh = WorkspaceDockHandle::from_area(area.clone());
        let mut saved = fresh.capture(cx);
        let future = PanelState {
            panel_name: "Future".into(),
            children: vec![],
            info: PanelInfo::Panel(
                serde_json::json!({"kind":"future-v99","id":"exact-future-中文","path":"future/raw"}),
            ),
        };
        saved.center = PanelState {
            panel_name: "StackPanel".into(),
            children: vec![
                PanelState {
                    panel_name: "TabPanel".into(),
                    children: vec![state],
                    info: PanelInfo::Tabs { active_index: 0 },
                },
                PanelState {
                    panel_name: "TabPanel".into(),
                    children: vec![future.clone()],
                    info: PanelInfo::Tabs { active_index: 0 },
                },
            ],
            info: PanelInfo::Stack {
                sizes: vec![gpui_kit::px(300.), gpui_kit::px(400.)],
                axis: 0,
            },
        };
        fresh.restore(&saved, window, cx).unwrap();
        assert!(dock.contains_slot(&key, cx));
        let (id, destination) = {
            let area = area.read(cx);
            let tree = area.layout(DockPlacement::Center).unwrap();
            let nodes: Vec<_> = tree
                .node_ids()
                .into_iter()
                .filter(|node| {
                    matches!(tree.find_node(*node).unwrap().kind(), PaneRef::Tabs { .. })
                })
                .collect();
            (tree.panels().next().unwrap(), nodes[1])
        };
        area.update(cx, |area, cx| {
            area.move_panel(
                id,
                InsertTarget::Tabs {
                    node: destination,
                    ix: None,
                    activate: true,
                },
                window,
                cx,
            );
        });
        assert!(dock.contains_slot(&key, cx));
        let moved = fresh.capture(cx);
        assert!(
            moved
                .center
                .children
                .iter()
                .flat_map(|tabs| &tabs.children)
                .any(|leaf| leaf == &future)
        );
        area.update(cx, |area, cx| {
            area.set_center(DockLayout::h_split(), window, cx)
        });
        assert!(!dock.contains_slot(&key, cx));
    });
}
