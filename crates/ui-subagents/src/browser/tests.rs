use super::SubagentsBrowser;
use crate::WorkspaceBrowserActions;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window,
    div, px,
};
use std::rc::Rc;

struct Host(gpui_kit::Entity<SubagentsBrowser>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

#[gpui_kit::test]
fn sidebar_split_cards_stack_in_one_column_with_the_pane_gutter(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let actions = WorkspaceBrowserActions {
            hydrate: Rc::new(|_, _, _| {}),
            place: Rc::new(|_, _, _| {}),
            close: Rc::new(|_, _| {}),
        };
        let browser = cx.new(|cx| {
            SubagentsBrowser::new(
                minipi_domain::SessionId::new("fixture"),
                actions,
                Vec::new(),
                window,
                cx,
            )
            .with_split_cards()
        });
        Host(browser)
    });
    cx.simulate_resize(gpui_kit::size(px(420.), px(700.)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let tab = window.find("sa-browser-tab-card").bounds();
        let content = window.find("sa-browser-content-card").bounds();
        assert_eq!(tab.left(), content.left(), "both cards share the column");
        assert_eq!(tab.size.width, content.size.width);
        assert_eq!(
            content.top() - tab.bottom(),
            minipi_ui_theme::spacing::SM,
            "the panes' gutter separates the tab card from the content card"
        );
        assert!(content.size.height > tab.size.height);
    });
}
#[gpui_kit::test]
fn workspace_browser_keeps_source_and_scroll_when_placement_and_sources_change(
    cx: &mut TestAppContext,
) {
    use crate::SubagentPlacement;
    use gpui_kit::point;
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let actions = WorkspaceBrowserActions {
            hydrate: Rc::new(|_, _, _| {}),
            place: Rc::new(|_, _, _| {}),
            close: Rc::new(|_, _| {}),
        };
        Host(cx.new(|cx| SubagentsBrowser::new(None, actions, vec![], window, cx)))
    });
    cx.update(|window, cx| {
        // A retained workspace browser owns the All-conversations scroll;
        // moving its host never constructs a second handle or source choice.
        let actions = WorkspaceBrowserActions {
            hydrate: Rc::new(|_, _, _| {}),
            place: Rc::new(|_, _, _| {}),
            close: Rc::new(|_, _| {}),
        };
        let browser = cx.new(|cx| SubagentsBrowser::new(None, actions, vec![], window, cx));
        browser.update(cx, |browser, cx| {
            let offset = point(px(0.), px(-48.));
            browser.scroll.set_offset(offset);
            for placement in [SubagentPlacement::Sidebar, SubagentPlacement::Dock] {
                browser.set_placement(placement, cx);
                browser.update_sources(vec![], window, cx);
                assert_eq!(browser.scroll.offset(), offset);
                assert_eq!(browser.scope(), None);
            }
            let selected = minipi_domain::SessionId::new("chosen-source");
            browser.select_scope(Some(selected.clone()), cx);
            browser.set_placement(SubagentPlacement::Sidebar, cx);
            assert_eq!(browser.scope(), Some(&selected));
            assert_eq!(browser.scroll.offset(), offset);
        });
    });
}
