use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, TestSupportExt as _, Window, component::StyledExt as _, div,
    test::TestWindowExt as _,
};

use super::{
    super::ShellAction,
    support::{Child, bare_shell, shell},
};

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
fn window_chrome_spans_panes_and_retained_tabs_start_below_it(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx, None);
    view.update(cx, |view, cx| {
        let mut panels = view.panel_preferences();
        panels.workspace_visible = true;
        view.adopt_panel_preferences(panels, cx);
        view.set_center_tabs(Some(cx.new(|_| Tabs).into()), cx);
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
        assert_eq!(card.left(), band.left(), "chrome has no card inset");
        assert_eq!(card.left(), gpui_kit::px(0.));
        assert_eq!(card.right(), gpui_kit::px(1200.));
        let divider = window.find("window-chrome-divider").bounds();
        assert_eq!(divider.left(), band.left());
        assert_eq!(divider.right(), band.right());
        assert_eq!(divider.bottom(), band.bottom());
        assert_eq!(divider.size.height, gpui_kit::px(1.));
        assert_eq!(band.size.height, crate::chrome::MAIN_CHROME_HEIGHT);
        assert!(window.find("window-brand").bounds().top() >= card.top());
        // Retained tabs have their own band, aligned with the drawer below
        // global chrome. They are not duplicated inside the native drag row.
        let drag = window.find("conversation-window-drag-region").bounds();
        let tabs = window.find("fixture-center-tabs").bounds();
        let files = window.find("toggle-workspace-files").bounds();
        assert!(drag.top() >= card.top() && drag.bottom() <= card.bottom());
        let tab_band = window.find("center-tab-band").bounds();
        let drawer_band = window.find("drawer-heading").bounds();
        assert_eq!(tab_band.top(), card.bottom());
        assert_eq!(drawer_band.top(), tab_band.top());
        assert_eq!(drawer_band.bottom(), tab_band.bottom());
        assert!(tabs.top() >= tab_band.top() && tabs.bottom() <= tab_band.bottom());
        assert!(drag.right() <= files.left());
        assert!(card.left() <= drag.left() && files.right() <= card.right());
        assert_eq!(
            tab_band.left(),
            window.find("workspace-window").bounds().left()
        );
        assert_eq!(
            tab_band.right(),
            window.find("workspace-window").bounds().right()
        );
        #[cfg(target_os = "macos")]
        {
            assert!(drag.size.width >= crate::chrome::MACOS_DRAG_MIN_WIDTH);
            assert!(
                window.find("window-brand").bounds().left()
                    >= crate::chrome::MACOS_TRAFFIC_LIGHT_INSET
            );
        }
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

#[gpui_kit::test]
fn chrome_wordmark_and_current_workspace_have_local_hierarchy(cx: &mut TestAppContext) {
    use gpui_kit::{FontWeight, px, rems};
    use octarium_ui_theme::{self as theme, AppearancePreference, MaterialTokens, ThemePreset};
    let (view, cx) = bare_shell(cx);
    view.update(cx, |view, cx| {
        view.set_chrome_project(Some("很长的真实项目 Project".into()), cx);
        view.set_chrome_title("当前工作空间 Current workspace".into(), cx);
        let mut panels = view.panel_preferences();
        panels.session_width = 280.;
        view.adopt_panel_preferences(panels, cx);
    });
    cx.simulate_resize(gpui_kit::size(px(1200.), px(700.)));
    for rem in [14., 16., 20.] {
        for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
            cx.update(|window, cx| {
                theme::apply_theme(ThemePreset::Teal, appearance, window, cx);
                gpui_kit::component::Theme::update(cx, |theme| theme.font_size = px(rem));
                window.render_frame(cx);
                window.render_frame(cx);
                let mut brand = super::super::window_wordmark();
                assert_eq!(brand.style().text.font_size, Some(rems(17. / 16.).into()));
                assert_eq!(brand.style().text.font_weight, Some(FontWeight::BOLD));
                let tokens = MaterialTokens::current(cx);
                let mut title = super::super::workspace_breadcrumb("Current".into(), tokens);
                assert_eq!(title.style().text.font_size, Some(rems(14. / 16.).into()));
                assert_eq!(title.style().text.font_weight, Some(FontWeight::SEMIBOLD));
                assert_eq!(title.style().text.color, Some(tokens.on_surface));
                let allocation = window.find("window-brand-allocation").bounds();
                let toggle = window.find("toggle-sessions").bounds();
                let center = window.find("workspace-window").bounds();
                assert_eq!(allocation.right(), center.left());
                assert_eq!(
                    toggle.left() - center.left(),
                    crate::chrome::MAIN_CHROME_GAP
                );
                assert!(toggle.right() <= window.find("chrome-project").bounds().left());
                assert_eq!(
                    window
                        .find("conversation-pane-heading")
                        .bounds()
                        .size
                        .height,
                    px(42.)
                );
                assert_eq!(window.find("sessions-pane").bounds().size.width, px(280.));
                let chrome = window.find("conversation-chrome").bounds();
                let divider = window.find("window-chrome-divider").bounds();
                for id in ["window-brand", "window-brand-allocation", "chrome-project", "chrome-title", "toggle-sessions", "toggle-workspace-files"] {
                    let bounds = window.find(id).bounds();
                    let above = bounds.top() - chrome.top();
                    let below = divider.top() - bounds.bottom();
                    assert!(above >= px(0.) && below >= px(0.), "{id} escapes the usable chrome row: {bounds:?}");
                    assert!((above - below).abs() <= px(1.) / window.scale_factor(),
                        "{id} must have symmetric vertical clearance: above={above:?}, below={below:?}");
                }
                let footer = window.find("navigator-footer").bounds();
                let settings = window.find("open-settings").bounds();
                assert_eq!(settings.left() - footer.left(), px(rem * 0.75));
                assert_eq!(footer.right() - settings.right(), px(rem * 0.75));
                assert!(
                    window.find("chrome-project").bounds().right()
                        <= window.find("chrome-title").bounds().left()
                );
            });
        }
    }
}
