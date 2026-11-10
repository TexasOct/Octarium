use std::{cell::RefCell, collections::HashMap};

use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PayloadValue, element::Root,
};

use super::*;
use crate::nsh::controller::editor::tests::{mounted_editor, wait};

thread_local! {
    static EDITOR: RefCell<Option<Editor>> = const { RefCell::new(None) };
    static SNAPSHOT: RefCell<Option<Signal<EditorView>>> = const { RefCell::new(None) };
    static COMPOSING: RefCell<Option<Signal<bool>>> = const { RefCell::new(None) };
    static REFRESH: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}
#[component]
fn Fixture() -> impl IntoElement {
    let editor = EDITOR.with(|editor| editor.borrow().clone().unwrap());
    let snapshot = signal(editor.view());
    let owner = signal(Some(editor));
    let composing = signal(false);
    SNAPSHOT.with(|slot| *slot.borrow_mut() = Some(snapshot));
    COMPOSING.with(|slot| *slot.borrow_mut() = Some(composing));
    view()
        .child(each(
            move || snapshot.get().documents,
            |row| (row.workspace.clone(), row.file.clone(), row.incarnation),
            move |row, _| document_panel(row, owner, snapshot, composing),
        ))
        .child(
            style::action()
                .label("Refresh fixture")
                .on_press(|| {
                    REFRESH.with(|slot| {
                        if let Some(refresh) = slot.borrow_mut().take() {
                            refresh();
                        }
                    })
                })
                .child(text("Refresh")),
        )
}
struct Mounted {
    core: Core<ApproxTextEngine>,
    labels: HashMap<NodeId, String>,
}
impl Mounted {
    fn new(editor: Editor) -> Self {
        EDITOR.with(|slot| *slot.borrow_mut() = Some(editor));
        let mut core = Core::new(
            ApproxTextEngine,
            nsh_core::Size::new(Points(900.0), Points(700.0)),
        );
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::new::<Fixture>(|| ()));
        let mut mounted = Self {
            core,
            labels: HashMap::new(),
        };
        mounted.commit();
        mounted
    }
    fn commit(&mut self) {
        if let Some(batch) = self.core.commit() {
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if let Some(label) = props.accessibility.label {
                            self.labels.insert(id, label.to_string());
                        }
                    }
                    MountItem::AccessibilityLabel {
                        id,
                        label: Some(label),
                    } => {
                        self.labels.insert(id, label.to_string());
                    }
                    MountItem::Delete { id } => {
                        self.labels.remove(&id);
                    }
                    _ => {}
                }
            }
        }
    }
    fn target(&self, label: &str) -> NodeId {
        *self
            .labels
            .iter()
            .find(|(_, text)| text.as_str() == label)
            .unwrap()
            .0
    }
    fn press(&mut self, label: &str) {
        assert!(self.core.component_event(
            self.target(label),
            EventKind::Press,
            &EventPayload::None
        ));
        self.commit();
    }
    fn refresh(&mut self, editor: &Editor) {
        let view = editor.view();
        REFRESH.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                SNAPSHOT.with(|snapshot| snapshot.borrow().unwrap().set(view))
            }))
        });
        self.press("Refresh fixture");
    }
}
#[test]
fn native_input_change_reaches_workspace_buffer_and_ime_blocks_close_until_committed() {
    let (editor, _) = mounted_editor();
    let mut ui = Mounted::new(editor.clone());
    let input = ui.target("File contents canonical.rs");
    ui.core.input_changed(input, "let 中文 = 1;\n", 1);
    assert!(ui.core.component_event(
        input,
        EventKind::ChangeText,
        &EventPayload::Text {
            text: "let 中文 = 1;\n".into(),
            count: 1
        }
    ));
    ui.commit();
    wait(&editor, |view| view.documents[0].text == "let 中文 = 1;\n");
    ui.refresh(&editor);
    let composition = |active| {
        EventPayload::Map(vec![
            ("composing", PayloadValue::Bool(active)),
            (
                "text",
                PayloadValue::Str(if active {
                    "zhong".into()
                } else {
                    String::new()
                }),
            ),
        ])
    };
    assert!(
        ui.core
            .component_event(input, EventKind::CompositionChange, &composition(true))
    );
    ui.press("Close file");
    assert!(!editor.view().documents[0].close_requested);
    assert!(
        ui.core
            .component_event(input, EventKind::CompositionChange, &composition(false))
    );
    ui.press("Save file");
    wait(&editor, |view| !view.documents[0].dirty);
    ui.refresh(&editor);
    ui.press("Close file");
    wait(&editor, |view| view.documents.is_empty());
    EDITOR.with(|slot| slot.borrow_mut().take());
}
