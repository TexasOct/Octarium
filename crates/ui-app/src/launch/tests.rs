use super::open_app;
use crate::AppView;
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div,
};
use minipi_ui_framework::CloseResolution;
use minipi_ui_settings::SettingsView;
use minipi_ui_shell::{ShellLabels, ShellSlots, ShellView};
use std::{cell::RefCell, rc::Rc};

struct Pane;
impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child("retained content")
    }
}

#[gpui_kit::test]
fn launch_retains_real_app_shell_settings_and_owner_close_request(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let close_requests = Rc::new(RefCell::new(Vec::new()));
    let preference_windows = Rc::new(RefCell::new(Vec::new()));
    let retained = Rc::new(RefCell::new(None));
    let (host, app) = cx.update(|cx| {
        open_app(
            cx,
            Rc::new({
                let requests = close_requests.clone();
                move |request, window, _| {
                    requests
                        .borrow_mut()
                        .push((request, window.window_handle()));
                }
            }),
            |_, window, cx| {
                let preference_windows = preference_windows.clone();
                let settings = cx.new(|_| {
                    SettingsView::new(move |_, window, _| {
                        preference_windows.borrow_mut().push(window.window_handle());
                    })
                });
                let pane = cx.new(|_| Pane);
                let shell = cx.new(|cx| {
                    ShellView::new(
                        ShellSlots {
                            navigator: pane.clone().into(),
                            center: pane.into(),
                            workspace: None,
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
                    )
                });
                assert!(retained.borrow().is_none(), "one original construction");
                *retained.borrow_mut() = Some((shell.clone(), settings.clone()));
                cx.new(|cx| {
                    AppView::<()>::new(
                        shell,
                        settings,
                        || minipi_domain::settings::locale::SupportedLocale::EnUs,
                        window,
                        cx,
                    )
                })
            },
        )
        .unwrap()
    });
    let (shell, settings) = retained.borrow().as_ref().unwrap().clone();
    let shell_id = shell.entity_id();
    let settings_id = settings.entity_id();
    let mut visual = VisualTestContext::from_window(host.window(), cx);
    visual.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    visual.update(|window, cx| {
        assert_eq!(Root::read(window, cx).view().entity_id(), app.entity_id());
        window.render_frame(cx);
        window.click("open-settings", cx);
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("appearance-mode-dark").visible());
        window.click("appearance-mode-dark", cx);
    });
    assert_eq!(*preference_windows.borrow(), [host.window()]);
    assert!(!visual.simulate_close());
    assert!(!visual.simulate_close());
    assert_eq!(close_requests.borrow().len(), 1);
    let (request, origin) = close_requests.borrow()[0].clone();
    assert_eq!(origin, host.window());
    visual.update(|window, cx| {
        assert!(host.is_closing());
        assert_eq!(Root::read(window, cx).view().entity_id(), app.entity_id());
        assert!(host.resolve_close(&request, CloseResolution::Cancelled, window, cx));
        window.render_frame(cx);
        window.click("appearance-mode-light", cx);
    });
    assert!(!host.is_closing());
    assert_eq!(*preference_windows.borrow(), [host.window(), host.window()]);
    assert_eq!(shell.entity_id(), shell_id);
    assert_eq!(settings.entity_id(), settings_id);
}
