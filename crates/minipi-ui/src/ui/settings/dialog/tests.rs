use super::SettingsPage;
use crate::domain::settings::locale::{LocalePreference, SupportedLocale};
use crate::theme::{AppearancePreference, ThemePreset};
use crate::ui::app::AppView;
use gpui_kit::component::{Root, WindowExt as _};
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, TestAppContext, VisualContext as _, px, size};
use minipi_backend::app::{AppServices, StartupConfig};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[gpui_kit::test]
async fn painted_dialog_retains_live_pages_selectors_and_scoped_reset(cx: &mut TestAppContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    // Match pinned Kit's deterministic dialog fixture; assertions use settled controls.
    cx.update(|cx| cx.set_reduce_motion(true));
    let directory = tempfile::tempdir().unwrap();
    let services = AppServices::from_config(StartupConfig {
        metadata_path: directory.path().join("ui-state.json"),
        session_root_override: Some(directory.path().join("sessions")),
    });
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(size(px(1200.), px(1000.)));
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx).syntax_settings.resources.is_some()
    })
    .await;
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = false;
        view.select_locale(
            LocalePreference::Explicit(SupportedLocale::EnUs),
            window,
            cx,
        );
    });
    let prior_focus = view.read_with(cx, |view, _| {
        view.settings_dialog.shell_focus.clone().unwrap()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        prior_focus.focus(window, cx);
        window.click("settings", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
        assert_eq!(
            window
                .find("settings-appearance-sample")
                .bounds()
                .size
                .height,
            px(200.)
        );
        window.click("appearance-mode-dark", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.saved.metadata.appearance,
            AppearancePreference::Dark,
            "the real Dark control must apply before any later navigation/reset"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("theme-preset-Violet", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-syntax", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-syntax-preview").visible());
        let selector = window.find("syntax-select-light").bounds();
        assert!(selector.size.width > px(280.));
        assert_eq!(selector.size.height, px(40.));
        window.click("syntax-select-light", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("syntax-theme-light-1").visible());
        for index in 0..3 {
            let row = window.find(format!("syntax-theme-light-{index}")).bounds();
            let label = window
                .find(format!("syntax-theme-light-{index}-label"))
                .bounds();
            let marker = window
                .find(format!("syntax-theme-light-{index}-marker"))
                .bounds();
            assert_eq!(marker.size.width, px(20.));
            assert!(label.right() <= marker.left());
            assert!(marker.right() <= row.right());
        }
        window.click("syntax-theme-light-1", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx)
            .settings_dialog
            .preview
            .as_ref()
            .is_some_and(|preview| {
                preview
                    .binding
                    .scoped_source()
                    .is_some_and(|(source, scopes)| source.contains("greet") && scopes.len() > 1)
            })
    })
    .await;
    let preview_id = view.read_with(cx, |view, _| {
        view.settings_dialog
            .preview
            .as_ref()
            .unwrap()
            .editor
            .entity_id()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-language", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-selector", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-choice-2", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-page-syntax").label(),
            Some("代码高亮")
        );
        assert_eq!(window.find("settings-reset").label(), Some("恢复本页默认"));
        window.click("settings-page-syntax", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.read_with(cx, |view, _| {
            assert_eq!(
                view.settings_dialog.page,
                SettingsPage::Syntax,
                "the real category click must select Syntax before scoped reset"
            )
        });
        assert!(window.find("settings-syntax-preview").visible());
        window.click("settings-reset", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.settings_dialog.page, SettingsPage::Syntax);
        assert_eq!(
            view.settings_dialog
                .preview
                .as_ref()
                .unwrap()
                .editor
                .entity_id(),
            preview_id
        );
        assert_eq!(view.syntax_settings.themes.light, None);
        assert_eq!(view.syntax_settings.themes.dark, None);
        assert_eq!(view.saved.metadata.appearance, AppearancePreference::Dark);
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Violet);
        assert_eq!(view.locale.resolved_locale(), SupportedLocale::ZhCn);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-appearance", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.appearance, AppearancePreference::System);
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Teal);
        assert_eq!(view.locale.resolved_locale(), SupportedLocale::ZhCn);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("settings-footer").click("settings-done", cx);
    });
    cx.wait_for(handle, Duration::from_secs(1), |window, cx| {
        !window.has_active_dialog(cx)
    })
    .await;
    view.read_with(cx, |view, _| assert!(!view.settings_dialog.open));
    cx.update(|window, _| {
        assert!(
            prior_focus.is_focused(window),
            "Done returns the actual prior root focus"
        )
    });
    cx.update(|window, cx| window.render_frame(cx));
    #[cfg(target_os = "macos")]
    cx.simulate_keystrokes("cmd-,");
    #[cfg(not(target_os = "macos"))]
    cx.simulate_keystrokes("ctrl-,");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("appearance-page").visible());
    });
    for _ in 0..12 {
        if cx.update(|window, _| window.find("settings-page-appearance").focused() == Some(true)) {
            break;
        }
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| window.render_frame(cx));
    }
    assert!(cx.update(|window, _| window.find("settings-page-appearance").focused() == Some(true)));
    cx.simulate_keystrokes("right");
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.settings_dialog.page, SettingsPage::Syntax)
    });
    cx.simulate_keystrokes("end");
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.settings_dialog.page, SettingsPage::Language)
    });
    cx.simulate_keystrokes("home");
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.settings_dialog.page, SettingsPage::Appearance)
    });
    cx.update(|window, cx| window.click("settings-page-language", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-selector", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("locale-choice-0").visible());
    });
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
        assert!(window.try_find("locale-choice-0").is_none());
    });
    cx.simulate_keystrokes("escape");
    cx.wait_for(handle, Duration::from_secs(1), |window, cx| {
        !window.has_active_dialog(cx)
    })
    .await;
    cx.update(|window, _| assert!(prior_focus.is_focused(window), "Escape returns prior focus"));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("appearance-page").visible());
        // Kit excludes title-bar presses from backdrop dismissal.
        window.click_at("dialog-0", gpui_kit::point(px(4.), px(60.)), cx);
    });
    cx.wait_for(handle, Duration::from_secs(1), |window, cx| {
        !window.has_active_dialog(cx)
    })
    .await;
    view.read_with(cx, |view, _| {
        assert!(!view.settings_dialog.open);
        assert!(view.settings_dialog.preview.is_none());
        assert!(view.locale_menu_probe().is_none());
    });
    cx.update(|window, _| {
        assert!(
            prior_focus.is_focused(window),
            "Backdrop returns prior focus"
        )
    });
    gpui_kit::component::set_locale("en");
}
