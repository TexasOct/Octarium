use std::cell::Cell;

use nsh_core::element::reactive::{Runtime, create_root};

use crate::nsh::window::focus::*;

fn run(test: impl FnOnce(ViewState, octarium_api::SessionKey, octarium_api::SessionKey)) {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, state) = create_root(ViewState::fixture_unavailable);
    let (state, a, b) = crate::nsh::window::drag::tests::populate(state);
    test(state, a, b);
    owner.dispose();
}

#[test]
fn replaced_registration_survives_old_owner_cleanup() {
    run(|state, _, selected| {
        let first = state.clone();
        let key = selected.clone();
        let (old_owner, ()) = create_root(move || {
            first.register_content_focus(
                key.workspace.clone(),
                PaneItem::Session(key),
                FocusTarget::Composer,
                Rc::new(|| {}),
            )
        });
        let calls = Rc::new(Cell::new(0));
        let count = calls.clone();
        let second = state.clone();
        let key = selected.clone();
        let (new_owner, ()) = create_root(move || {
            second.register_content_focus(
                key.workspace.clone(),
                PaneItem::Session(key),
                FocusTarget::Composer,
                Rc::new(move || count.set(count.get() + 1)),
            )
        });
        old_owner.dispose();
        let focus = LayoutFocus {
            leaf: 0,
            target: FocusTarget::Composer,
        };
        assert!(
            !state.restore_content_focus(&selected.workspace, &focus),
            "dispatch without acknowledgement is not success"
        );
        assert_eq!(calls.get(), 1);
        state.observe_content_focus(
            &selected.workspace,
            &PaneItem::Session(selected.clone()),
            FocusTarget::Composer,
        );
        assert!(state.restore_content_focus(&selected.workspace, &focus));
        assert_eq!(
            state.focused_content.get_untracked(),
            Some((selected.workspace.clone(), focus))
        );
        new_owner.dispose();
        assert!(state.content_focus.borrow().is_empty());
    });
}

#[test]
fn focus_observation_rejects_other_workspace_and_unselected_tab() {
    run(|state, unselected, selected| {
        state.observe_content_focus(
            &selected.workspace,
            &PaneItem::Session(unselected),
            FocusTarget::Composer,
        );
        assert!(state.focused_content.get_untracked().is_none());
        let other = WorkspaceKey {
            backend: selected.workspace.backend.clone(),
            workspace: octarium_domain::workspace::WorkspaceId::parse("other").unwrap(),
        };
        state.observe_content_focus(&other, &PaneItem::Session(selected), FocusTarget::Composer);
        assert!(state.focused_content.get_untracked().is_none());
    });
}
