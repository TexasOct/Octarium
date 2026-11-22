use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::SystemTime,
};

use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, element::Root, time::Clock,
};

use super::*;

#[derive(Clone)]
struct Fixture {
    editor: Editor,
    registered: Rc<RefCell<Vec<Editor>>>,
    available: Rc<Cell<bool>>,
    admitted: Rc<Cell<bool>>,
    scope: Rc<RefCell<FilesScope>>,
    composing: Rc<Cell<bool>>,
    source_location: Rc<Cell<Option<(u32, u32, u32)>>>,
    // Model the platform's count-fenced InputValue contract, not an OS readback.
    inputs: Rc<RefCell<HashMap<NodeId, (String, u32)>>>,
}
thread_local! {
    static FIXTURE: RefCell<Option<Fixture>> = const { RefCell::new(None) };
}

#[component]
fn HostFixture() -> impl IntoElement {
    let fixture = FIXTURE.with(|slot| slot.borrow().clone().unwrap());
    let registered = fixture.registered.clone();
    let available = fixture.available.clone();
    let editors: RetainedEditors =
        Rc::new(move || available.get().then(|| registered.borrow().clone()));
    let window_scope: DocumentScope = Rc::new(move |_, editor| {
        (fixture.available.get()
            && fixture.admitted.get()
            && fixture.registered.borrow().contains(editor))
        .then(|| fixture.scope.borrow().clone())
    });
    let composing = signal(false);
    let observed = fixture.composing;
    effect(move || observed.set(composing.get()));
    let swapped = signal(false);
    let line_jump = signal(None);
    let source_location = fixture.source_location;
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            octarium_domain::settings::locale::SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    )
    .read_only();
    view()
        .relative()
        .w(px(900.0))
        .h(px(700.0))
        .child(document_hosts(
            editors,
            None,
            composing,
            copy,
            window_scope,
            line_jump,
            move |host| {
                let first = host.key.file.as_path() == Path::new("first.rs");
                let probes = (host.key.file.as_path() == Path::new("second.md")).then(|| {
                    let source = host.source;
                    let location = source_location.clone();
                    let key = host.key.clone();
                    let editor = host.editor.clone();
                    view()
                        .flex_row()
                        .child(
                            nsh_base::button()
                                .accessibility_label(|| Some("Jump to line 49".into()))
                                .on_press(move || {
                                    line_jump.set(Some(DocumentLineJump {
                                        key: key.clone(),
                                        editor: editor.clone(),
                                        scope: editor.view().scope.unwrap(),
                                        line: 49,
                                    }));
                                }),
                        )
                        .child(
                            nsh_base::button()
                                .accessibility_label(|| Some("Read source location".into()))
                                .on_press(move || {
                                    let api = source.api::<nsh_base::editor::EditorApi>().unwrap();
                                    let visible = api.visible_range();
                                    location.set(Some((
                                        api.selections()[0].head.line,
                                        visible.start.line,
                                        visible.end.line,
                                    )));
                                }),
                        )
                });
                view()
                    .absolute()
                    .top(px(0.0))
                    .w(px(430.0))
                    .h(px(620.0))
                    .left(move || px(if first != swapped.get() { 0.0 } else { 450.0 }))
                    .children(probes)
                    .child(host.body)
                    .into_element()
            },
        ))
        .child(
            nsh_base::button()
                .accessibility_label(|| Some("Swap document rectangles".into()))
                .absolute()
                .bottom(px(0.0))
                .on_press(move || swapped.update(|value| *value = !*value)),
        )
}

fn collect(core: &mut Core<ApproxTextEngine>, labels: &mut HashMap<NodeId, String>) {
    if let Some(batch) = core.commit() {
        for item in batch.items {
            match item {
                MountItem::ViewProps { id, props } => {
                    labels.remove(&id);
                    if let Some(label) = props.accessibility.label {
                        labels.insert(id, label.to_string());
                    }
                }
                MountItem::AccessibilityLabel { id, label } => {
                    labels.remove(&id);
                    if let Some(label) = label {
                        labels.insert(id, label.to_string());
                    }
                }
                MountItem::InputValue { id, text, count } => {
                    FIXTURE.with(|slot| {
                        let fixture = slot.borrow();
                        let mut inputs = fixture.as_ref().unwrap().inputs.borrow_mut();
                        if inputs.get(&id).is_none_or(|(_, known)| *known <= count) {
                            inputs.insert(id, (text, count));
                        }
                    });
                }
                MountItem::Delete { id } => {
                    labels.remove(&id);
                    FIXTURE.with(|slot| {
                        slot.borrow()
                            .as_ref()
                            .unwrap()
                            .inputs
                            .borrow_mut()
                            .remove(&id);
                    });
                }
                _ => {}
            }
        }
    }
}

fn id(labels: &HashMap<NodeId, String>, label: &str) -> NodeId {
    let matches: Vec<_> = labels
        .iter()
        .filter(|(_, value)| value.as_str() == label)
        .collect();
    assert_eq!(matches.len(), 1, "expected one live {label}: {labels:?}");
    *matches[0].0
}

fn tick(core: &mut Core<ApproxTextEngine>, clock: &Clock, labels: &mut HashMap<NodeId, String>) {
    core.run_component_tasks();
    clock.advance_to(clock.now() + Duration::from_millis(20));
    core.run_component_tasks();
    collect(core, labels);
    // Mirror the engine: Core queues layouts rather than dispatching them during commit.
    let mut events = Vec::new();
    core.take_events(&mut events);
    for event in events {
        match event {
            nsh_core::element::JsEvent::Event(id, kind, payload) => {
                core.component_event(id, kind, &payload);
            }
            nsh_core::element::JsEvent::LayoutListener {
                host,
                id,
                listener,
                frame,
            } => {
                core.component_layout(host, id, &listener, frame);
            }
            _ => {}
        }
    }
}

fn mounted() -> (
    Core<ApproxTextEngine>,
    Fixture,
    crate::browser::FilesScope,
    HashMap<NodeId, String>,
) {
    mount_documents(crate::editor::tests::mounted_documents(&[
        "first.rs",
        "second.rs",
    ]))
}

fn mount_documents(
    (editor, scope): (Editor, crate::browser::FilesScope),
) -> (
    Core<ApproxTextEngine>,
    Fixture,
    crate::browser::FilesScope,
    HashMap<NodeId, String>,
) {
    let fixture = Fixture {
        registered: Rc::new(RefCell::new(vec![editor.clone()])),
        editor,
        available: Rc::new(Cell::new(true)),
        admitted: Rc::new(Cell::new(true)),
        scope: Rc::new(RefCell::new(scope.clone())),
        composing: Rc::new(Cell::new(false)),
        source_location: Rc::new(Cell::new(None)),
        inputs: Rc::new(RefCell::new(HashMap::new())),
    };
    FIXTURE.with(|slot| *slot.borrow_mut() = Some(fixture.clone()));
    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size::new(Points(900.0), Points(700.0)),
    );
    core.set_content_culling(false);
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<HostFixture>(|| ()));
    let mut labels = HashMap::new();
    collect(&mut core, &mut labels);
    (core, fixture, scope, labels)
}

fn change(core: &mut Core<ApproxTextEngine>, input: NodeId, text: &str, count: u32) {
    FIXTURE.with(|slot| {
        slot.borrow()
            .as_ref()
            .unwrap()
            .inputs
            .borrow_mut()
            .insert(input, (text.to_owned(), count));
    });
    core.input_changed(input, text, count);
    assert!(core.component_event(
        input,
        EventKind::ChangeText,
        &EventPayload::Text {
            text: text.into(),
            count
        }
    ));
    // The editor is a component: its sink reports the text to the app's
    // `onChange` through component tasks, not in the input callback's turn.
    core.run_component_tasks();
}

fn actor_barrier(editor: &Editor, scope: crate::browser::FilesScope) -> Result<(), String> {
    let document = editor
        .view()
        .documents
        .into_iter()
        .find(|document| document.file.as_path() == Path::new("second.rs"))
        .unwrap();
    let ticket = editor
        .activate_observed(crate::editor::EditorIntent {
            scope,
            file: document.file,
            incarnation: document.incarnation,
            action: crate::editor::EditorAction::Activate,
        })
        .unwrap();
    crate::editor::tests::wait(editor, |_| ticket.result().is_some());
    ticket.result().unwrap()
}

#[test]
fn line_jump_reveals_source_and_scrolls_the_retained_editor() {
    let clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let _clock = clock.enter();
    let (editor, scope) = crate::editor::tests::mounted_documents(&["second.md"]);
    let view = editor.view();
    let document = &view.documents[0];
    let text = (1..=120)
        .map(|line| format!("Line {line}\n"))
        .collect::<String>();
    editor
        .edit(document.file.clone(), document.incarnation, text.clone())
        .unwrap();
    crate::editor::tests::wait(&editor, |view| view.documents[0].text == text);
    let (mut core, fixture, _, mut labels) = mount_documents((editor, scope));
    for _ in 0..4 {
        tick(&mut core, &clock, &mut labels);
    }
    for label in ["Preview", "Jump to line 49", "Read source location"] {
        assert!(core.component_event(id(&labels, label), EventKind::Press, &EventPayload::None));
        for _ in 0..4 {
            tick(&mut core, &clock, &mut labels);
        }
    }
    let (caret, first, last) = fixture.source_location.get().unwrap();
    assert_eq!(caret, 48);
    assert!(first <= 48 && 48 <= last, "visible range: {first}..={last}");
}

#[test]
fn moving_rectangles_and_actor_selection_preserves_both_inputs_and_buffers() {
    let clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let _clock = clock.enter();
    let (mut core, fixture, scope, mut labels) = mounted();
    let first = id(&labels, "File contents first.rs");
    let second = id(&labels, "File contents second.rs");
    assert_ne!(first, second);
    let second_before = core.measure(second).unwrap().page;
    change(&mut core, second, "second pending 中文", 1);
    crate::editor::tests::wait(&fixture.editor, |view| {
        view.documents.iter().any(|document| {
            document.file.as_path() == Path::new("second.rs")
                && document.text == "second pending 中文"
        })
    });
    assert!(core.component_event(
        id(&labels, "Swap document rectangles"),
        EventKind::Press,
        &EventPayload::None
    ));
    tick(&mut core, &clock, &mut labels);
    assert_eq!(id(&labels, "File contents first.rs"), first);
    assert_eq!(id(&labels, "File contents second.rs"), second);
    assert_ne!(core.measure(second).unwrap().page, second_before);
    let document = fixture
        .editor
        .view()
        .documents
        .into_iter()
        .find(|document| document.file.as_path() == Path::new("first.rs"))
        .unwrap();
    let ticket = fixture
        .editor
        .activate_observed(crate::editor::EditorIntent {
            scope,
            file: document.file,
            incarnation: document.incarnation,
            action: crate::editor::EditorAction::Activate,
        })
        .unwrap();
    crate::editor::tests::wait(&fixture.editor, |_| ticket.result().is_some());
    assert_eq!(ticket.result(), Some(Ok(())));
    tick(&mut core, &clock, &mut labels);
    change(&mut core, first, "first canonical edit", 1);
    crate::editor::tests::wait(&fixture.editor, |view| {
        view.documents.iter().any(|document| {
            document.file.as_path() == Path::new("first.rs")
                && document.text == "first canonical edit"
        })
    });
    assert_eq!(id(&labels, "File contents first.rs"), first);
    assert_eq!(id(&labels, "File contents second.rs"), second);
    assert!(
        fixture
            .editor
            .view()
            .documents
            .iter()
            .any(|document| document.text == "second pending 中文")
    );
    tick(&mut core, &clock, &mut labels);
    assert_eq!(fixture.inputs.borrow()[&first].0, "first canonical edit");
    assert_eq!(fixture.inputs.borrow()[&second].0, "second pending 中文");
    drop(core);
    FIXTURE.with(|slot| slot.borrow_mut().take());
}

#[test]
fn reattached_scope_rejects_old_callback_until_the_host_observes_it() {
    let clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let _clock = clock.enter();
    let (mut core, fixture, mut scope, mut labels) = mounted();
    let first = id(&labels, "File contents first.rs");
    let second = id(&labels, "File contents second.rs");
    change(&mut core, second, "original dirty text", 1);
    actor_barrier(&fixture.editor, scope.clone()).unwrap();
    let assert_dirty_text = || {
        assert!(fixture.editor.view().documents.iter().any(|document| {
            document.file.as_path() == Path::new("second.rs")
                && document.dirty
                && document.text == "original dirty text"
        }));
    };
    assert_dirty_text();
    scope.incarnation += 1;
    crate::editor::tests::reattach_fixture(&fixture.editor, scope.clone());
    // The window has changed, but this host has not yet observed the new scope.
    *fixture.scope.borrow_mut() = scope.clone();
    change(&mut core, second, "stale observation edit", 2);
    actor_barrier(&fixture.editor, scope.clone()).unwrap();
    assert_dirty_text();
    tick(&mut core, &clock, &mut labels);
    assert_eq!(id(&labels, "File contents first.rs"), first);
    assert_eq!(id(&labels, "File contents second.rs"), second);
    change(&mut core, second, "current observation edit", 3);
    actor_barrier(&fixture.editor, scope).unwrap();
    assert!(
        fixture
            .editor
            .view()
            .documents
            .iter()
            .any(|document| document.file.as_path() == Path::new("second.rs")
                && document.text == "current observation edit")
    );
    drop(core);
    FIXTURE.with(|slot| slot.borrow_mut().take());
}

#[test]
fn detached_actor_rejects_the_still_mounted_native_callback_before_refresh() {
    let clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let _clock = clock.enter();
    let (mut core, fixture, scope, mut labels) = mounted();
    let first = id(&labels, "File contents first.rs");
    let second = id(&labels, "File contents second.rs");
    fixture.editor.detach();
    crate::editor::tests::wait(&fixture.editor, |view| view.scope.is_none());
    // No host poll yet: the mounted node still holds the previous observation.
    // The callback must recheck the Actor rather than trust its cached view.
    change(&mut core, second, "rejected after detach", 1);
    assert!(actor_barrier(&fixture.editor, scope).is_err());
    tick(&mut core, &clock, &mut labels);
    assert_eq!(id(&labels, "File contents first.rs"), first);
    assert_eq!(id(&labels, "File contents second.rs"), second);
    assert!(
        fixture
            .editor
            .view()
            .documents
            .iter()
            .all(|document| document.text.is_empty())
    );
    drop(core);
    FIXTURE.with(|slot| slot.borrow_mut().take());
}

#[test]
fn reopened_file_does_not_accept_the_previous_inputs_callback() {
    let clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let _clock = clock.enter();
    let (mut core, fixture, scope, mut labels) = mounted();
    let first = id(&labels, "File contents first.rs");
    let old = id(&labels, "File contents second.rs");
    let file = WorkspaceFileId::new("second.rs").unwrap();
    let original = fixture.editor.view().documents[1].incarnation;
    let close = fixture
        .editor
        .close_retained(file.clone(), original)
        .unwrap();
    crate::editor::tests::wait(&fixture.editor, |_| {
        close.status() == crate::editor::CloseStatus::Closed
    });
    fixture.editor.open(scope.clone(), file.clone()).unwrap();
    crate::editor::tests::wait(&fixture.editor, |view| {
        view.active.as_ref() == Some(&file)
            && view.documents.iter().any(|document| {
                document.file == file && document.incarnation != original && document.editable
            })
    });

    // The same editor, scope and active path are back, but this callback still
    // belongs to the closed incarnation, which the host has not polled yet.
    change(&mut core, old, "stale closed input", 1);
    actor_barrier(&fixture.editor, scope.clone()).unwrap();
    assert!(
        fixture
            .editor
            .view()
            .documents
            .iter()
            .all(|document| !document.dirty)
    );
    tick(&mut core, &clock, &mut labels);
    let reopened = id(&labels, "File contents second.rs");
    assert_ne!(reopened, old);
    assert_eq!(id(&labels, "File contents first.rs"), first);
    change(&mut core, reopened, "edit on the reopened input", 1);
    actor_barrier(&fixture.editor, scope).unwrap();
    assert!(fixture.editor.view().documents.iter().any(|document| {
        document.file == file && document.dirty && document.text == "edit on the reopened input"
    }));
}

#[test]
fn replacing_editor_keeps_the_row_and_lands_text_on_the_new_actor() {
    let clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let _clock = clock.enter();
    let (mut core, fixture, scope, mut labels) = mounted();
    let old = id(&labels, "File contents second.rs");
    let (replacement, replacement_scope) =
        crate::editor::tests::mounted_documents_in_scope(&["first.rs", "second.rs"], scope.clone());
    assert!(fixture.editor != replacement);
    let identities = |editor: &Editor| {
        editor
            .view()
            .documents
            .into_iter()
            .map(|document| (document.workspace, document.file, document.incarnation))
            .collect::<Vec<_>>()
    };
    assert!(identities(&fixture.editor) == identities(&replacement));
    *fixture.registered.borrow_mut() = vec![replacement.clone()];
    change(&mut core, old, "stale actor edit before refresh", 1);
    actor_barrier(&fixture.editor, scope.clone()).unwrap();
    tick(&mut core, &clock, &mut labels);
    // The row's surface is rebuilt for the editor it now names: there is no
    // marked transaction to carry over, so a new input takes the row.
    let current = id(&labels, "File contents second.rs");
    assert_ne!(current, old, "the replacement brings its own input");
    change(&mut core, current, "text after replacement", 1);
    actor_barrier(&replacement, replacement_scope).unwrap();
    actor_barrier(&fixture.editor, scope).unwrap();
    assert!(
        replacement
            .view()
            .documents
            .iter()
            .any(|document| document.text == "text after replacement"),
        "the row edits the editor it now names"
    );
    assert!(
        fixture
            .editor
            .view()
            .documents
            .iter()
            .all(|document| document.text.is_empty()),
        "the retired actor keeps its own document"
    );
    drop(core);
    FIXTURE.with(|slot| slot.borrow_mut().take());
}

#[test]
fn unavailable_registry_keeps_inputs_and_stale_authority_cannot_edit() {
    let clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let _clock = clock.enter();
    let (mut core, fixture, scope, mut labels) = mounted();
    let first = id(&labels, "File contents first.rs");
    let second = id(&labels, "File contents second.rs");
    fixture.available.set(false);
    tick(&mut core, &clock, &mut labels);
    assert_eq!(id(&labels, "File contents first.rs"), first);
    assert_eq!(id(&labels, "File contents second.rs"), second);
    change(&mut core, second, "rejected unavailable lookup", 1);
    actor_barrier(&fixture.editor, scope.clone()).unwrap();
    assert!(
        fixture
            .editor
            .view()
            .documents
            .iter()
            .all(|document| document.text.is_empty())
    );
    fixture.available.set(true);
    fixture.admitted.set(false);
    change(&mut core, second, "rejected unselected placement", 2);
    actor_barrier(&fixture.editor, scope.clone()).unwrap();
    fixture.admitted.set(true);
    change(&mut core, first, "rejected inactive file", 1);
    actor_barrier(&fixture.editor, scope).unwrap();
    assert!(
        fixture
            .editor
            .view()
            .documents
            .iter()
            .all(|document| document.text.is_empty())
    );
    drop(core);
    FIXTURE.with(|slot| slot.borrow_mut().take());
}
