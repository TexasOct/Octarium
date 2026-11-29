//! Rename is captured from the actual inactive-tab menu, never from selection.
use super::*;
use crate::{
    nsh::window::rename::Target,
    runtime::{
        rename::tests::{Harness, peer},
        snapshot::NativeTab,
    },
};

fn eligible_ui() -> (Harness, crate::ipc::fixtures::ScriptedControl, MenuHarness) {
    let peer = peer(|_| None);
    let mut harness = Harness::new(peer.control.clone());
    let connection = harness.detach();
    // The fixture installs its own observation, not the worker's initial
    // connecting publication. A timer must not replace the captured test rows.
    let _ = connection.take();
    CONNECTION.with(|slot| *slot.borrow_mut() = Some(connection));
    let mut ui = ui();
    run(&mut ui, |state| {
        state.model.update(|model| {
            for row in &model.sessions {
                model.session_tabs.insert(
                    row.key.clone(),
                    NativeTab {
                        settings_agent: Some("pi".into()),
                        ..NativeTab::default()
                    },
                );
            }
        });
    });
    (harness, peer, ui)
}

#[test]
fn inactive_context_rename_opens_only_the_captured_session_without_activation_or_creation() {
    for keyboard in [false, true] {
        let (_harness, _peer, mut ui) = eligible_ui();
        open(&mut ui, "a", keyboard);
        assert!(!ui.accessibility[&ui.labels["Rename…"]].state.disabled);
        ui.press("Rename…");
        assert!(ui.has_test_id("shared-naming-dialog"));
        assert!(ui.modals.is_empty(), "rename stays inside the app window");
        let input = *ui.inputs.keys().next().expect("production naming field");
        assert_eq!(ui.input_values[&input], "a");
        run(&mut ui, |state| {
            let naming = state.naming.get_untracked().expect("captured naming owner");
            let Target::Session(capture) = naming.capture else {
                panic!("must be the session form");
            };
            assert_eq!(capture.session.session, SessionId::new("a"));
            assert_eq!(capture.opening_incarnation, 1);
            assert_eq!(capture.agent, "pi");
            assert_eq!(
                state.selected.get_untracked().unwrap().session,
                SessionId::new("b")
            );
            assert_eq!(state.model.with_untracked(|m| m.sessions.len()), 2);
            assert_eq!(state.session_hosts().len(), 2);
            assert_eq!(state.topology.get_untracked().leaves().len(), 1);
            assert!(state.closes.get_untracked().requests.is_empty());
        });
        ui.press("Cancel");
        assert!(!ui.has_test_id("shared-naming-dialog"));
    }
}

#[test]
fn queued_rename_menu_callback_refuses_replaced_authority_incarnation_or_agent() {
    for mode in 0..4 {
        let (_harness, _peer, mut ui) = eligible_ui();
        open(&mut ui, "a", false);
        let rename = ui.labels["Rename…"];
        assert!(!ui.accessibility[&rename].state.disabled);
        run(&mut ui, move |state| {
            state.model.update(|model| match mode {
                0 => model.request += 1,
                1 => model.service.as_mut().unwrap().epoch += 1,
                2 => model.sessions[0].incarnation = Some(2),
                _ => {
                    let key = model.sessions[0].key.clone();
                    model.session_tabs.get_mut(&key).unwrap().settings_agent =
                        Some("codex-acp".into());
                }
            });
        });
        ui.core
            .component_event(rename, EventKind::Press, &EventPayload::None);
        ui.settle();
        assert!(!ui.has_test_id("shared-naming-dialog"));
        run(&mut ui, |state| {
            assert!(state.naming.get_untracked().is_none());
            assert_eq!(
                state.selected.get_untracked().unwrap().session,
                SessionId::new("b")
            );
            assert_eq!(state.session_hosts().len(), 2);
        });
    }
}
