//! Application window composition over the original retained AppView.
//!
//! Desktop initializes Kit/themes before calling this seam. Its builder supplies
//! the real Shell, Settings and startup/resource owners to `AppView::new` and
//! `begin_startup`; the framework only installs Root and intercepts window close.
use crate::AppView;
use gpui_kit::{App, Entity, Window};
use minipi_terminal_ui::runtime::TerminalRuntime;
use std::rc::Rc;

pub use minipi_ui_framework::{WindowCloseRequest, WindowCloseSink, WindowHost};

/// Open the existing application view with Shell's unchanged platform chrome.
///
/// `close` routes to the original application close coordinator. It must keep
/// the exact request pending through dirty decisions, persistence and runtime
/// cleanup, then resolve it with the originating Window. This function adds no
/// application quit handler or competing finalizer.
///
/// The concrete Desktop startup/selected-binding provider is supplied by the
/// application composition owner; no fallback or parallel AppView is created.
pub fn open_app<R: Send + 'static, T: TerminalRuntime>(
    cx: &mut App,
    close: Rc<WindowCloseSink>,
    build: impl FnOnce(&WindowHost, &mut Window, &mut App) -> Entity<AppView<R, T>>,
) -> gpui_kit::Result<(WindowHost, Entity<AppView<R, T>>)> {
    WindowHost::open(
        minipi_ui_framework::WindowSpec::new(minipi_shell_ui::app_window_options()),
        close,
        cx,
        build,
    )
}

#[cfg(test)]
mod tests {
    use super::open_app;
    use crate::AppView;
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
        TestAppContext, VisualTestContext, Window, div,
    };
    use minipi_settings_ui::SettingsView;
    use minipi_shell_ui::{ShellLabels, ShellSlots, ShellView};
    use minipi_ui_framework::CloseResolution;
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
            minipi_ui::theme::register_themes(cx);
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
}
