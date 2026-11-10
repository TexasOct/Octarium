//! Actual search trigger, keyboard/filtering and retained cross-workspace targets.
use super::*;

fn shortcut() -> &'static str {
    if cfg!(target_os = "macos") {
        "cmd-k"
    } else {
        "ctrl-k"
    }
}
fn settings_shortcut() -> &'static str {
    if cfg!(target_os = "macos") {
        "cmd-,"
    } else {
        "ctrl-,"
    }
}
const FIRST: &str = "search-result-5:first-workspace";
const SECOND: &str = "search-result-6:second-workspace";
const FIRST_SESSION: &str = "search-result-5:first-7:session-6:anchor";

#[gpui_kit::test]
fn search_filters_by_name_and_context_and_escape_restores_trigger(cx: &mut TestAppContext) {
    let (root, _, visual) = navigation_app(cx, true);
    settle(&root, visual);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("navigator-search", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-search").is_some());
        let header = window.find("popup-search-header").bounds();
        let field = window.find("popup-search-frame").bounds();
        assert!(field.left() > header.left() && field.right() < header.right());
        assert!(window.find("popup-search-input").focused() == Some(true));
        window.input("sEcOnD", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(SECOND).is_some());
        assert!(window.try_find(FIRST).is_none());
        window.press("secondary-a", cx);
        window.input("no-such-workspace", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(SECOND).is_none());
        assert!(window.find("workspace-search-empty").visible());
        window.press("escape", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-search").is_none());
        assert_eq!(window.find("navigator-search").focused(), Some(true));
        window.press(shortcut(), cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.input("PROJECT", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(FIRST).is_some());
        assert!(window.try_find(SECOND).is_some());
        window.click(SECOND, cx);
    });
    settle(&root, visual);
    root.read_with(visual, |root, _| {
        assert!(root.workspace_search.is_none());
        assert_eq!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .typed_client_scope()
                .unwrap()
                .0
                .workspace
                .as_str(),
            "second"
        );
    });
}

#[gpui_kit::test]
fn keyboard_search_selects_resident_tab_without_recreating_its_session(cx: &mut TestAppContext) {
    let (root, _, visual) = navigation_app(cx, true);
    settle(&root, visual);
    let session = octarium_domain::SessionId::new("anchor");
    let (resource, panel) = root.update_in(visual, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        features.open_session(&session, None, window, cx).unwrap();
        features
            .sessions
            .set_draft(
                &session,
                octarium_domain::session::DraftMode::Prompt,
                "Keep my draft".into(),
                cx,
            )
            .unwrap();
        (
            features.sessions.read().resource(&session).unwrap(),
            features
                .sessions
                .read()
                .panel(&session)
                .unwrap()
                .entity_id(),
        )
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("second", cx);
    });
    settle(&root, visual);
    visual.update(|window, cx| {
        window.press(shortcut(), cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-search").is_some());
        // Both visited fixtures have an "anchor" tab. Filtered coordinates
        // must still activate the original workspace+panel, not a row index.
        window.input("anchor", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(FIRST_SESSION).is_some());
        window.press("down", cx);
        window.press("up", cx);
        window.press("enter", cx);
    });
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert_eq!(
            features
                .sessions
                .read()
                .typed_client_scope()
                .unwrap()
                .0
                .workspace
                .as_str(),
            "first"
        );
        assert_eq!(
            features
                .sessions
                .read()
                .resource(&session)
                .unwrap()
                .entity_id(),
            resource.entity_id()
        );
        assert_eq!(
            features
                .sessions
                .read()
                .panel(&session)
                .unwrap()
                .entity_id(),
            panel
        );
        resource.read_with(cx, |resource, _| {
            assert_eq!(resource.drafts().prompt, "Keep my draft")
        });
        assert!(root.pending_search.is_none());
    });
    let focus = root.read_with(visual, |root, cx| {
        use gpui_kit::Focusable as _;
        root.selected
            .as_ref()
            .unwrap()
            .sessions
            .read()
            .panel(&session)
            .unwrap()
            .read(cx)
            .focus_handle(cx)
    });
    visual.update(|window, cx| {
        assert!(
            focus.contains_focused(window, cx),
            "result activation focuses the destination, not the old trigger"
        );
    });
}

#[gpui_kit::test]
fn search_and_settings_shortcuts_work_when_navigation_is_hidden(cx: &mut TestAppContext) {
    let (root, _, visual) = navigation_app(cx, true);
    settle(&root, visual);
    visual.update(|window, cx| {
        window.render_frame(cx);
        for _ in 0..30 {
            if window.find("toggle-sessions").focused() == Some(true) {
                break;
            }
            window.press("tab", cx);
        }
        assert_eq!(window.find("toggle-sessions").focused(), Some(true));
        window.press("enter", cx);
        window.press(shortcut(), cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-search").is_some());
        window.press(shortcut(), cx);
        window.press("escape", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("workspace-search").is_none(),
            "repeated shortcut must not stack dialogs"
        );
        assert_eq!(window.find("toggle-sessions").focused(), Some(true));
        window.press(settings_shortcut(), cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-done").is_some());
        window.press("escape", cx);
    });
}
