//! The titlebar status action resumes the original rename.
use std::{cell::RefCell, rc::Rc};

use nsh_core::{AccessibilityRole, element::Root};
use octarium_domain::settings::locale::SupportedLocale;
use octarium_i18n::I18n;

use super::*;
use crate::{
    nsh::ui::shell::menu::tests::MenuHarness,
    runtime::{
        Connection,
        rename::{
            Phase,
            tests::{Harness, model, peer},
        },
    },
};

type Action = Box<dyn FnOnce(ViewState)>;
thread_local! {
    static CONNECTION: RefCell<Option<Connection>> = const { RefCell::new(None) };
    static ACTION: RefCell<Option<Action>> = const { RefCell::new(None) };
}

#[component]
fn Fixture() -> impl IntoElement {
    let state = ViewState::fixture(CONNECTION.with(|s| s.borrow_mut().take().unwrap()));
    let (mut facts, capture) = model();
    // Selection admission is the production coordinator, not a fabricated
    // model.selected field. The detached worker performs no acquisition.
    state.select_workspace(capture.workspace.clone());
    let request = state.model.with_untracked(|m| m.request);
    facts.request = request;
    facts.registry_request = Some(request);
    facts.selected = Some(capture.workspace);
    state.model.set(facts.into());
    let copy = signal_with(
        Rc::new(RefCell::new(I18n::new(SupportedLocale::EnUs))),
        SignalEquals::Never,
    );
    let drive = state.clone();
    view()
        .flex_col()
        .w_full()
        .h_full()
        .child(naming_status(state.clone(), copy.read_only()))
        .child(
            nsh_base::button()
                .accessibility_label("Drive header")
                .on_press(move || ACTION.with(|s| s.borrow_mut().take().unwrap())(drive.clone())),
        )
        .child(crate::nsh::ui::shell::naming::naming(
            state,
            copy.read_only(),
        ))
}

fn ui(h: &mut Harness) -> MenuHarness {
    CONNECTION.with(|s| *s.borrow_mut() = Some(h.detach()));
    MenuHarness::new(&Root::new::<Fixture>(|| ()), 700.0, 600.0)
}
fn run(ui: &mut MenuHarness, f: impl FnOnce(ViewState) + 'static) {
    ACTION.with(|s| *s.borrow_mut() = Some(Box::new(f)));
    ui.press("Drive header");
}

#[test]
fn status_action_reopens_the_same_hidden_original_even_after_selection_disappears() {
    let peer = peer(|_| None);
    let mut h = Harness::new(peer.control.clone());
    let mut ui = ui(&mut h);
    assert!(!ui.labels.contains_key("Rename…"));
    let identity = Rc::new(RefCell::new(None));
    let saved = identity.clone();
    run(&mut ui, move |state| {
        let (request, service, key) = state.model.with_untracked(|m| {
            (
                m.request,
                m.registry_service.clone(),
                m.selected.clone().unwrap(),
            )
        });
        state.rename_workspace(request, service, key, element_ref());
        let naming = state.naming.get_untracked().unwrap();
        *saved.borrow_mut() = Some(naming.token.clone());
        naming
            .phase
            .set(Some(Phase::Unknown("original reply unavailable".into())));
        state.cancel_name();
        state.model.update(|m| {
            m.connected = false;
            m.workspaces.clear();
            m.selected = None;
        });
    });
    assert!(ui.modals.is_empty());
    let status = ui.labels["Rename status…"];
    assert_eq!(ui.accessibility[&status].role, AccessibilityRole::Button);
    ui.focus(status);
    ui.key("enter");
    assert_eq!(ui.modals.len(), 1);
    let saved = identity.borrow().as_ref().unwrap().clone();
    run(&mut ui, move |state| {
        assert!(state.name_is_current(&saved));
        let naming = state.naming.get_untracked().unwrap();
        assert!(naming.visible.get_untracked());
        assert!(matches!(
            naming.phase.get_untracked(),
            Some(Phase::Unknown(_))
        ));
    });
    assert!(!ui.inputs.values().next().unwrap().editable);
    assert!(ui.accessibility[&ui.labels["Save"]].state.disabled);
}
