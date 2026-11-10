//! Application root composition controls. The child suites share this tree's
//! root-routing fixture instead of owning copies of it.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext, ParentElement, TestAppContext, component::Root, div, test::TestWindowExt,
};
use octarium_ui_shell::{ShellLabels, ShellSlots};

use super::*;

mod capture_verifier;
mod selected_controls;
mod startup_controls;

struct Pane;
#[gpui_kit::test]
fn published_owner_and_rejected_owner_retire_exact_resources_once(cx: &mut TestAppContext) {
    use std::sync::{Arc, Mutex};
    let retired = Arc::new(Mutex::new(Vec::new()));
    let executor = cx.background_executor.clone();
    let owner = |id| StartupOwner::<_, octarium_ui_terminal::runtime::NoTerminalRuntime> {
        terminals: Vec::new(),
        resources: Some((id, retired.clone())),
        executor: executor.clone(),
        retire: |(id, receipt): (u64, Arc<Mutex<Vec<u64>>>), _| receipt.lock().unwrap().push(id),
    };
    let mut publication = crate::startup::StartupPublication::pending(2);
    assert!(publication.publish(2, owner(20)).is_ok());
    let rejected = publication.publish(1, owner(10)).err().unwrap();
    assert!(retired.lock().unwrap().is_empty());
    drop(rejected);
    assert_eq!(*retired.lock().unwrap(), vec![10]);
    drop(publication);
    assert_eq!(*retired.lock().unwrap(), vec![10, 20]);
}
impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("pane")
    }
}

#[gpui_kit::test]
async fn applied_locale_relabels_retained_shell_and_settings_without_remount(
    cx: &mut TestAppContext,
) {
    use octarium_domain::settings::locale::SupportedLocale;
    // The Kit locale is process-global. Capture it so this suite's language
    // choice does not reach suites that assert the original copy.
    let initial_locale = gpui_kit::component::locale().to_string();
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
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
        let app = cx.new(|cx| {
            AppView::<()>::new(
                shell.clone(),
                settings.clone(),
                || SupportedLocale::EnUs,
                window,
                cx,
            )
        });
        *slot.borrow_mut() = Some((app.clone(), shell, settings));
        Root::new(app, window, cx)
    });
    let (app, shell, settings) = slot.borrow().as_ref().unwrap().clone();
    let shell_identity = shell.entity_id();
    let settings_identity = settings.entity_id();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("toggle-sessions").label(), Some("Sessions"));
        assert_eq!(window.find("open-settings").label(), Some("Settings"));
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.apply_locale(SupportedLocale::ZhCn, window, cx)
        });
        window.render_frame(cx);
        assert_eq!(window.find("toggle-sessions").label(), Some("会话"));
        assert_eq!(window.find("open-settings").label(), Some("设置"));
    });
    // The same entities keep serving the new copy.
    assert_eq!(shell.entity_id(), shell_identity);
    assert_eq!(settings.entity_id(), settings_identity);
    gpui_kit::component::set_locale(&initial_locale);
}

#[gpui_kit::test]
fn preference_locale_uses_explicit_overrides_and_shell_labels_follow_it() {
    use octarium_domain::settings::locale::SupportedLocale;
    let preferences = octarium_ui_settings::SettingsPreferences {
        locale_override: Some("zh-CN".into()),
        ..Default::default()
    };
    assert_eq!(
        crate::hosting::preference_locale(&preferences, || panic!(
            "explicit override must not discover system locale"
        )),
        SupportedLocale::ZhCn
    );
    let labels = crate::hosting::shell_labels(SupportedLocale::ZhCn);
    assert_eq!(labels.sessions.as_ref(), "会话");
    assert_eq!(labels.files.as_ref(), "文件");
    assert_eq!(labels.settings.as_ref(), "设置");
    let labels = crate::hosting::shell_labels(SupportedLocale::EnUs);
    assert_eq!(labels.sessions.as_ref(), "Sessions");
}

#[test]
fn preference_locale_rediscovers_system_after_override_is_cleared() {
    use std::cell::Cell;

    use octarium_domain::settings::locale::SupportedLocale;
    let current = Cell::new(SupportedLocale::ZhCn);
    let calls = Cell::new(0);
    let system = || {
        calls.set(calls.get() + 1);
        current.get()
    };
    let mut preferences = octarium_ui_settings::SettingsPreferences::default();
    assert_eq!(
        crate::hosting::preference_locale(&preferences, system),
        SupportedLocale::ZhCn
    );
    current.set(SupportedLocale::EnUs);
    assert_eq!(
        crate::hosting::preference_locale(&preferences, system),
        SupportedLocale::EnUs
    );
    assert_eq!(calls.get(), 2);
    for (tag, locale) in [
        ("zh-CN", SupportedLocale::ZhCn),
        ("en-US", SupportedLocale::EnUs),
    ] {
        preferences.locale_override = Some(tag.into());
        assert_eq!(
            crate::hosting::preference_locale(&preferences, system),
            locale
        );
    }
    assert_eq!(calls.get(), 2, "explicit choices bypass system discovery");
    current.set(SupportedLocale::ZhCn);
    preferences.locale_override = None;
    assert_eq!(
        crate::hosting::preference_locale(&preferences, system),
        SupportedLocale::ZhCn
    );
    preferences.locale_override = Some("unsupported".into());
    current.set(SupportedLocale::EnUs);
    assert_eq!(
        crate::hosting::preference_locale(&preferences, system),
        SupportedLocale::EnUs
    );
    assert_eq!(calls.get(), 4);
    assert_eq!(preferences.locale_override.as_deref(), Some("unsupported"));
}

#[gpui_kit::test]
async fn shell_pointer_opens_retained_settings_and_close_fence_reopens(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let changes = Rc::new(RefCell::new(Vec::new()));
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let changes = changes.clone();
        let settings =
            cx.new(|_| SettingsView::new(move |change, _, _| changes.borrow_mut().push(change)));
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
        let app = cx.new(|cx| {
            AppView::<()>::new(
                shell,
                settings.clone(),
                || octarium_domain::settings::locale::SupportedLocale::EnUs,
                window,
                cx,
            )
        });
        *slot.borrow_mut() = Some((app.clone(), settings));
        Root::new(app, window, cx)
    });
    let (app, settings) = slot.borrow().as_ref().unwrap().clone();
    let identity = settings.entity_id();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("open-settings", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-dark", cx);
    });
    assert_eq!(changes.borrow().len(), 1);
    app.update(cx, |app, cx| {
        app.adopt_startup_preferences(
            &crate::client::StartupPreferences {
                preferences: crate::client::Preferences {
                    appearance: octarium_domain::settings::appearance::AppearancePreference::System,
                    theme_preset: Default::default(),
                    locale_override: None,
                },
                fonts: Default::default(),
                syntax: Default::default(),
                diagnostic: None,
                metadata_changed: false,
            },
            cx,
        )
    });
    assert_eq!(
        settings.read_with(cx, |settings, _| settings.preferences().appearance),
        octarium_domain::settings::appearance::AppearancePreference::Dark
    );
    app.update(cx, |app, cx| app.set_closing(true, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-light", cx);
    });
    assert_eq!(changes.borrow().len(), 1);
    app.update(cx, |app, cx| app.set_closing(false, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-light", cx);
    });
    assert_eq!(changes.borrow().len(), 2);
    assert_eq!(settings.entity_id(), identity);
}
