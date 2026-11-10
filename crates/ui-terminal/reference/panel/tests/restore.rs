use octarium_api::{
    BackendId, ServiceId, WorkspaceKey,
    terminal_agents::{
        TerminalAgentKind, TerminalAgentRestore, TerminalAgentRunId, TerminalAgentSnapshot,
    },
};

use super::*;

fn snapshot(id: &WorkspaceTerminalId) -> TerminalAgentSnapshot {
    let backend = BackendId::parse("restore-test").unwrap();
    TerminalAgentSnapshot::starting(
        TerminalAgentRunId::new(
            ServiceId {
                backend: backend.clone(),
                epoch: 1,
            },
            id.clone(),
            1,
        ),
        WorkspaceKey {
            backend,
            workspace: octarium_domain::workspace::WorkspaceId::new(),
        },
        TerminalAgentKind::Pi,
    )
}

fn locator(panel: &TerminalPanel<Fixture>, cx: &App) -> Option<String> {
    let state = panel.dump(cx);
    let gpui_kit::component::dock::PanelInfo::Panel(value) = state.info else {
        panic!()
    };
    let crate::domain::workspace::DecodedPanelPayload::Known(
        WorkspacePanelPayload::ManagedTerminal { restore, .. },
    ) = crate::domain::workspace::decode_panel_payload(&value).unwrap()
    else {
        panic!("managed intent was lost")
    };
    restore.locator().map(str::to_owned)
}

#[gpui_kit::test]
fn pending_and_failed_restore_preserve_the_original_leaf_and_intent(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let id = WorkspaceTerminalId::new();
    let restore =
        TerminalAgentRestore::new(TerminalAgentKind::Pi).with_locator(Some("exact-target".into()));
    let leaf = octarium_ui_framework::encode_panel_state(&WorkspacePanelPayload::ManagedTerminal {
        id: id.clone(),
        restore: restore.clone(),
    });
    let original = leaf.clone();
    let (panel, cx) = cx.add_window_view(move |window, cx| {
        let mut panel =
            TerminalPanel::new_managed(id, PathBuf::from("/"), FailedFactory, restore, window, cx);
        panel.preserve_saved_leaf(leaf);
        panel
    });
    assert_eq!(panel.read_with(cx, |panel, cx| panel.dump(cx)), original);
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.error.as_deref(), Some("original launch failure 42"));
        assert_eq!(panel.dump(cx), original);
        assert!(panel.managed.is_some());
        assert!(panel.runtime().is_none());
    });
    assert!(!panel.update(cx, |panel, _| panel.claim_exit_close()));
}

#[gpui_kit::test]
fn observed_selection_replaces_or_clears_target_but_startup_unknown_does_not(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let id = WorkspaceTerminalId::new();
    let mut state = snapshot(&id);
    let runtime = Arc::new(Fixture::new());
    runtime.set_agent_snapshot(state.clone());
    let supplied = runtime.clone();
    let (panel, cx) = cx.add_window_view(move |window, cx| {
        TerminalPanel::new_managed(
            id,
            PathBuf::from("/"),
            Factory(supplied),
            TerminalAgentRestore::new(TerminalAgentKind::Pi).with_locator(Some("previous".into())),
            window,
            cx,
        )
    });
    cx.run_until_parked();
    assert!(
        panel.update(cx, |panel, _| panel.restore_changed()),
        "admitted managed intent also needs a capture"
    );
    panel.update(cx, |panel, _| panel.acknowledge_restore_capture());
    assert!(!panel.update(cx, |panel, _| panel.restore_changed()));
    assert_eq!(panel.read_with(cx, locator).as_deref(), Some("previous"));
    state.resume_observed = true;
    state.resume_locator = Some("selected-exact-target".into());
    runtime.set_agent_snapshot(state.clone());
    assert!(panel.update(cx, |panel, _| panel.restore_changed()));
    assert!(
        panel.update(cx, |panel, _| panel.restore_changed()),
        "a failed or skipped capture does not acknowledge metadata"
    );
    panel.update(cx, |panel, _| panel.acknowledge_restore_capture());
    assert!(!panel.update(cx, |panel, _| panel.restore_changed()));
    assert_eq!(
        panel.read_with(cx, locator).as_deref(),
        Some("selected-exact-target")
    );
    state.resume_locator = None;
    runtime.set_agent_snapshot(state);
    assert!(panel.update(cx, |panel, _| panel.restore_changed()));
    assert_eq!(panel.read_with(cx, locator), None);
    assert!(
        runtime.writes().is_empty(),
        "metadata never replays prompts into the PTY"
    );
}
