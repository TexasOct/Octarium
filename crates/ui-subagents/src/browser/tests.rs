use std::rc::Rc;

use gpui_kit::{
    AppContext as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window,
    div, px, test::TestWindowExt as _,
};

use super::SubagentsBrowser;
use crate::WorkspaceBrowserActions;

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
    use gpui_kit::point;

    use crate::SubagentPlacement;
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

#[gpui_kit::test]
fn browser_inset_scope_contains_long_title_and_keeps_owner_callbacks(cx: &mut TestAppContext) {
    use std::cell::RefCell;

    use gpui_kit::component::select::SelectEvent;
    use minipi_domain::SessionId;

    use crate::{ConversationSource, SubagentPlacement};

    crate::test_support::app::init_themed_app(cx);
    let placements = Rc::new(RefCell::new(Vec::new()));
    let closed = Rc::new(RefCell::new(0));
    let hydrated = Rc::new(RefCell::new(Vec::new()));
    let saved = Rc::new(RefCell::new(None));
    let capture = saved.clone();
    let places = placements.clone();
    let closes = closed.clone();
    let scopes = hydrated.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let browser = cx.new(|cx| {
            SubagentsBrowser::new(
                None,
                WorkspaceBrowserActions {
                    hydrate: Rc::new(move |scope, _, _| scopes.borrow_mut().push(scope)),
                    place: Rc::new(move |placement, _, _| places.borrow_mut().push(placement)),
                    close: Rc::new(move |_, _| *closes.borrow_mut() += 1),
                },
                vec![],
                window,
                cx,
            )
        });
        *capture.borrow_mut() = Some(browser.clone());
        gpui_kit::component::Root::new(cx.new(|_| Host(browser)), window, cx)
    });
    let browser = saved.borrow_mut().take().unwrap();
    let scope = SessionId::new("long-scope");
    for populated in [false, true] {
        for width in [180., 260.] {
            cx.simulate_resize(gpui_kit::size(px(width), px(600.)));
            cx.update(|window, cx| {
                browser.update(cx, |browser, cx| {
                    browser.update_sources(
                        if populated {
                            vec![ConversationSource {
                                id: scope.clone(),
                                title:
                                    "很长的会话名称 — a deliberately extended conversation title"
                                        .into(),
                                surface: None,
                                loading: false,
                            }]
                        } else {
                            vec![]
                        },
                        window,
                        cx,
                    );
                    if populated {
                        let selector = browser.selector.clone();
                        selector.update(cx, |_, cx| {
                            cx.emit(SelectEvent::Confirm(Some(Some(scope.clone()))));
                        });
                    }
                });
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                let toolbar = window.find("sa-browser-toolbar").bounds();
                let selector = window.find("sa-conversation-selector").bounds();
                assert_eq!(selector.size.height, window.rem_size() * 2.25);
                let scope_bounds = window.find("sa-browser-scope").bounds();
                assert!(scope_bounds.left() > toolbar.left());
                assert_eq!(selector.left(), scope_bounds.left());
                assert!(selector.right() <= scope_bounds.right());
                assert!(scope_bounds.top() >= toolbar.top());
                assert!(scope_bounds.bottom() <= toolbar.bottom());
                let mut previous = scope_bounds.right();
                for id in ["sa-placement-menu", "sa-pane-close"] {
                    let bounds = window.find(id).bounds();
                    assert!(bounds.left() >= previous, "{id} overlaps prior control");
                    assert!(bounds.right() <= toolbar.right(), "{id} escapes toolbar");
                    previous = bounds.right();
                }
                assert!(selector.size.width > px(20.));
                assert!(window.try_find("sa-browser-tab-card").is_none());
            });
        }
    }
    assert_eq!(
        browser.read_with(cx, |browser, _| browser.scope().cloned()),
        Some(scope.clone())
    );
    assert!(hydrated.borrow().contains(&Some(scope)));
    for index in [1usize, 0usize] {
        cx.update(|window, cx| window.click("sa-placement-menu", cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, cx| window.within("popup-menu").click(index, cx));
    }
    cx.update(|window, cx| window.click("sa-pane-close", cx));
    assert_eq!(
        *placements.borrow(),
        [SubagentPlacement::Sidebar, SubagentPlacement::Dock]
    );
    assert_eq!(*closed.borrow(), 1);
}
