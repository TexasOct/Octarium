use super::center_tabs_node;
use gpui_kit::component::dock::{
    BasePanel, DockArea, DockLayout, DockPlacement, Panel, PanelEvent,
};
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render,
    TestAppContext, Window, div,
};

struct Page(FocusHandle);
impl EventEmitter<PanelEvent> for Page {}
impl Focusable for Page {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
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
        "StripSample"
    }
}
impl Panel for Page {}

struct Host(Entity<DockArea>);
impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Only a center that is one tab group has a row a host can draw: a split
/// center has several, and each pane keeps its own inside the dock.
#[gpui_kit::test]
fn only_a_single_group_center_has_one_root_row(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (host, cx) = cx.add_window_view(|window, cx| {
        Host(cx.new(|cx| DockArea::new("strip-sample", None, window, cx)))
    });

    cx.update(|window, cx| {
        let area = host.read(cx).0.clone();
        let (single, split) = (
            DockLayout::tabs().panel(cx.new(|cx| Page(cx.focus_handle()))),
            DockLayout::h_split()
                .child(
                    DockLayout::tabs().panel(cx.new(|cx| Page(cx.focus_handle()))),
                    None,
                )
                .child(
                    DockLayout::tabs().panel(cx.new(|cx| Page(cx.focus_handle()))),
                    None,
                ),
        );
        area.update(cx, |area, cx| area.set_center(single, window, cx));
        assert!(
            center_tabs_node(area.read(cx)).is_some(),
            "a one-group center has exactly one root row"
        );
        area.update(cx, |area, cx| area.set_center(split, window, cx));
        assert!(
            center_tabs_node(area.read(cx)).is_none(),
            "a split center has no single root row to host"
        );
        assert!(area.read(cx).layout(DockPlacement::Center).is_some());
    });
}
