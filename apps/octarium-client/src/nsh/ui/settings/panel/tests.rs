use std::{cell::RefCell, collections::HashMap, sync::mpsc, time::Instant};

use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, element::Root};
use octarium_api::{BackendId, snapshots::RegistrySnapshot};
use octarium_domain::settings::appearance::ThemePreset;
use octarium_store::persistence::{ClientPreferenceStore, ClientPreferences};
use octarium_ui_settings::SettingsPreferences;

use super::*;

thread_local! {
    static WORKER: RefCell<Option<Result<Preferences, String>>> = const { RefCell::new(None) };
    static PANEL: RefCell<Option<SettingsPanel>> = const { RefCell::new(None) };
    static STEP: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static SIBLING: RefCell<(usize, usize)> = const { RefCell::new((0, 0)) };
}

#[component]
fn Sibling() -> impl IntoElement {
    SIBLING.with(|counts| counts.borrow_mut().0 += 1);
    cleanup(|| SIBLING.with(|counts| counts.borrow_mut().1 += 1));
    text("Retained workspace sentinel")
}

#[component]
fn Fixture() -> impl IntoElement {
    let panel = SettingsPanel::bind(WORKER.with(|slot| slot.borrow_mut().take().unwrap()));
    PANEL.with(|slot| *slot.borrow_mut() = Some(panel.clone()));
    view()
        .child(panel.trigger())
        .child(panel.panel())
        .child(sibling())
        .child(
            button()
                .accessibility_label(Some("Fixture step".into()))
                .on_press(|| {
                    STEP.with(|slot| {
                        let step = slot.borrow_mut().take();
                        if let Some(step) = step {
                            step();
                        }
                    });
                })
                .child(text("Fixture step")),
        )
}
struct Ui {
    core: Core<ApproxTextEngine>,
    labels: HashMap<NodeId, String>,
    texts: HashMap<NodeId, String>,
}
impl Ui {
    fn new(worker: Result<Preferences, String>) -> Self {
        WORKER.with(|slot| *slot.borrow_mut() = Some(worker));
        SIBLING.with(|counts| *counts.borrow_mut() = (0, 0));
        let mut core = Core::new(
            ApproxTextEngine,
            nsh_core::Size::new(Points(1000.0), Points(800.0)),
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
        if let Some(batch) = self.core.commit() {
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
    }
    fn target(&self, name: &str) -> NodeId {
        *self
            .labels
            .iter()
            .find(|(_, label)| label.as_str() == name)
            .expect(name)
            .0
    }
    fn press(&mut self, name: &str) {
        assert!(self.core.component_event(
            self.target(name),
            EventKind::Press,
            &EventPayload::None
        ));
        self.commit();
    }
    fn engine<R: 'static>(&mut self, f: impl FnOnce(SettingsPanel) -> R + 'static) -> R {
        let result = Rc::new(RefCell::new(None));
        let output = result.clone();
        STEP.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                PANEL.with(|panel| {
                    *output.borrow_mut() = Some(f(panel.borrow().as_ref().unwrap().clone()))
                })
            }))
        });
        self.press("Fixture step");
        let value = result.borrow_mut().take().unwrap();
        value
    }
    fn poll_until(&mut self, ready: impl Fn(&Feedback) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let feedback = self.engine(|panel| {
                panel.poll();
                panel.feedback.get()
            });
            if ready(&feedback) {
                return;
            }
            assert!(Instant::now() < deadline, "preference fixture timeout");
            std::thread::yield_now();
        }
    }
    fn has(&self, copy: &str) -> bool {
        self.texts.values().any(|text| text.contains(copy))
    }
}
fn store(path: &std::path::Path) -> ClientPreferenceStore {
    ClientPreferenceStore::remote(
        path,
        BackendId::parse("mounted-appearance").unwrap(),
        None,
        || {
            Ok(RegistrySnapshot {
                projects: vec![],
                workspaces: vec![],
            })
        },
    )
    .unwrap()
}
#[test]
fn mounted_early_system_late_hydration_original_save_and_reopen_preserve_sibling() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir.path().join("client-state-v4.json"));
    store
        .apply(&ClientPreferences::new(
            AppearancePreference::Dark,
            ThemePreset::Amber,
            Some("en-US".into()),
        ))
        .unwrap();
    let before = store.load_document().unwrap();
    let worker_store = store.clone();
    let (release, wait) = mpsc::channel();
    let worker = Preferences::start_with(move || {
        wait.recv().unwrap();
        Ok(worker_store)
    })
    .unwrap();
    let mut ui = Ui::new(Ok(worker));
    ui.press("Settings");
    ui.press("Appearance System");
    assert!(ui.has("System ✓"));
    assert!(ui.has("Loading preferences"));
    release.send(()).unwrap();
    ui.poll_until(|view| view.loaded && !view.unsaved);
    assert!(ui.has("Preferences saved"));
    let mut expected = before;
    expected.appearance = AppearancePreference::System;
    assert_eq!(store.load_document().unwrap(), expected);
    ui.press("Return to workspace");
    ui.press("Settings");
    assert!(ui.engine(|panel| panel.open.get()));
    SIBLING.with(|counts| assert_eq!(*counts.borrow(), (1, 0)));
}
#[test]
fn mounted_failed_save_and_retry_persist_original_submission_without_early_success() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-state-v4.json");
    let store = store(&path);
    let original = std::fs::read(&path).unwrap();
    let worker_store = store.clone();
    let worker = Preferences::start_with(move || Ok(worker_store)).unwrap();
    let mut ui = Ui::new(Ok(worker));
    ui.poll_until(|view| view.loaded);
    std::fs::write(&path, b"corrupt fixture").unwrap();
    ui.press("Appearance Light");
    ui.poll_until(|view| view.unsaved && view.error.is_some());
    assert!(ui.has("Could not save preferences"));
    let submission = ui.engine(|panel| panel.selection.with(|selection| selection.submission));
    ui.engine(|panel| {
        panel.apply(Update::Saved {
            submission: 0,
            result: Ok(()),
        })
    });
    assert!(ui.engine(|panel| panel.feedback.get().unsaved));
    std::fs::write(&path, original).unwrap();
    ui.press("Retry saving preferences");
    ui.poll_until(|view| view.loaded && !view.unsaved && view.error.is_none());
    assert_eq!(
        ui.engine(|panel| panel.selection.with(|selection| selection.submission)),
        submission
    );
    assert_eq!(
        store.load_document().unwrap().appearance,
        AppearancePreference::Light
    );
}
#[test]
fn refused_bootstrap_retains_explicit_choice_without_saving_defaults() {
    let mut ui = Ui::new(Err("backend identity refused".into()));
    ui.press("Appearance Dark");
    let view = ui.engine(|panel| panel.feedback.get());
    assert!(!view.loaded && view.unsaved);
    assert!(ui.has("backend identity refused"));
    assert!(ui.has("Dark ✓"));
    ui.engine(|panel| panel.apply(Update::Loaded(SettingsPreferences::default())));
    assert!(ui.engine(|panel| panel.feedback.get().error.is_some()));
}
