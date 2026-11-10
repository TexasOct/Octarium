use std::{cell::RefCell, collections::HashMap};

use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, element::Root};
use octarium_ui_files::{FilesTreeModel, FilesTreePath, TreeProjectionModel, WorkspaceNode};

use super::*;

mod open;

thread_local! {
    static MODEL: RefCell<Option<Signal<Model>>> = const { RefCell::new(None) };
    static STEP: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static INTENTS: RefCell<Vec<FilesIntent>> = const { RefCell::new(Vec::new()) };
    static OPENED: RefCell<Vec<(FilesScope, octarium_domain::workspace::WorkspaceFileId)>> = const { RefCell::new(Vec::new()) };
}
fn model() -> Model {
    let (_, snapshot, _) = crate::nsh::controller::agent::picker::tests::fixture();
    let scope = FilesScope {
        workspace: snapshot.key.workspace.clone(),
        request: 1,
        incarnation: 1,
    };
    let mut model = Model::connecting(1);
    model.selected = Some(scope.workspace.clone());
    let mut tree = FilesTreeModel::new(scope.workspace.workspace.clone(), "root", []);
    let load = tree.begin_root_load().unwrap();
    tree.apply_loaded(
        &load,
        vec![WorkspaceNode {
            name: "src".into(),
            relative_path: "src".into(),
            is_directory: true,
            is_symlink: false,
            size: None,
            modified: None,
        }],
    )
    .unwrap();
    model.files.scope = Some(scope);
    model.files.tree = tree.projection();
    model
}
#[component]
fn Fixture() -> impl IntoElement {
    let model = signal(model());
    MODEL.with(|slot| *slot.borrow_mut() = Some(model));
    let submit: Submit = Rc::new(|intent| {
        INTENTS.with(|slot| slot.borrow_mut().push(intent));
        Err("scripted queue refusal".into())
    });
    let open: Open = Rc::new(|scope, file| {
        OPENED.with(|opened| opened.borrow_mut().push((scope, file)));
        Ok(())
    });
    view().child(contents(model, submit, open)).child(
        style::action()
            .label("Fixture step")
            .on_press(|| {
                STEP.with(|slot| {
                    if let Some(step) = slot.borrow_mut().take() {
                        step();
                    }
                });
            })
            .child(text("Fixture step")),
    )
}
struct Mounted {
    core: Core<ApproxTextEngine>,
    labels: HashMap<NodeId, String>,
    texts: HashMap<NodeId, String>,
}
impl Mounted {
    fn new() -> Self {
        INTENTS.with(|slot| slot.borrow_mut().clear());
        OPENED.with(|slot| slot.borrow_mut().clear());
        let mut core = Core::new(
            ApproxTextEngine,
            nsh_core::Size::new(Points(800.0), Points(700.0)),
        );
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::new::<Fixture>(|| ()));
        let mut ui = Self {
            core,
            labels: HashMap::new(),
            texts: HashMap::new(),
        };
        ui.commit();
        ui
    }
    fn commit(&mut self) {
        let Some(batch) = self.core.commit() else {
            return;
        };
        for item in batch.items {
            match item {
                MountItem::ViewProps { id, props } => {
                    if let Some(label) = props.accessibility.label {
                        self.labels.insert(id, label.to_string());
                    }
                }
                MountItem::AccessibilityLabel { id, label } => {
                    if let Some(label) = label {
                        self.labels.insert(id, label.to_string());
                    } else {
                        self.labels.remove(&id);
                    }
                }
                MountItem::Text { id, text, .. } => {
                    self.texts.insert(id, text.text.clone());
                }
                MountItem::Delete { id } => {
                    self.labels.remove(&id);
                    self.texts.remove(&id);
                }
                _ => {}
            }
        }
    }
    fn target(&self, label: &str) -> NodeId {
        *self
            .labels
            .iter()
            .find(|(_, value)| value.as_str() == label)
            .unwrap()
            .0
    }
    fn press(&mut self, id: NodeId) {
        assert!(
            self.core
                .component_event(id, EventKind::Press, &EventPayload::None)
        );
        self.commit();
    }
    fn update(&mut self, f: impl FnOnce(Signal<Model>) + 'static) {
        STEP.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                MODEL.with(|slot| f(slot.borrow().unwrap()))
            }))
        });
        self.press(self.target("Fixture step"));
    }
    fn has(&self, text: &str) -> bool {
        self.texts.values().any(|value| value.contains(text))
    }
}
#[test]
fn actual_current_contents_updates_rows_errors_loading_and_exact_refresh_intents() {
    let mut ui = Mounted::new();
    assert!(ui.has("src/"));
    let expand = ui.target("Toggle directory src");
    ui.press(expand);
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        assert_eq!(intents.len(), 1);
        assert!(matches!(intents[0].action, FilesAction::Expand));
        assert_eq!(
            intents[0].key,
            octarium_ui_files::TreeProjectionKey::Node(FilesTreePath::entry("src").unwrap())
        );
    });
    assert!(ui.has("scripted queue refusal"));
    ui.update(|model| {
        model.update(|model| {
            model.files.error = Some("retained directory error".into());
            model.files.loading = Some(FilesTreePath::Root);
            model.files.tree.as_mut().unwrap().children[0].name = "updated".into();
        })
    });
    assert!(ui.has("updated/"));
    assert!(!ui.has("src/"));
    assert!(ui.has("Reading directory"));
    assert!(ui.has("scripted queue refusal"));
    let refresh = ui.target("Refresh directory ");
    ui.press(refresh);
    INTENTS.with(|slot| {
        assert!(matches!(
            slot.borrow().last().unwrap().action,
            FilesAction::Refresh
        ))
    });
    ui.update(|model| {
        model.update(|model| {
            model.files.scope.as_mut().unwrap().incarnation += 1;
        })
    });
    assert!(ui.has("retained directory error"));
    assert!(!ui.has("scripted queue refusal"));
    let count = INTENTS.with(|slot| slot.borrow().len());
    let _ = ui
        .core
        .component_event(expand, EventKind::Press, &EventPayload::None);
    INTENTS.with(|slot| {
        assert_eq!(
            slot.borrow().len(),
            count,
            "a queued old-scope row cannot dispatch using the replacement scope"
        )
    });
    let current = ui.target("Refresh directory ");
    ui.press(current);
    INTENTS.with(|slot| {
        assert_eq!(
            slot.borrow().last().unwrap().scope.incarnation,
            2,
            "the replacement scope's actual new callback remains usable"
        )
    });
    ui.update(|model| {
        model.update(|model| {
            model.selected = None;
        })
    });
    assert!(!ui.has("updated/"));
}
