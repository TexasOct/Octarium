use super::super::{PANE_CARD_INSET, ShellAction};
use super::support::{Child, bare_shell, shell};
use gpui_kit::component::StyledExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, TestSupportExt as _, Window, div,
};
use std::{cell::RefCell, rc::Rc};

struct Tabs;
impl Render for Tabs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("fixture-center-tabs")
            .test_support()
            .h_flex()
            .flex_1()
            .min_w_0()
            .child(div().child("tab"))
    }
}

#[gpui_kit::test]
fn the_workspace_heading_keeps_tabs_between_drag_region_and_controls(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx, None);
    view.update(cx, |view, cx| {
        view.set_center_tabs(Some(cx.new(|_| Tabs).into()), cx)
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(900.)));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| {
        assert!(
            window.try_find("open-subagents").is_none(),
            "no selected session means no launcher"
        );
        let band = window.find("conversation-pane-heading").bounds();
        let card = window.find("conversation-chrome").bounds();
        assert_eq!(card.size.height, crate::chrome::MAIN_CHROME_HEIGHT);
        assert_eq!(card.top(), band.top());
        assert_eq!(card.left() - band.left(), PANE_CARD_INSET);
        assert_eq!(card.left(), window.find("workspace-window").bounds().left());
        assert_eq!(
            card.right(),
            window.find("workspace-window").bounds().right()
        );
        // The tab row is inside the card, between the drag region and the
        // controls that follow it: the row is the card's elastic middle.
        let drag = window.find("conversation-window-drag-region").bounds();
        let tabs = window.find("fixture-center-tabs").bounds();
        let files = window.find("toggle-workspace-files").bounds();
        assert!(drag.top() >= card.top() && drag.bottom() <= card.bottom());
        assert!(tabs.top() >= card.top() && tabs.bottom() <= card.bottom());
        assert!(
            drag.right() <= tabs.left(),
            "the row starts after the drag region: {drag:?} {tabs:?}"
        );
        assert!(
            tabs.right() <= files.left(),
            "the right controls follow the row: {tabs:?} {files:?}"
        );
        assert!(card.left() <= drag.left() && files.right() <= card.right());
    });
}

#[gpui_kit::test]
fn the_band_actions_emit_the_hosts_own_requests(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    view.update(cx, |view, cx| {
        view.set_subagents_drawer(Some(browser.into()), cx)
    });
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, action: &ShellAction, _| {
            sink.borrow_mut().push(action.clone())
        })
    });
    cx.update(|window, cx| window.render_frame(cx));
    for (id, expected) in [
        ("open-settings", "OpenSettings"),
        ("toggle-sessions", "ToggleSessions"),
        ("drawer-menu-files", "SelectDrawer(Files)"),
        ("drawer-menu-subagents", "SelectDrawer(Subagents)"),
        // Last: this one closes the drawer the two segments live in.
        ("toggle-workspace-files", "ToggleWorkspace"),
    ] {
        events.borrow_mut().clear();
        cx.update(|window, cx| window.click(id, cx));
        let seen = format!("{:?}", events.borrow());
        assert!(
            seen.contains(expected),
            "clicking {id} must report {expected}: {seen}"
        );
    }
}
