use super::super::{
    DrawerPane, PANE_CARD_INSET, ShellAction, ShellPanelPreferences, SubagentsLauncher,
};
use super::support::{Child, bare_shell, shell};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use std::{cell::RefCell, rc::Rc};

#[gpui_kit::test]
fn the_drawer_is_a_menu_card_and_a_content_card_over_the_right_pane(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    view.update(cx, |view, cx| {
        view.adopt_panel_preferences(
            ShellPanelPreferences {
                session_width: 300.,
                session_visible: true,
                workspace_width: 360.,
                workspace_visible: true,
            },
            cx,
        );
        view.set_subagents_drawer(Some(browser.into()), cx);
    });
    assert_eq!(
        view.read_with(cx, |view, _| view.drawer_pane()),
        DrawerPane::Subagents,
        "arriving content opens the drawer on its own pane"
    );
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(900.)));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| {
        let menu = window.find("drawer-menu").bounds();
        let card = window.find("subagents-drawer").bounds();
        let workspace = window.find("workspace-window").bounds();
        let band = window.find("conversation-chrome").bounds();
        // Exactly one menu card, and it is the drawer's top card: same row
        // as the band's chrome card, same radius family and the same
        // left/right edges as the content card under it.
        assert_eq!(
            menu.size.height,
            crate::chrome::MAIN_CHROME_HEIGHT - crate::chrome::MAIN_CHROME_TOP_STEP
        );
        assert_eq!(menu.top(), band.top() + crate::chrome::MAIN_CHROME_TOP_STEP);
        assert_eq!(menu.left(), card.left());
        assert_eq!(menu.right(), card.right());
        assert_eq!(menu.size.width, card.size.width);
        assert_eq!(
            card.top() - menu.bottom(),
            minipi_ui_theme::spacing::SM,
            "the panes' gutter separates the two drawer cards"
        );
        assert_eq!(
            card.top(),
            crate::chrome::main_chrome_strip_height() + PANE_CARD_INSET
        );
        assert_eq!(
            card.size.height,
            workspace.size.height - PANE_CARD_INSET * 2.
        );
    });
}

#[gpui_kit::test]
fn drawer_menu_switches_the_content_without_replacing_retained_views(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    let browser = browser.into();
    view.update(cx, |view, cx| {
        view.set_subagents_drawer(Some(browser), cx);
    });
    let files = view.read_with(cx, |view, _| {
        view.slots.workspace.as_ref().map(|view| view.entity_id())
    });
    let identity = view.read_with(cx, |view, _| {
        view.subagents_drawer.as_ref().map(|view| view.entity_id())
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| {
        assert_eq!(window.find("drawer-menu-files").label(), Some("Files"));
        assert_eq!(
            window.find("drawer-menu-subagents").label(),
            Some("Subagents")
        );
        window.click("drawer-menu-files", cx);
    });
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.drawer_pane(), DrawerPane::Files);
        assert_eq!(
            view.slots.workspace.as_ref().map(|view| view.entity_id()),
            files
        );
        assert_eq!(
            view.subagents_drawer.as_ref().map(|view| view.entity_id()),
            identity
        );
    });
    cx.update(|window, cx| window.click("drawer-menu-subagents", cx));
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.drawer_pane(), DrawerPane::Subagents);
        assert_eq!(
            view.subagents_drawer.as_ref().map(|view| view.entity_id()),
            identity,
            "switching panes never rebuilds the retained browser"
        );
    });
}

#[gpui_kit::test]
fn restoring_drawer_choice_preserves_content_without_emitting_placement(cx: &mut TestAppContext) {
    let (view, cx) = bare_shell(cx);
    let browser = cx.update(|_, cx| cx.new(|_| Child));
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, action: &ShellAction, _| {
            sink.borrow_mut().push(action.clone())
        })
    });
    view.update(cx, |view, cx| {
        view.set_subagents_drawer(Some(browser.clone().into()), cx);
        view.restore_drawer(DrawerPane::Files, cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.drawer_pane(), DrawerPane::Files);
        assert_eq!(
            view.subagents_drawer.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
    });
    view.update(cx, |view, cx| {
        view.restore_drawer(DrawerPane::Subagents, cx)
    });
    assert!(
        events.borrow().is_empty(),
        "passive workspace restore must not issue a new host command"
    );
    view.update(cx, |view, cx| view.select_drawer(DrawerPane::Files, cx));
    assert!(matches!(
        &events.borrow()[..],
        [ShellAction::SelectDrawer(DrawerPane::Files)]
    ));
}

#[gpui_kit::test]
fn subagents_menu_stays_inside_the_drawer_without_a_duplicate_chrome_launcher(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shell(
        cx,
        Some(SubagentsLauncher {
            label: "Subagents".into(),
            count: 2,
            running: true,
            open: false,
        }),
    );
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, action: &ShellAction, _| {
            sink.borrow_mut().push(action.clone())
        })
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("toggle-workspace-files", cx);
        window.render_frame(cx);
    });
    cx.update(|window, _| {
        assert!(window.try_find("open-subagents").is_none());
        assert!(window.try_find("open-subagents-count").is_none());
        let menu = window.find("drawer-menu").bounds();
        let segment = window.find("drawer-menu-subagents").bounds();
        assert!(segment.left() >= menu.left() && segment.right() <= menu.right());
        assert!(segment.top() >= menu.top() && segment.bottom() <= menu.bottom());
    });
    cx.update(|window, cx| window.click("drawer-menu-subagents", cx));
    assert!(
        events
            .borrow()
            .iter()
            .any(|action| matches!(action, ShellAction::SelectDrawer(DrawerPane::Subagents))),
        "the menu forwards the host's drawer request: {:?}",
        events.borrow()
    );
}
