//! Real mounted branch callbacks, including the asynchronous initial selection.
use std::collections::HashMap;

use super::*;

#[component]
fn ScopeFixture() -> impl IntoElement {
    let model = signal(model());
    let selected = signal(None::<SessionKey>);
    let panel = Panel::bind(model, selected);
    MOUNTED.with(|slot| *slot.borrow_mut() = Some((model, selected, panel)));
    view().child(panel.element()).child(
        style::action()
            .label("Fixture step")
            .on_press(|| {
                STEP.with(|slot| {
                    let step = slot.borrow_mut().take();
                    if let Some(step) = step {
                        step();
                    }
                })
            })
            .child(text("Fixture step")),
    )
}

struct Mounted {
    core: Core<ApproxTextEngine>,
    labels: HashMap<nsh_core::NodeId, String>,
}
impl Mounted {
    fn new() -> Self {
        let mut core = Core::new(
            ApproxTextEngine,
            nsh_core::Size::new(Points(700.0), Points(650.0)),
        );
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::new::<ScopeFixture>(|| ()));
        let mut mounted = Self {
            core,
            labels: HashMap::new(),
        };
        mounted.commit();
        mounted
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
                MountItem::Delete { id } => {
                    self.labels.remove(&id);
                }
                _ => {}
            }
        }
    }
    fn target(&self, prefix: &str) -> nsh_core::NodeId {
        *self
            .labels
            .iter()
            .find(|(_, label)| label.starts_with(prefix))
            .expect("current mounted named button")
            .0
    }
    fn press(&mut self, id: nsh_core::NodeId) {
        assert!(
            self.core
                .component_event(id, EventKind::Press, &EventPayload::None)
        );
        self.commit();
    }
    fn engine<R: 'static>(&mut self, operation: impl FnOnce() -> R + 'static) -> R {
        let result = std::rc::Rc::new(RefCell::new(None));
        let output = result.clone();
        STEP.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || *output.borrow_mut() = Some(operation())))
        });
        self.press(self.target("Fixture step"));
        let value = result.borrow_mut().take().unwrap();
        value
    }
    fn rows(&mut self) -> usize {
        self.engine(|| mounted().2.rows.get().len())
    }
    fn assert_working_branch(&mut self) -> nsh_core::NodeId {
        let id = self.target("Toggle subagent");
        assert_eq!(self.rows(), 3);
        self.press(id);
        assert_eq!(
            self.rows(),
            2,
            "new scope's actual mounted Press must collapse"
        );
        self.press(id);
        assert_eq!(
            self.rows(),
            3,
            "new scope's actual mounted Press must expand"
        );
        id
    }
}

#[test]
fn mounted_new_scope_callbacks_work_after_initial_selection_navigation_and_replacement() {
    let mut ui = Mounted::new();
    assert_eq!(ui.rows(), 0);
    ui.engine(|| {
        let (model, selected, _) = mounted();
        selected.set(Some(model.get().sessions[0].key.clone()));
    });
    let a_button = ui.assert_working_branch();
    let (old_identity, old_generation) = ui.engine(|| {
        let (model, selected, panel) = mounted();
        let row = panel.rows.get()[0].clone();
        let old = (row.identity, row.generation);
        let mut b = model.get().sessions[0].clone();
        b.key.session = octarium_domain::SessionId::new("B");
        let key = b.key.clone();
        model.update(|model| model.sessions.push(b));
        selected.set(Some(key));
        old
    });
    let b_button = ui.assert_working_branch();
    assert_ne!(a_button, b_button);
    assert!(
        !ui.core
            .component_event(a_button, EventKind::Press, &EventPayload::None)
    );
    ui.engine(|| {
        let (model, selected, _) = mounted();
        selected.set(Some(model.get().sessions[0].key.clone()));
    });
    let returned_a = ui.assert_working_branch();
    assert_ne!(returned_a, a_button);
    assert_ne!(returned_a, b_button);
    ui.engine(move || {
        let panel = mounted().2;
        panel.toggle(&old_identity, old_generation);
        assert!(
            panel.disclosure.get().collapsed.is_empty(),
            "queued old A callback must not affect replacement A"
        );
    });
    let mut prior_button = returned_a;
    for incarnation in [false, true] {
        let (old_identity, old_generation) = ui.engine(move || {
            let (model, _, panel) = mounted();
            let row = panel.rows.get()[0].clone();
            let old = (row.identity, row.generation);
            model.update(|model| {
                if incarnation {
                    model.sessions[0].incarnation = Some(99);
                } else {
                    model.service.as_mut().unwrap().epoch += 1;
                }
            });
            old
        });
        let new_button = ui.assert_working_branch();
        assert_ne!(new_button, prior_button);
        assert!(
            !ui.core
                .component_event(prior_button, EventKind::Press, &EventPayload::None)
        );
        ui.engine(move || {
            let panel = mounted().2;
            panel.toggle(&old_identity, old_generation);
            assert!(panel.disclosure.get().collapsed.is_empty());
        });
        prior_button = new_button;
    }
    ui.press(prior_button);
    assert_eq!(ui.rows(), 2);
    ui.engine(|| {
        let (model, _, _) = mounted();
        model.update(|model| {
            model.sessions[0].revision += 1;
            Arc::make_mut(model.sessions[0].subagents.observed.as_mut().unwrap()).revision += 1;
        });
    });
    assert_eq!(ui.rows(), 2, "same-scope revision preserves collapse");
    assert_eq!(ui.target("Toggle subagent"), prior_button);
    ui.press(prior_button);
    assert_eq!(ui.rows(), 3);
}
