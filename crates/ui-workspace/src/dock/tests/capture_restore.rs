//! Capture, rebuild and invalid restore over the retained Dock area.
use crate::dock::WorkspaceDockHandle;
use gpui_kit::TestAppContext;
use gpui_kit::component::dock::{DockArea, PanelInfo, PanelState};

#[gpui_kit::test]
fn retained_capture_rebuild_and_invalid_restore(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("handle-test", Some(1), window, cx));
    let handle = WorkspaceDockHandle::from_area(area.clone());
    cx.update(|window, cx| {
        let mut saved = handle.capture(cx);
        saved.center = PanelState {
            panel_name: "TabPanel".into(),
            children: vec![PanelState {
                panel_name: "FuturePanel".into(),
                children: vec![],
                info: PanelInfo::Panel(serde_json::json!({"kind":"future","id":"exact"})),
            }],
            info: PanelInfo::Tabs { active_index: 0 },
        };
        handle.restore(&saved, window, cx).unwrap();
        let before = handle.capture(cx);
        let id = area
            .read(cx)
            .layout(gpui_kit::component::dock::DockPlacement::Center)
            .unwrap()
            .panels()
            .next()
            .unwrap();
        let focus = area.read(cx).panel(id).unwrap().focus_handle(cx);
        handle.rebuild(window, cx).unwrap();
        assert_eq!(focus, area.read(cx).panel(id).unwrap().focus_handle(cx));
        assert_eq!(
            serde_json::to_value(&before).unwrap(),
            serde_json::to_value(handle.capture(cx)).unwrap()
        );
        saved.version = Some(99);
        assert!(handle.restore(&saved, window, cx).is_err());
        assert_eq!(
            serde_json::to_value(before).unwrap(),
            serde_json::to_value(handle.capture(cx)).unwrap()
        );
        let _mounted = handle.mount();
    });
}
