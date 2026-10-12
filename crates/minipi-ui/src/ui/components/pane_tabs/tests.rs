use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Root, StyledExt as _};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Element as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, RenderOnce as _, Role, Styled as _, TestAppContext,
    TestSupportExt as _, Window, accesskit, canvas, div, px, size,
};

use super::{pane_header, pane_tab, pane_tab_icon, pane_tabs};

struct Probe {
    selected: usize,
    activations: Rc<Cell<usize>>,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = pane_tabs("capabilities");
        for (ix, name, icon) in [(0, "Files", IconName::Files), (1, "Agents", IconName::Bot)] {
            let activations = self.activations.clone();
            tabs = tabs.child(
                pane_tab(ix, name, cx)
                    .selected(self.selected == ix)
                    .set_position(ix + 1, 2)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        activations.set(activations.get() + 1);
                        view.selected = ix;
                        cx.notify();
                    }))
                    .child(pane_tab_icon(icon))
                    .child(name),
            );
        }
        div()
            .v_flex()
            .size_full()
            .child(
                pane_header("heading")
                    .test_support()
                    .child(div().id("capability-region").test_support().child(tabs)),
            )
            .child(div().flex_1())
    }
}

#[gpui_kit::test]
fn named_tabs_keep_independent_geometry_and_activate_the_supplied_callback(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let activations = Rc::new(Cell::new(0));
    let calls = activations.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let probe = cx.new(|_| Probe {
            selected: 0,
            activations,
        });
        Root::new(probe, window, cx)
    });
    cx.simulate_resize(size(px(400.), px(200.)));
    cx.run_until_parked();
    let original = cx.update(|window, cx| {
        window.render_frame(cx);
        let header = window.find("heading");
        let tabs = window.within("capability-region");
        let files = tabs.find(0usize);
        let agents = tabs.find(1usize);
        assert_eq!(files.role(), Some(Role::Tab));
        assert_eq!(agents.role(), Some(Role::Tab));
        assert_eq!(files.label(), Some("Files"));
        assert_eq!(agents.label(), Some("Agents"));
        assert_eq!(files.selected(), Some(true));
        assert_eq!(agents.selected(), Some(false));
        assert_eq!(header.bounds().size.height, px(40.));
        assert_eq!(files.bounds().size.height, px(32.));
        assert_eq!(agents.bounds().size.height, px(32.));
        assert_eq!(files.bounds().center().y, header.bounds().center().y);
        assert_eq!(agents.bounds().center().y, header.bounds().center().y);
        assert_eq!(agents.bounds().left() - files.bounds().right(), px(4.));
        (header.bounds(), files.bounds(), agents.bounds())
    });
    assert_eq!(calls.get(), 0);
    cx.update(|window, cx| window.within("capability-region").click(1usize, cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let files = window.within("capability-region").find(0usize);
        let agents = window.within("capability-region").find(1usize);
        assert_eq!(files.selected(), Some(false));
        assert_eq!(agents.selected(), Some(true));
        assert_eq!(window.find("heading").bounds(), original.0);
        assert_eq!(files.bounds(), original.1);
        assert_eq!(agents.bounds(), original.2);
    });
    assert_eq!(calls.get(), 1);
}

#[gpui_kit::test]
fn collection_and_visible_positions_retain_stock_accessibility(cx: &mut TestAppContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    type CapturedNodes = Rc<RefCell<Option<(accesskit::Node, accesskit::Node)>>>;
    struct Semantics(CapturedNodes);
    impl Render for Semantics {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let captured = self.0.clone();
            canvas(
                move |_, window, cx| {
                    let collection_element =
                        pane_tabs("visible-tabs").render(window, cx).into_element();
                    let mut collection = accesskit::Node::new(
                        collection_element.a11y_role().expect("collection role"),
                    );
                    collection_element.write_a11y_info(&mut collection);
                    let tab_element = pane_tab("visible-tab", "Agents", cx)
                        .selected(true)
                        .set_position(2, 2)
                        .render(window, cx)
                        .into_element();
                    let mut tab = accesskit::Node::new(tab_element.a11y_role().expect("tab role"));
                    tab_element.write_a11y_info(&mut tab);
                    *captured.borrow_mut() = Some((collection, tab));
                },
                |_, _, _, _| {},
            )
        }
    }
    let captured = Rc::new(RefCell::new(None));
    let result = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let probe = cx.new(|_| Semantics(captured));
        Root::new(probe, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    let (collection, tab) = result.borrow_mut().take().expect("painted semantics");
    assert_eq!(collection.role(), Role::TabList);
    assert_eq!(tab.role(), Role::Tab);
    assert_eq!(tab.label(), Some("Agents"));
    assert_eq!(tab.is_selected(), Some(true));
    assert_eq!(tab.position_in_set(), Some(2));
    assert_eq!(tab.size_of_set(), Some(2));
}
