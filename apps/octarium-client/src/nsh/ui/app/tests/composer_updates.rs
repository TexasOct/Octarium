//! Drive the real retained composer and inspector, observing actual mount work.
use std::collections::HashSet;

use nsh_core::{EventKind, EventPayload, NodeId};
use octarium_ui_files::TreeProjectionModel;
use octarium_ui_sessions::composer::{
    port::SessionPort,
    protocol::{EditorEvent, EditorSnapshot, EventKind as EditorKind, Selection},
};

use super::*;
use crate::nsh::window::session::hosts::{
    SessionHost,
    tests::{Mailbox, fixture_session},
};

thread_local! {
    static STATE: RefCell<Option<(ViewState, SessionHost)>> = const { RefCell::new(None) };
    static ACTION: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static MAILBOX: RefCell<Option<Rc<Mailbox>>> = const { RefCell::new(None) };
}

#[component]
fn ComposerWorkspace() -> impl IntoElement {
    let mut state = ViewState::fixture_unavailable();
    let mailbox = Rc::new(Mailbox::default());
    MAILBOX.with(|slot| *slot.borrow_mut() = Some(mailbox.clone()));
    state.port = Some(mailbox as Rc<dyn SessionPort>);
    provide_context(style::CompositionVisualPolicy(state.composition_blocked()));
    provide_context(crate::nsh::ui::notifications::Notifications::new());
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    );
    state.attach_copy(copy.read_only());
    let host = fixture_session(&state, crate::nsh::ui::dock::tree::LeafId(0));
    state.model.update(|m| {
        let row = &mut m.sessions[0];
        row.composer.sendable = true;
        row.composer.removable = true;
        row.composer.text = "draft".into();
        m.status = crate::nsh::model::Status::Observing;
        let workspace = m.selected.clone().unwrap();
        let mut tree =
            octarium_ui_files::FilesTreeModel::new(workspace.workspace.clone(), "root", []);
        let load = tree.begin_root_load().unwrap();
        tree.apply_loaded(
            &load,
            vec![octarium_ui_files::WorkspaceNode {
                name: "src".into(),
                relative_path: "src".into(),
                is_directory: true,
                is_symlink: false,
                size: None,
                modified: None,
            }],
        )
        .unwrap();
        m.files.scope = Some(octarium_ui_files::browser::FilesScope {
            workspace,
            request: m.request,
            incarnation: 1,
        });
        m.files.tree = tree.projection();
    });
    let pane = Pane::new(&state);
    let layout = Layout::new(&state, &pane);
    STATE.with(|s| *s.borrow_mut() = Some((state.clone(), host)));
    view()
        .w_full()
        .h_full()
        .child(
            view()
                .optional_label(Some("Composer test action".into()))
                .on_press(|| ACTION.with(|a| a.borrow_mut().take().unwrap())()),
        )
        .child(
            workspace_area(&state, &layout, signal(false)).child(
                workspace_frame(layout.compact)
                    .child(workspace_tiles(
                        state.clone(),
                        layout.clone(),
                        computed(|| Some("monospace".into())),
                        computed(|| "monospace".into()),
                        computed(|| "monospace".into()),
                        copy.read_only(),
                        None,
                    ))
                    .child(
                        workspace_inspector(state.clone(), layout.clone(), copy.read_only())
                            .optional_label(Some("Composer test inspector".into()))
                            .child(files(state.clone(), layout.clone(), copy.read_only()))
                            .child(subagents(state.clone(), layout.clone(), copy.read_only()))
                            .child(git(state, layout, copy.read_only())),
                    ),
            ),
        )
}

fn run<T: 'static>(app: &mut MenuHarness, f: impl FnOnce() -> T + 'static) -> T {
    let result = Rc::new(RefCell::new(None));
    let out = result.clone();
    ACTION.with(|a| *a.borrow_mut() = Some(Box::new(move || *out.borrow_mut() = Some(f()))));
    assert!(app.core.component_event(
        app.labels["Composer test action"],
        EventKind::Press,
        &EventPayload::None
    ));
    app.settle();
    result.borrow_mut().take().unwrap()
}
fn emit(app: &mut MenuHarness, kind: EditorKind, text: &str, marked: bool, head: usize) {
    let (id, proposal) = app
        .components
        .iter()
        .find(|(_, name)| name.as_str() == octarium_ui_sessions::composer::macos::NAME)
        .map(|(id, _)| {
            (
                *id,
                serde_json::from_value::<octarium_ui_sessions::composer::binding::Proposal>(
                    app.component_props[id]["proposal"].clone(),
                )
                .unwrap(),
            )
        })
        .unwrap();
    let event = EditorEvent {
        kind,
        request_id: Some(proposal.request.request_id),
        source: Some(proposal.source),
        authority_request: Some(proposal.authority_request),
        current: EditorSnapshot {
            text: text.into(),
            selection: Selection { anchor: head, head },
            editable: proposal.request.editable,
        },
        marked,
    };
    assert!(app.core.component_event(
        id,
        EventKind::NativeEvent,
        &EventPayload::Native {
            name: "editor".into(),
            data: serde_json::to_value(event).unwrap()
        }
    ));
    app.settle();
}
fn ancestors(app: &MenuHarness, node: NodeId) -> HashSet<NodeId> {
    let mut nodes = HashSet::new();
    let mut current = node;
    while let Some(parent) = app.parents.get(&current) {
        assert!(nodes.insert(*parent), "mounted hierarchy must not cycle");
        current = *parent;
    }
    nodes
}

fn descendants(app: &MenuHarness, root: NodeId) -> HashSet<NodeId> {
    let mut nodes = HashSet::from([root]);
    loop {
        let before = nodes.len();
        for (child, parent) in &app.parents {
            if nodes.contains(parent) {
                nodes.insert(*child);
            }
        }
        if nodes.len() == before {
            return nodes;
        }
    }
}

#[test]
fn send_replaces_native_composer_without_replacing_the_reading_scroll() {
    let mut app = MenuHarness::new(&Root::new::<ComposerWorkspace>(|| ()), 1600., 1000.);
    let reading_scrolls = app.vertical_scrolls.clone();
    assert!(
        !reading_scrolls.is_empty(),
        "the production reading must be mounted"
    );
    let composers = |app: &MenuHarness| {
        app.components
            .iter()
            .filter(|(_, name)| name.as_str() == octarium_ui_sessions::composer::macos::NAME)
            .map(|(id, _)| *id)
            .collect::<HashSet<_>>()
    };
    let mut previous = composers(&app);
    assert!(!previous.is_empty());
    for incarnation in [2, 3] {
        run(&mut app, move || {
            STATE.with(|slot| {
                let borrowed = slot.borrow();
                let state = &borrowed.as_ref().unwrap().0;
                let mut next = state.model.get_untracked();
                next.sessions[0].incarnation = Some(incarnation);
                next.sessions[0].composer.binding = incarnation;
                next.sessions[0].composer.restoration = incarnation;
                batch(|| {
                    crate::nsh::window::session::hosts::tests::publish_fixture_model(state, next)
                });
                assert_eq!(
                    state.selected_host().unwrap().id.incarnation,
                    Some(incarnation)
                );
            })
        });
        assert!(
            reading_scrolls.is_subset(&app.vertical_scrolls),
            "SEND deleted an already mounted scroll; newly keyed composers may add their own scrolls"
        );
        let current = composers(&app);
        assert!(
            current.difference(&previous).next().is_some(),
            "native custody must still be incarnation keyed"
        );
        previous = current;
    }
}

#[test]
fn marked_text_and_selection_updates_do_not_repaint_unchanged_sibling_controls() {
    let mut app = MenuHarness::new(&Root::new::<ComposerWorkspace>(|| ()), 1600., 1000.);
    emit(&mut app, EditorKind::Adopted, "draft", false, 5);
    let mut labels = octarium_i18n::I18n::new(SupportedLocale::EnUs);
    let send = app.labels[&labels.tr(
        octarium_i18n::message::MessageId::SessionSendAccessibility,
        &[],
    )];
    let add = app.labels[&labels.tr(
        octarium_i18n::message::MessageId::ComposerAttachmentAdd,
        &[],
    )];
    let inspector = descendants(&app, app.labels["Composer test inspector"]);
    let mut siblings = descendants(&app, send);
    siblings.extend(descendants(&app, add));
    siblings.extend(inspector);
    // Start of composition genuinely disables controls. Only subsequent updates
    // with the same admission state must avoid repainting these siblings.
    emit(&mut app, EditorKind::Changed, "draft候", true, 6);
    app.updates.clear();
    for (text, head) in [
        ("draft候选", 7),
        ("draft候選", 7),
        ("draft候選", 6),
        ("draft候選", 7),
    ] {
        emit(&mut app, EditorKind::Changed, text, true, head);
    }
    let redundant: Vec<_> = app
        .updates
        .iter()
        .filter(|(id, kind)| {
            siblings.contains(id)
                && matches!(
                    *kind,
                    "props" | "style" | "text" | "canvas" | "label" | "create" | "delete"
                )
        })
        .collect();
    assert!(
        redundant.is_empty(),
        "unchanged composer/inspector siblings repainted: {redundant:?}"
    );
    let composing = run(&mut app, || {
        STATE.with(|s| s.borrow().as_ref().unwrap().1.composer.composing().get())
    });
    assert!(composing);
}

fn settle_editor(app: &mut MenuHarness) {
    run(app, || {
        STATE.with(|s| {
            MAILBOX.with(|m| {
                m.borrow()
                    .as_ref()
                    .unwrap()
                    .settle_editor(&s.borrow().as_ref().unwrap().0);
            })
        })
    });
}

fn composer_actions(app: &MenuHarness) -> [NodeId; 2] {
    let mut labels = octarium_i18n::I18n::new(SupportedLocale::EnUs);
    [
        app.labels[&labels.tr(
            octarium_i18n::message::MessageId::SessionSendAccessibility,
            &[],
        )],
        app.labels[&labels.tr(
            octarium_i18n::message::MessageId::ComposerAttachmentAdd,
            &[],
        )],
    ]
}

#[test]
fn ordinary_edit_skin_does_not_hide_revoked_or_unavailable_controls() {
    for fence in 0..5 {
        let mut app = MenuHarness::new(&Root::new::<ComposerWorkspace>(|| ()), 1600., 1000.);
        emit(&mut app, EditorKind::Adopted, "draft", false, 5);
        settle_editor(&mut app);
        let actions = composer_actions(&app);
        emit(&mut app, EditorKind::Changed, "draftx", false, 6);
        for id in actions {
            assert!(app.accessibility[&id].state.disabled);
            assert_eq!(app.styles[&id].opacity, 1.0);
        }
        run(&mut app, move || {
            STATE.with(|s| {
                s.borrow()
                    .as_ref()
                    .unwrap()
                    .0
                    .model
                    .update(|model| match fence {
                        0 => {
                            let composer = &mut model.sessions[0].composer;
                            composer.sendable = false;
                            composer.editable = false;
                            composer.removable = false;
                        }
                        1 => model.connected = false,
                        2 => model.request += 1,
                        3 => model.sessions[0].composer.binding += 1,
                        _ => model.sessions[0].generation = Some(2),
                    });
            })
        });
        for id in actions {
            assert!(
                app.accessibility[&id].state.disabled,
                "revocation fence {fence}"
            );
            assert_eq!(
                app.styles[&id].opacity,
                octarium_ui_theme::design::state::DISABLED_OPACITY,
                "revocation fence {fence}"
            );
        }
    }
}

#[test]
fn empty_draft_changes_send_appearance_once_instead_of_per_edit() {
    let mut app = MenuHarness::new(&Root::new::<ComposerWorkspace>(|| ()), 1600., 1000.);
    emit(&mut app, EditorKind::Adopted, "draft", false, 5);
    settle_editor(&mut app);
    let [send, add] = composer_actions(&app);
    emit(&mut app, EditorKind::Changed, "", false, 0);
    assert_eq!(
        app.styles[&send].opacity, 1.0,
        "local sync alone does not dim"
    );
    settle_editor(&mut app);
    settle_editor(&mut app);
    // Sendability is worker authority, not guessed from the editor's text.
    run(&mut app, || {
        STATE.with(|s| {
            s.borrow().as_ref().unwrap().0.model.update(|m| {
                m.sessions[0].composer.sendable = false;
            })
        })
    });
    assert!(app.accessibility[&send].state.disabled);
    assert_eq!(
        app.styles[&send].opacity,
        octarium_ui_theme::design::state::DISABLED_OPACITY
    );
    assert!(
        !app.accessibility[&add].state.disabled,
        "empty draft still accepts attachments"
    );
    // The worker's unready publication and the user's own keystroke cannot be
    // told apart from the row, so the ordinary transaction keeps the ready ink;
    // the settled authority below still dims through the command gate.
    emit(&mut app, EditorKind::Changed, "x", false, 1);
    assert_eq!(app.styles[&send].opacity, 1.0);
    assert!(
        app.accessibility[&send].state.disabled,
        "the ready ink grants no authority"
    );
    settle_editor(&mut app);
    settle_editor(&mut app);
    assert_eq!(
        app.styles[&send].opacity,
        octarium_ui_theme::design::state::DISABLED_OPACITY,
        "settled worker authority still dims"
    );
    run(&mut app, || {
        STATE.with(|s| {
            s.borrow().as_ref().unwrap().0.model.update(|m| {
                m.sessions[0].composer.sendable = true;
            })
        })
    });
    assert!(!app.accessibility[&send].state.disabled);
    assert_eq!(app.styles[&send].opacity, 1.0);
}

#[test]
fn ordinary_append_and_delete_keep_surrounding_chrome_stable_through_edit_ack() {
    let mut app = MenuHarness::new(&Root::new::<ComposerWorkspace>(|| ()), 1600., 1000.);
    emit(&mut app, EditorKind::Adopted, "draft", false, 5);
    // The first frame must deliver the real initial Adopted/Bound receipt before
    // typing begins; native adoption itself is not worker admission.
    run(&mut app, || {
        STATE.with(|s| {
            MAILBOX.with(|m| {
                m.borrow()
                    .as_ref()
                    .unwrap()
                    .settle_editor(&s.borrow().as_ref().unwrap().0);
            })
        })
    });
    let mut labels = octarium_i18n::I18n::new(SupportedLocale::EnUs);
    let send = app.labels[&labels.tr(
        octarium_i18n::message::MessageId::SessionSendAccessibility,
        &[],
    )];
    let add = app.labels[&labels.tr(
        octarium_i18n::message::MessageId::ComposerAttachmentAdd,
        &[],
    )];
    let close = app
        .labels
        .iter()
        .find(|(label, _)| label.contains("Close") && label.contains("session"))
        .map(|(_, id)| *id)
        .unwrap();
    let tree = app.labels["Toggle directory src"];
    let targets = [send, add, close, tree];
    let mut nodes = HashSet::new();
    for id in targets {
        nodes.extend(descendants(&app, id));
        nodes.extend(ancestors(&app, id));
    }
    let baseline: Vec<_> = targets.iter().map(|id| app.styles[id].clone()).collect();
    app.updates.clear();
    for text in ["draftx", "draft", "drafty", "draft"] {
        emit(&mut app, EditorKind::Changed, text, false, text.len());
        assert!(
            app.accessibility[&send].state.disabled,
            "pending edits must still block Send"
        );
        assert!(
            app.accessibility[&add].state.disabled,
            "pending edits must still block attachments"
        );
        assert_eq!(
            targets
                .iter()
                .map(|id| app.styles[id].clone())
                .collect::<Vec<_>>(),
            baseline
        );
        let pending = run(&mut app, || {
            STATE.with(|s| {
                let state = s.borrow();
                let host = &state.as_ref().unwrap().1;
                (
                    host.composer.ordinary_edit_sync(),
                    host.composer.permission_source().is_none(),
                )
            })
        });
        assert_eq!(
            pending,
            (true, true),
            "stable appearance grants no command authority"
        );
        // Real cadence: the mailbox publishes the admitted draft before the
        // exact receipt, so the row is visibly unready for at least one frame.
        run(&mut app, || {
            STATE.with(|s| {
                MAILBOX.with(|m| {
                    let state = s.borrow();
                    m.borrow()
                        .as_ref()
                        .unwrap()
                        .publish_pending_editor(&state.as_ref().unwrap().0);
                })
            })
        });
        let published = run(&mut app, || {
            STATE.with(|s| {
                let state = s.borrow();
                let host = &state.as_ref().unwrap().1;
                let unready = host
                    .composer
                    .current()
                    .with(|row| row.as_ref().is_some_and(|row| !row.composer.sendable));
                (unready, host.composer.ordinary_edit_transient())
            })
        });
        assert_eq!(
            published,
            (true, true),
            "published-but-unacknowledged draft must not withdraw the skin"
        );
        assert!(
            app.accessibility[&send].state.disabled,
            "the unacknowledged frame grants no authority"
        );
        assert_eq!(
            targets
                .iter()
                .map(|id| app.styles[id].clone())
                .collect::<Vec<_>>(),
            baseline
        );
        run(&mut app, || {
            STATE.with(|s| {
                MAILBOX.with(|m| {
                    m.borrow()
                        .as_ref()
                        .unwrap()
                        .settle_editor(&s.borrow().as_ref().unwrap().0);
                })
            })
        });
        // The retained HostModel projection is reactive: the next frame sees
        // the just-published edit version and can retire the exact ACK.
        run(&mut app, || {
            STATE.with(|s| {
                MAILBOX.with(|m| {
                    m.borrow()
                        .as_ref()
                        .unwrap()
                        .settle_editor(&s.borrow().as_ref().unwrap().0);
                })
            })
        });
        assert!(
            !app.accessibility[&send].state.disabled,
            "exact edit ACK must restore Send admission"
        );
        assert!(
            !app.accessibility[&add].state.disabled,
            "exact edit ACK must restore attachment admission"
        );
    }
    let updates: Vec<_> = app
        .updates
        .iter()
        .filter(|(id, kind)| {
            nodes.contains(id)
                && matches!(*kind, "style" | "canvas" | "frame" | "create" | "delete")
        })
        .collect();
    assert!(
        updates.is_empty(),
        "ordinary edits repainted chrome: {updates:?}"
    );
    assert_eq!(
        targets
            .iter()
            .map(|id| app.styles[id].clone())
            .collect::<Vec<_>>(),
        baseline
    );
}
