//! Idempotent insertion keeps the original registered entity.
use crate::dock::WorkspaceDockHandle;
use gpui_kit::TestAppContext;
use gpui_kit::component::dock::DockArea;

use super::support::ResourcePanel;

#[gpui_kit::test]
fn insertion_mounts_once_and_duplicate_retains_entity(cx: &mut TestAppContext) {
    use gpui_kit::AppContext as _;
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| DockArea::new("insert", Some(1), window, cx));
    let mut handle = WorkspaceDockHandle::from_area(area.clone());
    cx.update(|window, cx| {
        let payload = minipi_domain::workspace::WorkspacePanelPayload::Session(
            minipi_domain::SessionId::new("new"),
        );
        let panel = cx.new(|cx| ResourcePanel {
            state: minipi_ui_framework::encode_panel_state(&payload),
            focus: cx.focus_handle(),
        });
        let id = panel.entity_id().into();
        let view = gpui_kit::component::dock::panel_handle(panel.clone());
        assert!(
            handle
                .insert(payload.key(), view.clone(), None, window, cx)
                .unwrap()
        );
        assert!(
            !handle
                .insert(payload.key(), view.clone(), None, window, cx)
                .unwrap()
        );
        assert!(area.read(cx).panel(id).is_some());
        assert_eq!(handle.capture(cx).center.children[0].children.len(), 1);
        area.update(cx, |area, cx| {
            area.set_center(gpui_kit::component::dock::DockLayout::h_split(), window, cx)
        });
        assert!(
            handle
                .insert(payload.key(), view.clone(), None, window, cx)
                .unwrap()
        );
        assert!(std::sync::Arc::ptr_eq(
            &view,
            area.read(cx).panel(id).unwrap()
        ));
        assert!(handle.remove_accepted(&payload.key(), panel.clone(), window, cx));
        assert!(area.read(cx).panel(id).is_none());
        assert!(!handle.remove_accepted(&payload.key(), panel, window, cx));
        assert!(
            handle
                .insert(payload.key(), view, None, window, cx)
                .unwrap()
        );
    });
}
