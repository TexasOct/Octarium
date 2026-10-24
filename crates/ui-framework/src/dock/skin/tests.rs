use super::*;
use gpui_kit::component::dock::{BasePanel, DockLayout, Panel, PanelEvent};
use gpui_kit::{EventEmitter, FocusHandle, Focusable, TestAppContext};
struct Page(FocusHandle);
impl EventEmitter<PanelEvent> for Page {}
impl Focusable for Page {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
impl BasePanel for Page {
    fn panel_name(&self) -> &'static str {
        "SplitSample"
    }
}
impl Panel for Page {}
#[gpui_kit::test]
fn splitting_inactive_registration_preserves_identity_and_rejects_singleton_and_stale_group(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| DockArea::new("split-test", None, window, cx));
    cx.update(|window, cx| {
        for placement in [
            gpui_kit::component::Placement::Right,
            gpui_kit::component::Placement::Bottom,
        ] {
            let first = cx.new(|cx| Page(cx.focus_handle()));
            let second = cx.new(|cx| Page(cx.focus_handle()));
            let view = gpui_kit::component::dock::panel_handle(first.clone());
            let focus = view.focus_handle(cx);
            let id = view.panel_id(cx);
            area.update(cx, |area, cx| {
                area.set_center(
                    DockLayout::tabs()
                        .panel_view(view.clone(), cx)
                        .panel(second),
                    window,
                    cx,
                )
            });
            let origin = area
                .read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(id)
                .unwrap();
            split_registered(&area, &view, origin, placement, window, cx);
            let destination = area
                .read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(id)
                .unwrap();
            assert_ne!(origin, destination);
            assert!(Arc::ptr_eq(area.read(cx).panel(id).unwrap(), &view));
            assert_eq!(view.focus_handle(cx), focus);
            let before = area.read(cx).dump(cx);
            split_registered(&area, &view, origin, placement, window, cx);
            split_registered(&area, &view, destination, placement, window, cx);
            assert_eq!(area.read(cx).dump(cx), before);
        }
    });
}
