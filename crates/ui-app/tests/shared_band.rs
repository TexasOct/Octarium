//! Production Dock (not the optional shell tab slot) and drawer geometry.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, Focusable, IntoElement, Render, Styled as _,
    TestAppContext, Window,
    component::{IconName, Root, Theme},
    div, px, size,
    test::TestWindowExt as _,
};
use octarium_ui_framework::{
    DockAction, DockActions, DockHost, PanelKey, PanelKind, PanelPresentation, PanelRegistration,
    PanelRegistry,
};
use octarium_ui_shell::{DrawerPane, ShellLabels, ShellPanelPreferences, ShellSlots, ShellView};
use octarium_ui_theme::{AppearancePreference, ThemePreset};

struct Page(FocusHandle);
impl Focusable for Page {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

#[gpui_kit::test]
fn production_dock_band_aligns_with_files_and_subagents_drawer(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let retained = Rc::new(RefCell::new(None));
    let captured = retained.clone();
    let shell_slot = Rc::new(RefCell::new(None));
    let captured_shell = shell_slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let mut registry = PanelRegistry::default();
        let kind = PanelKind::new("octarium.band.v1").unwrap();
        registry
            .register_kind(
                kind.clone(),
                "Band page",
                |scope, value| {
                    PanelKey::new(
                        scope,
                        PanelKind::new("octarium.band.v1")?,
                        value["id"].as_str().ok_or("id")?,
                    )
                },
                |key| Ok(serde_json::json!({"kind":"octarium.band.v1", "id":key.id()})),
            )
            .unwrap();
        let key = PanelKey::new(registry.scope(), kind, "page").unwrap();
        let actions = DockActions::new(
            Some(DockAction::new(
                "band-new",
                "New page",
                IconName::Plus,
                |_, _, _| {},
            )),
            vec![],
        );
        let mut host = DockHost::new("band-production", registry, actions, window, cx);
        let page = cx.new(|cx| Page(cx.focus_handle()));
        let identity = host.registry().encode_key(&key).unwrap();
        let registration = PanelRegistration::new(
            key,
            identity,
            page,
            PanelPresentation::default().with_title(|_| "Production page".into()),
            cx,
        );
        host.open(registration, window, cx).unwrap();
        let shell = cx.new(|cx| {
            let navigator = cx.new(|cx| Page(cx.focus_handle())).into();
            let files = cx.new(|cx| Page(cx.focus_handle())).into();
            let agents = cx.new(|cx| Page(cx.focus_handle())).into();
            let mut shell = ShellView::new(
                ShellSlots {
                    navigator,
                    center: host.mount(),
                    workspace: Some(files),
                },
                ShellLabels {
                    sessions: "Sessions".into(),
                    files: "Files".into(),
                    settings: "Settings".into(),
                    dismiss: "Dismiss".into(),
                    new_session: "New session".into(),
                    subagents: "Subagents".into(),
                },
                cx,
            );
            shell.set_center_tabs(None, cx);
            shell.set_subagents_drawer(Some(agents), cx);
            shell.adopt_panel_preferences(
                ShellPanelPreferences {
                    session_width: 280.,
                    session_visible: true,
                    workspace_width: 280.,
                    workspace_visible: true,
                },
                cx,
            );
            shell
        });
        *captured.borrow_mut() = Some(host);
        *captured_shell.borrow_mut() = Some(shell.clone());
        Root::new(shell, window, cx)
    });
    let shell = shell_slot.borrow_mut().take().unwrap();
    cx.run_until_parked();
    let mut opened = 1;
    for tab_count in [1, 3, 12] {
        cx.update(|window, cx| {
            let mut retained = retained.borrow_mut();
            let host = retained.as_mut().unwrap();
            while opened < tab_count {
                let key = PanelKey::new(
                    host.registry().scope(),
                    PanelKind::new("octarium.band.v1").unwrap(),
                    format!("page-{opened}"),
                )
                .unwrap();
                let identity = host.registry().encode_key(&key).unwrap();
                let page = cx.new(|cx| Page(cx.focus_handle()));
                let registration = PanelRegistration::new(
                    key,
                    identity,
                    page,
                    PanelPresentation::default().with_title(|_| "Production page".into()),
                    cx,
                );
                host.open(registration, window, cx).unwrap();
                opened += 1;
            }
        });
        for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
            for rem in [14., 16., 20.] {
                for width in [1040., 1440.] {
                    cx.simulate_resize(size(px(width), px(900.)));
                    for choice in [DrawerPane::Files, DrawerPane::Subagents] {
                        shell.update(cx, |shell, cx| shell.select_drawer(choice, cx));
                        cx.update(|window, cx| {
                            octarium_ui_theme::apply_theme(
                                ThemePreset::Teal,
                                appearance,
                                window,
                                cx,
                            );
                            Theme::update(cx, |theme| theme.font_size = px(rem));
                            window.set_rem_size(px(rem));
                            window.render_frame(cx);
                            window.render_frame(cx);
                            assert!(window.try_find("center-tab-band").is_none());
                            let band = window.find("framework-tab-band").bounds();
                            let drawer = window.find("drawer-heading").bounds();
                            let node = retained
                                .borrow()
                                .as_ref()
                                .unwrap()
                                .center_target(cx)
                                .unwrap();
                            let toolbar =
                                window.find(("framework-tab-group", node.as_u64())).bounds();
                            let tab = window.within("framework-tab-band").find(0usize).bounds();
                            let last_tab = window
                                .within("framework-tab-band")
                                .find(tab_count - 1)
                                .bounds();
                            let viewport = window.find("tabs").bounds();
                            let action = window.find("band-new").bounds();
                            let tier = window.find("drawer-control-tier").bounds();
                            let menu = window.find("framework-panel-menu").bounds();
                            let drop = window.find("tab-bar-empty-space").bounds();
                            assert_eq!(
                                action.left() - viewport.right(),
                                octarium_ui_theme::spacing::XS,
                                "primary follows the tab viewport with the shared gap"
                            );
                            if last_tab.right() <= viewport.right() {
                                assert_eq!(
                                    action.left() - last_tab.right(),
                                    octarium_ui_theme::spacing::XS,
                                    "primary follows the last fitting tab"
                                );
                            }
                            assert!(action.left() >= band.left() && action.right() <= menu.left());
                            assert_eq!(
                                menu.right(),
                                band.right() - px(rem * 0.5),
                                "menu is band-right aligned"
                            );
                            assert!(
                                drop.left() >= action.right() && drop.right() <= toolbar.left()
                            );
                            if tab_count == 1 {
                                assert!(drop.size.width > px(0.));
                            }
                            assert_eq!(band.top(), drawer.top(), "rem={rem} width={width}");
                            assert_eq!(band.bottom(), drawer.bottom(), "rem={rem} width={width}");
                            assert_eq!(tab.size.height, px(rem * 2.));
                            assert!(tab.size.height < tier.size.height);
                            assert!((tab.center().y - tier.center().y).abs() <= px(0.5));
                            assert_eq!(toolbar.size.height, tier.size.height);
                            assert!((toolbar.center().y - tab.center().y).abs() <= px(0.5));
                            assert!(toolbar.top() < tab.top());
                            assert!(toolbar.bottom() > tab.bottom());
                            assert_eq!(band.size.height, px(rem * 3. + 1.));
                            assert_eq!(action.size.height, px(rem * 2.));
                            assert!(
                                action.top() >= tab.top() && action.bottom() <= tab.bottom(),
                                "toolbar {action:?}, tab {tab:?}"
                            );
                            assert!(tab.top() >= band.top() && tab.bottom() <= band.bottom());
                        });
                    }
                }
            }
        }
    }
    assert!(retained.borrow().is_some());
}
