//! Terminal slot readback from the live center tree.
use gpui_kit::{
    TestAppContext,
    component::dock::{DockArea, PanelInfo, PanelState},
};

use crate::dock::WorkspaceDockHandle;

#[gpui_kit::test]
fn terminal_slots_read_live_center_and_original_restore_flags(cx: &mut TestAppContext) {
    use gpui_kit::{
        component::dock::{DockPlacement, DockState},
        test::TestWindowExt as _,
    };
    use octarium_domain::workspace::{WorkspacePanelPayload, WorkspaceTerminalId};
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("terminal-slots", Some(1), window, cx)
            .with_renderer(gpui_kit::component::dock::DockSkin::new(cx))
    });
    let dock = WorkspaceDockHandle::from_area(area.clone());
    let ids: Vec<_> = ["a", "b", "c", "d"]
        .into_iter()
        .map(|id| WorkspaceTerminalId::parse(id).unwrap())
        .collect();
    let leaves: Vec<_> = ids
        .iter()
        .map(|id| {
            octarium_ui_framework::encode_panel_state(&WorkspacePanelPayload::Terminal(id.clone()))
        })
        .collect();
    let future = PanelState {
        panel_name: "FutureTerminal".into(),
        children: vec![],
        info: PanelInfo::Panel(
            serde_json::json!({"kind":"future-v99","id":"raw-中文","path":"future/raw"}),
        ),
    };
    let tabs = |children, active_index| PanelState {
        panel_name: "TabPanel".into(),
        children,
        info: PanelInfo::Tabs { active_index },
    };
    cx.update(|window, cx| {
        let mut state = dock.capture(cx);
        state.center = PanelState {
            panel_name: "StackPanel".into(),
            children: vec![
                tabs(
                    vec![leaves[0].clone(), leaves[1].clone(), future.clone()],
                    1,
                ),
                tabs(vec![leaves[2].clone(), leaves[3].clone()], 0),
            ],
            info: PanelInfo::Stack {
                sizes: vec![gpui_kit::px(300.), gpui_kit::px(400.)],
                axis: 0,
            },
        };
        dock.restore(&state, window, cx).unwrap();
        window.render_frame(cx);
        let expected = std::collections::HashMap::from([
            (ids[0].clone(), false),
            (ids[1].clone(), true),
            (ids[2].clone(), true),
            (ids[3].clone(), false),
        ]);
        assert_eq!(dock.terminal_slots(cx), expected);
        let saved = dock.capture(cx);
        assert_eq!(saved.center.children[0].children[2], future);
        dock.restore(&saved, window, cx).unwrap();
        window.render_frame(cx);
        assert_eq!(dock.terminal_slots(cx), expected);
        assert_eq!(dock.capture(cx).center.children[0].children[2], future);
        let first = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .panels()
            .next()
            .unwrap();
        area.update(cx, |area, cx| area.select_panel(first, window, cx));
        assert_eq!(
            dock.terminal_slots(cx),
            std::collections::HashMap::from([
                (ids[0].clone(), true),
                (ids[1].clone(), false),
                (ids[2].clone(), true),
                (ids[3].clone(), false)
            ])
        );

        // The original readback accepts arbitrary captured wire states;
        // strict restore separately rejects duplicates and side layouts.
        let mut wire = saved;
        wire.center.children[1].children[1] = leaves[1].clone();
        wire.left_dock = Some(DockState::new(
            tabs(vec![leaves[3].clone()], 0),
            DockPlacement::Left,
            gpui_kit::px(100.),
            true,
        ));
        let slots = crate::dock::terminal_slots_from_state(&wire);
        assert_eq!(slots.get(&ids[1]), Some(&false)); // last occurrence wins
        assert!(!slots.contains_key(&ids[3])); // sides ignored
        // Active status propagates through every enclosing tab node.
        wire.center = tabs(vec![wire.center, tabs(vec![future], 0)], 1);
        assert!(
            crate::dock::terminal_slots_from_state(&wire)
                .values()
                .all(|active| !active)
        );
    });
}
