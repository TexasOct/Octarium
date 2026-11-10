use gpui_kit::Focusable as _;
use octarium_component::shortcuts::{Platform, Shortcut};

use super::*;

#[gpui_kit::test]
fn dock_menus_use_fixed_creation_names_and_exclude_tab_commands(cx: &mut TestAppContext) {
    let (root, _, _, mut visual) = mounted_native_app(cx, ClosingBackend::new(false), None);
    for locale in [
        octarium_domain::settings::locale::SupportedLocale::ZhCn,
        octarium_domain::settings::locale::SupportedLocale::EnUs,
    ] {
        root.update_in(&mut visual, |root, window, cx| {
            root.apply_locale(locale, window, cx)
        });
        for _ in 0..3 {
            visual.update(|window, cx| window.render_frame(cx));
            visual.run_until_parked();
        }
        visual.update(|window, cx| window.click("new-session", cx));
        for _ in 0..3 {
            visual.update(|window, cx| window.render_frame(cx));
            visual.run_until_parked();
        }
        visual.update(|window, cx| {
            assert_eq!(
                window.find("dock-command-new-session").label(),
                Some("Agent")
            );
            assert_eq!(
                window.find("dock-command-new-terminal").label(),
                Some("Terminal")
            );
            assert!(window.try_find("dock-command-subagents").is_none());
            assert!(
                window
                    .try_find("dock-command-new-terminal-claude-code")
                    .is_some()
            );
            assert!(
                window
                    .try_find("dock-command-new-terminal-opencode")
                    .is_some()
            );
            assert!(window.try_find("dock-command-new-terminal-codex").is_some());
            assert!(window.try_find("dock-command-new-terminal-pi").is_some());
            window.press("escape", cx);
        });
        for _ in 0..3 {
            visual.update(|window, cx| window.render_frame(cx));
            visual.run_until_parked();
        }
        visual.update(|window, cx| window.click("framework-panel-menu", cx));
        for _ in 0..3 {
            visual.update(|window, cx| window.render_frame(cx));
            visual.run_until_parked();
        }
        visual.update(|window, cx| {
            assert_eq!(
                window.find("dock-command-new-session").label(),
                Some("Agent")
            );
            assert_eq!(
                window.find("dock-command-new-terminal").label(),
                Some("Terminal")
            );
            assert!(
                window
                    .try_find("dock-command-new-terminal-claude-code")
                    .is_some()
            );
            assert!(
                window
                    .try_find("dock-command-new-terminal-opencode")
                    .is_some()
            );
            assert!(window.try_find("dock-command-new-terminal-codex").is_some());
            assert!(window.try_find("dock-command-new-terminal-pi").is_some());
            // Agent, Terminal, Subagents, four agents, separator, Zoom. No Rename or Close.
            assert!(window.within("popup-menu").try_find(9usize).is_none());
            window.press("escape", cx);
        });
        for _ in 0..3 {
            visual.update(|window, cx| window.render_frame(cx));
            visual.run_until_parked();
        }
        visual.update(|window, _| {
            assert!(window.try_find("popup-menu").is_none());
            assert!(window.find("framework-panel-menu").visible());
        });
        let panel = root.read_with(&visual, |root, _| {
            let features = root.selected.as_ref().unwrap();
            let key = octarium_ui_sessions::session_key(
                features.dock.registry().scope(),
                &octarium_domain::SessionId::new("anchor"),
            )
            .unwrap();
            features
                .dock
                .registry()
                .get(&key)
                .unwrap()
                .view()
                .entity_id()
        });
        visual.update(|window, cx| window.right_click(("framework-tab-title", panel), cx));
        for _ in 0..3 {
            visual.update(|window, cx| window.render_frame(cx));
            visual.run_until_parked();
        }
        visual.update(|window, cx| {
            assert_eq!(
                window.within("popup-menu").find(0usize).label(),
                Some(match locale {
                    octarium_domain::settings::locale::SupportedLocale::ZhCn => "重命名会话",
                    _ => "Rename session",
                })
            );
            window.press("escape", cx);
        });
        for _ in 0..3 {
            visual.update(|window, cx| window.render_frame(cx));
            visual.run_until_parked();
        }
    }
}

#[gpui_kit::test]
fn dock_shortcuts_use_selected_owner_and_stop_when_switching_or_closing(cx: &mut TestAppContext) {
    let runtime = terminal_runtime();
    let (root, _, spy, mut visual) =
        mounted_native_app(cx, ClosingBackend::new(false), Some(runtime.clone()));
    root.update_in(&mut visual, |root, window, cx| {
        let panel = root
            .selected
            .as_ref()
            .unwrap()
            .sessions
            .panel(&octarium_domain::SessionId::new("anchor"))
            .unwrap();
        panel.focus_handle(cx).focus(window, cx);
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.press(Shortcut::NewAgent.keystrokes(Platform::current())[0], cx);
    });
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    assert_eq!(spy.lock().unwrap().inputs.len(), 1);
    root.read_with(&visual, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let key = octarium_ui_sessions::session_key(
            features.dock.registry().scope(),
            &octarium_domain::SessionId::new("created"),
        )
        .unwrap();
        assert!(
            features
                .dock
                .is_mounted(features.registrations.get(&key).unwrap(), cx)
        );
    });
    visual.update(|window, cx| {
        window.press(Shortcut::NewTerminal.keystrokes(Platform::current())[0], cx)
    });
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    assert_eq!(spy.lock().unwrap().terminal_calls, 1);
    // The terminal must leave the global command path intact, including Linux
    // Ctrl variants; commands must never be encoded as PTY control bytes.
    let written = runtime.writes.lock().unwrap().len();
    visual.update(|window, cx| {
        window.press(
            Shortcut::OpenSubagents.keystrokes(Platform::current())[0],
            cx,
        )
    });
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    assert_eq!(runtime.writes.lock().unwrap().len(), written);
    root.read_with(&visual, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let key =
            octarium_ui_subagents::host::browser_key(features.dock.registry().scope()).unwrap();
        assert!(
            features
                .dock
                .is_mounted(features.registrations.get(&key).unwrap(), cx)
        );
    });
    for (closing, switching) in [(true, false), (false, true)] {
        root.update(&mut visual, |root, _| {
            root.closing = closing;
            root.switching = switching;
        });
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.press(Shortcut::NewAgent.keystrokes(Platform::current())[0], cx);
            window.press(Shortcut::NewTerminal.keystrokes(Platform::current())[0], cx);
        });
        visual.run_until_parked();
        assert_eq!(spy.lock().unwrap().inputs.len(), 1);
        assert_eq!(spy.lock().unwrap().terminal_calls, 1);
    }
}
