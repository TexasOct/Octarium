//! Retaining an unresolved original does not retain a dismissed UI's authority.
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

#[test]
fn dismissed_original_rejects_queued_close_and_inspect_callbacks_without_focus_or_rpc() {
    let mutations = Arc::new(AtomicUsize::new(0));
    let inspections = Arc::new(AtomicUsize::new(0));
    let mutation_count = mutations.clone();
    let inspection_count = inspections.clone();
    let peer = peer(move |request| match request.name.as_str() {
        octarium_wire::catalog::OPERATION_REGISTRY_COMMAND => {
            mutation_count.fetch_add(1, Ordering::SeqCst);
            Some(octarium_protocol::Outcome::Unknown {
                reason: "retained original is unresolved".into(),
            })
        }
        octarium_wire::lifecycle::OPERATION_REQUEST_OUTCOME => {
            inspection_count.fetch_add(1, Ordering::SeqCst);
            Some(octarium_protocol::Outcome::Unknown {
                reason: "no additional receipt".into(),
            })
        }
        _ => None,
    });
    let mut h = Harness::new(peer.control.clone());
    let mut ui = ui(&mut h, 700.0, false);
    ui.press("Rename captured");
    change(&mut ui, "New name");
    ui.press("Save");
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        h.pump();
        run(&mut ui, |state| state.poll_connection());
        if ui
            .texts
            .values()
            .any(|text| text.contains("Check the status instead of saving again"))
        {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let token = Rc::new(RefCell::new(None));
    let output = token.clone();
    run(&mut ui, move |state| {
        *output.borrow_mut() = Some(state.naming.get_untracked().unwrap().token);
    });
    let token = token.borrow_mut().take().unwrap();
    ui.press("Dismiss");
    assert!(!ui.has_test_id("shared-naming-dialog"));
    let hidden_token = token.clone();
    run(&mut ui, move |state| {
        let token = hidden_token;
        assert!(
            !state.name_is_current(&token),
            "dismissal revokes queued UI callbacks, not the original ticket"
        );
        // Deliver the same guards used by the mounted Check and Close callbacks.
        if state.name_is_current(&token) {
            state.check_name();
            state.cancel_name();
        }
        assert!(state.naming.get_untracked().is_some());
    });
    assert_eq!(ui.focused, Some(ui.labels["Drive naming"]));
    assert_eq!(inspections.load(Ordering::SeqCst), 0);
    assert_eq!(mutations.load(Ordering::SeqCst), 1);
    run(&mut ui, |state| assert!(state.resume_name()));
    let resumed_dialog = ui.test_ids["shared-naming-dialog"];
    run(&mut ui, move |state| {
        assert!(
            !state.name_is_current(&token),
            "resuming an original must not revive its dismissed presentation token"
        );
        if state.name_is_current(&token) {
            state.check_name();
            state.cancel_name();
        }
        let current = state.naming.get_untracked().unwrap();
        assert!(state.name_is_current(&current.token));
        assert!(state.resume_name());
        assert!(
            state.name_is_current(&current.token),
            "an already visible presentation keeps its current callbacks"
        );
        batch(|| {
            state.cancel_name();
            assert!(state.resume_name());
        });
        assert!(!state.name_is_current(&current.token));
    });
    assert_ne!(ui.test_ids["shared-naming-dialog"], resumed_dialog);
    assert_eq!(inspections.load(Ordering::SeqCst), 0);
    assert_eq!(mutations.load(Ordering::SeqCst), 1);
    ui.press("Dismiss");
    assert!(!ui.has_test_id("shared-naming-dialog"));
}
