mod visibility;

use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use super::*;

#[test]
fn dismissing_then_reopening_uses_window_owned_fields_and_retires_old_form_callbacks() {
    let peer = peer(|_| None);
    let mut h = Harness::new(peer.control.clone());
    let mut ui = ui(&mut h, 700.0, false);
    ui.press("Rename captured");
    let old_input = *ui.inputs.keys().next().unwrap();
    let old_token = Rc::new(RefCell::new(None));
    let token = old_token.clone();
    run(&mut ui, move |state| {
        *token.borrow_mut() = Some(state.naming.get_untracked().unwrap().token)
    });
    change(&mut ui, "Unsubmitted edit");
    ui.press("Cancel");
    ui.press("Rename captured");
    let token = old_token.borrow().as_ref().unwrap().clone();
    run(&mut ui, move |state| {
        assert!(!state.name_is_current(&token));
        let naming = state.naming.get_untracked().unwrap();
        assert_eq!(naming.value.get_untracked(), "Old name 🐙");
        assert_eq!(naming.phase.get_untracked(), None);
    });
    ui.core.component_event(
        old_input,
        EventKind::ChangeText,
        &EventPayload::Text {
            text: "Late edit".into(),
            count: 42,
        },
    );
    ui.core.component_event(
        old_input,
        EventKind::SubmitEditing,
        &EventPayload::Text {
            text: "Late edit".into(),
            count: 42,
        },
    );
    ui.settle();
    h.pump();
    run(&mut ui, |state| {
        assert_eq!(
            state.naming.get_untracked().unwrap().value.get_untracked(),
            "Old name 🐙"
        );
        assert_eq!(
            state.naming.get_untracked().unwrap().phase.get_untracked(),
            None
        );
        state.cancel_name();
    });
}

#[test]
fn late_confirmed_success_after_dismissal_never_steals_the_new_focus() {
    let (release, blocked) = mpsc::channel();
    let calls = Arc::new(Mutex::new(0));
    let count = calls.clone();
    let peer = peer(move |request| {
        if request.name.as_str() != octarium_wire::catalog::OPERATION_REGISTRY_COMMAND {
            return None;
        }
        *count.lock().unwrap() += 1;
        blocked.recv_timeout(Duration::from_secs(3)).unwrap();
        let capture = model().1;
        let receipt = octarium_api::CommandResult::WorkspaceRenamed {
            workspace: capture.workspace,
            name: "New name".into(),
            naming: octarium_domain::workspace::WorkspaceNaming {
                revision: 4,
                ..octarium_domain::workspace::WorkspaceNaming::user()
            },
            revision: 29,
        };
        Some(octarium_protocol::Outcome::Completed {
            body: serde_json::to_value(
                octarium_wire::catalog::WireCommandResult::try_from(&receipt).unwrap(),
            )
            .unwrap(),
        })
    });
    let mut h = Harness::new(peer.control.clone());
    let mut ui = ui(&mut h, 700.0, false);
    ui.press("Rename captured");
    change(&mut ui, "New name");
    ui.press("Save");
    h.pump();
    ui.press("Dismiss");
    run(&mut ui, |state| {
        assert!(
            !state
                .naming
                .get_untracked()
                .unwrap()
                .visible
                .get_untracked()
        )
    });
    let new_focus = ui.labels["Drive naming"];
    assert_eq!(ui.focused, Some(new_focus));
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let finished = Rc::new(std::cell::Cell::new(false));
    loop {
        h.pump();
        let observed = finished.clone();
        run(&mut ui, move |state| {
            state.poll_connection();
            observed.set(state.naming.get_untracked().is_none());
        });
        if finished.get() {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(ui.modals.is_empty());
    assert_eq!(ui.focused, Some(new_focus));
    assert_eq!(*calls.lock().unwrap(), 1);
}
