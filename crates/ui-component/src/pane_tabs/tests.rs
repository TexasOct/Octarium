use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::{
    AppContext as _, Context, Element as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, RenderOnce as _, Role, Styled as _, TestAppContext,
    TestSupportExt as _, Window, accesskit,
    assets::IconName,
    canvas,
    component::{Root, StyledExt as _},
    div, px, size,
    test::TestWindowExt as _,
};

use super::{pane_header, pane_tab, pane_tab_icon, pane_tabs};

struct Probe {
    dock: bool,
    selected: usize,
    activations: Rc<Cell<usize>>,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = pane_tabs("capabilities");
        for (ix, name, icon) in [(0, "Files", IconName::Files), (1, "Agents", IconName::Bot)] {
            let activations = self.activations.clone();
            let tab = if self.dock {
                super::dock_tab(
                    ix,
                    self.selected == ix,
                    &minipi_ui_theme::MaterialTokens::current(cx),
                )
                .accessibility_label(name)
            } else {
                pane_tab(ix, name, cx)
            };
            tabs = tabs.child(
                tab.selected(self.selected == ix)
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
fn named_tabs_announce_selection_and_activate_the_supplied_callback(cx: &mut TestAppContext) {
    assert_tab_activation(cx, false);
}

#[gpui_kit::test]
fn dock_tabs_announce_selection_and_activate_the_supplied_callback(cx: &mut TestAppContext) {
    assert_tab_activation(cx, true);
}

fn assert_tab_activation(cx: &mut TestAppContext, dock: bool) {
    crate::test_support::init_themed_app(cx);
    let activations = Rc::new(Cell::new(0));
    let calls = activations.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let probe = cx.new(|_| Probe {
            dock,
            selected: 0,
            activations,
        });
        Root::new(probe, window, cx)
    });
    cx.simulate_resize(size(px(400.), px(200.)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let tabs = window.within("capability-region");
        let files = tabs.find(0usize);
        let agents = tabs.find(1usize);
        assert_eq!(files.role(), Some(Role::Tab));
        assert_eq!(agents.role(), Some(Role::Tab));
        assert_eq!(files.label(), Some("Files"));
        assert_eq!(agents.label(), Some("Agents"));
        assert_eq!(files.selected(), Some(true));
        assert_eq!(agents.selected(), Some(false));
        assert!(files.visible() && agents.visible());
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
    });
    assert_eq!(calls.get(), 1);
}

#[gpui_kit::test]
fn quiet_tabs_use_nested_shapes_and_neutral_roles(cx: &mut TestAppContext) {
    use minipi_ui_theme::{MaterialTokens, shape};
    crate::test_support::init_themed_app(cx);
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        minipi_ui_theme::apply_theme(
            minipi_ui_theme::ThemePreset::default(),
            minipi_ui_theme::AppearancePreference::Light,
            window,
            cx,
        );
        let mut tabs = pane_tabs("quiet-tabs");
        let mut tab = pane_tab("quiet-tab", "Files", cx);
        assert_eq!(
            tabs.style().corner_radii.top_left,
            Some(shape::SEGMENTED_CONTAINER.into())
        );
        assert_eq!(
            tab.style().corner_radii.top_left,
            Some(shape::SEGMENTED_ITEM.into())
        );
        let tokens = MaterialTokens::current(cx);
        assert_ne!(tokens.surface_container, tokens.primary_container);
        assert_ne!(MaterialTokens::raised(cx), tokens.hover);
        let mut dock = super::dock_tab("quiet-dock", true, &tokens);
        assert_eq!(
            dock.style().corner_radii.top_left,
            Some(shape::CONTROL.into())
        );
    });
}

#[gpui_kit::test]
fn themed_dock_paints_raised_selection_separate_hover_and_no_disabled_feedback(
    cx: &mut TestAppContext,
) {
    use minipi_ui_theme::{AppearancePreference, MaterialTokens, ThemePreset};
    struct ThemedProbe(Rc<Cell<usize>>);
    impl Render for ThemedProbe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let tokens = MaterialTokens::current(cx);
            let mut tabs = super::dock_tabs("painted-dock");
            for (id, selected, disabled) in [
                ("raised", true, false),
                ("hover", false, false),
                ("disabled", false, true),
            ] {
                let calls = self.0.clone();
                tabs = tabs.child(
                    super::themed_dock_tab(id, selected, disabled, &tokens, cx)
                        .w(px(100.))
                        .on_click(move |_, _, _| calls.set(calls.get() + 1))
                        .child(id),
                );
            }
            div()
                .size_full()
                .bg(tokens.surface_container_low)
                .child(tabs)
        }
    }
    crate::test_support::init_themed_app(cx);
    let calls = Rc::new(Cell::new(0));
    let activations = calls.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|_| ThemedProbe(calls));
        Root::new(view, window, cx)
    });
    cx.simulate_resize(size(px(400.), px(200.)));
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        cx.update(|window, cx| {
            minipi_ui_theme::apply_theme(ThemePreset::default(), appearance, window, cx);
            window.render_frame(cx);
            let tokens = MaterialTokens::current(cx);
            let raised = MaterialTokens::raised(cx);
            assert_ne!(
                raised, tokens.surface_container_low,
                "raised must differ from actual sidebar"
            );
            assert_ne!(raised, tokens.surface_container);
            assert_ne!(raised, tokens.hover);
            let painted_backgrounds = |window: &Window, id| {
                let bounds = window.find(id).bounds().scale(window.scale_factor());
                window
                    .painted_quads()
                    .into_iter()
                    .filter(|quad| quad.bounds == bounds)
                    .map(|quad| quad.background)
                    .collect::<Vec<_>>()
            };
            assert_eq!(painted_backgrounds(window, "raised"), vec![raised.into()]);
            window.hover("raised", cx);
            assert_eq!(painted_backgrounds(window, "raised"), vec![raised.into()]);
            window.hover("hover", cx);
            assert_eq!(
                painted_backgrounds(window, "hover"),
                vec![tokens.hover.into()]
            );
            window.hover("disabled", cx);
            assert!(painted_backgrounds(window, "disabled").is_empty());
            window.click("disabled", cx);
            let before = activations.get();
            window.click("hover", cx);
            assert_eq!(activations.get(), before + 1);
        });
    }
    assert_eq!(activations.get(), 2, "only enabled stock clicks activate");
}

#[gpui_kit::test]
fn collection_and_visible_positions_retain_stock_accessibility(cx: &mut TestAppContext) {
    crate::test_support::init_themed_app(cx);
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
