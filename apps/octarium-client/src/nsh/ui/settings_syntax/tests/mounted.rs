//! Mounted Settings over the production client adapter, parser and preference store.
use std::{collections::HashMap, path::PathBuf, time::SystemTime};

use nsh_core::{
    ApproxTextEngine, AttributedText, Command, Core, EventKind, EventPayload, MountItem, NodeId,
    ROOT_ID, Size, element::Root, time::Clock,
};
use octarium_api::{BackendId, snapshots::RegistrySnapshot};
use octarium_domain::settings::locale::SupportedLocale;
use octarium_store::persistence::ClientPreferenceStore;
use octarium_ui_settings::preferences::Preferences;

use super::*;

thread_local! {
    static TOASTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static INPUT: RefCell<Option<(SyntaxService, ClientPreferenceStore)>> = const { RefCell::new(None) };
}

#[component]
fn Fixture() -> impl IntoElement {
    TOASTS.with(|slot| slot.borrow_mut().clear());
    provide_context(octarium_ui_settings::view::SettingsFeedback(Rc::new(
        |message, _level| {
            TOASTS.with(|slot| slot.borrow_mut().push(message));
        },
    )));
    let (service, store) = INPUT.with(|slot| slot.borrow_mut().take().unwrap());
    let preferences = Preferences::start(move || Ok(store)).unwrap();
    let panel = SettingsPanel::new(Ok(preferences));
    let copy = signal_with(
        Rc::new(RefCell::new(I18n::new(SupportedLocale::EnUs))),
        SignalEquals::Never,
    );
    attach(panel.clone(), service, copy.read_only());
    view().flex_col().child(panel.trigger()).child(
        view()
            .flex_row()
            .flex_1()
            .child(panel.sidebar())
            .child(panel.page()),
    )
}

struct Ui {
    core: Core<ApproxTextEngine>,
    clock: Clock,
    labels: HashMap<NodeId, String>,
    texts: HashMap<NodeId, AttributedText>,
    parents: HashMap<NodeId, NodeId>,
    markers: HashMap<String, NodeId>,
    requests: Vec<u32>,
}
impl Ui {
    fn new(service: SyntaxService, store: ClientPreferenceStore, clock: Clock) -> Self {
        INPUT.with(|slot| *slot.borrow_mut() = Some((service, store)));
        let size = Size::new(Points(1100.0), Points(900.0));
        let mut core = Core::new(ApproxTextEngine, size);
        core.set_environment(nsh_core::element::Environment {
            window: size,
            os: nsh_core::platform::Os::MacOs,
            idiom: nsh_core::platform::Idiom::Desktop,
            file_requests: true,
            ..Default::default()
        });
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::new::<Fixture>(|| ()));
        let mut ui = Self {
            core,
            clock,
            labels: HashMap::new(),
            texts: HashMap::new(),
            parents: HashMap::new(),
            markers: HashMap::new(),
            requests: vec![],
        };
        ui.collect();
        ui
    }
    fn collect(&mut self) {
        if let Some(batch) = self.core.commit() {
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if let Some(label) = props.accessibility.label {
                            self.labels.insert(id, label.to_string());
                        }
                        if let Some(marker) = props.test_id {
                            self.markers.insert(marker.to_string(), id);
                        }
                    }
                    MountItem::AccessibilityLabel {
                        id,
                        label: Some(label),
                    } => {
                        self.labels.insert(id, label.to_string());
                    }
                    MountItem::Text { id, text, .. } => {
                        self.texts.insert(id, (*text).clone());
                    }
                    MountItem::Insert { parent, child, .. } => {
                        self.parents.insert(child, parent);
                    }
                    MountItem::Delete { id } => {
                        self.labels.remove(&id);
                        self.texts.remove(&id);
                        self.parents.remove(&id);
                        self.markers.retain(|_, value| *value != id);
                    }
                    MountItem::Command {
                        command: Command::FileRequest { id, .. },
                        ..
                    } => self.requests.push(id),
                    _ => {}
                }
            }
        }
    }
    fn tick(&mut self) {
        self.core.run_component_tasks();
        self.clock
            .advance_to(self.clock.now() + Duration::from_millis(50));
        self.core.run_component_tasks();
        self.collect();
    }
    fn until(&mut self, ready: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(8);
        while !ready(self) {
            self.tick();
            assert!(
                Instant::now() < deadline,
                "mounted syntax did not settle: {:?}",
                self.labels
            );
            thread::sleep(Duration::from_millis(2));
        }
    }
    fn press(&mut self, label: &str) {
        let id = self
            .labels
            .iter()
            .find_map(|(id, value)| (value == label).then_some(*id))
            .unwrap_or_else(|| panic!("missing {label}: {:?}", self.labels));
        assert!(
            self.core
                .component_event(id, EventKind::Press, &EventPayload::None)
        );
        self.collect();
    }
    fn preview(&self, dark: bool) -> Option<&AttributedText> {
        let root = self.markers.get(if dark {
            "syntax-preview-dark"
        } else {
            "syntax-preview-light"
        })?;
        self.texts.iter().find_map(|(id, text)| {
            let mut at = *id;
            while let Some(parent) = self.parents.get(&at) {
                if parent == root && text.text == preview::SOURCE && text.spans.len() > 1 {
                    return Some(text);
                }
                at = *parent;
            }
            None
        })
    }
    fn answer(&mut self, paths: Vec<PathBuf>) {
        self.until(|ui| !ui.requests.is_empty());
        let request = self.requests.remove(0);
        assert!(self.core.component_event(
            ROOT_ID,
            EventKind::FileRequest,
            &EventPayload::file_answer(request, paths)
        ));
        self.tick();
    }
}

#[test]
fn mounted_theme_selection_persists_and_native_import_reload_preserve_preview_source() {
    let directory = tempfile::tempdir().unwrap();
    let store = ClientPreferenceStore::remote(
        directory.path().join("client-state-v4.json"),
        BackendId::parse("syntax-settings").unwrap(),
        None,
        || {
            Ok(RegistrySnapshot {
                projects: vec![],
                workspaces: vec![],
            })
        },
    )
    .unwrap();
    let service = SyntaxService::start(directory.path().join("syntax-resources")).unwrap();
    let initial_catalog = catalog(&service);
    let theme = initial_catalog
        .themes()
        .iter()
        .find(|theme| theme.id.contains("base16-ocean.dark"))
        .unwrap_or(&initial_catalog.themes()[0])
        .clone();
    let clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let _guard = clock.enter();
    let mut ui = Ui::new(service.clone(), store.clone(), clock.clone());
    ui.tick();
    assert_eq!(service.live_bindings(), 0);
    assert_eq!(service.retained_source(), 0);
    ui.press("Settings");
    ui.press("Code highlighting");
    ui.until(|ui| ui.preview(false).is_some() && ui.preview(true).is_some());
    let dark = ui.preview(true).unwrap().clone();
    let light = ui.preview(false).unwrap().clone();
    assert_ne!(light.spans, dark.spans);
    assert_eq!(light.text, preview::SOURCE);
    ui.press(&format!("{} · Light highlight theme", theme.name));
    ui.until(|ui| {
        ui.preview(false)
            .is_some_and(|text| text.spans != light.spans)
            && store
                .load_document()
                .unwrap()
                .syntax_themes
                .light
                .as_deref()
                == Some(theme.id.as_str())
    });
    assert_eq!(ui.preview(true).unwrap(), &dark);
    assert!(store.load_document().unwrap().syntax_themes.dark.is_none());
    assert_eq!(service.live_bindings(), 1);

    ui.press("Import resources");
    ui.answer(vec![]);
    ui.press("Appearance");
    ui.press("Code highlighting");
    let imported = directory.path().join("Fixture.tmTheme");
    std::fs::write(&imported, r##"<plist version="1.0"><dict><key>name</key><string>Fixture Theme</string><key>settings</key><array><dict><key>settings</key><dict><key>foreground</key><string>#112233</string></dict></dict><dict><key>scope</key><string>keyword</string><key>settings</key><dict><key>foreground</key><string>#445566</string></dict></dict></array></dict></plist>"##).unwrap();
    ui.press("Import resources");
    ui.answer(vec![imported]);
    ui.until(|ui| {
        ui.labels
            .values()
            .any(|label| label == "Fixture Theme · Light highlight theme")
            && TOASTS.with(|slot| {
                slot.borrow()
                    .iter()
                    .any(|text| text.contains("Import resources completed (request"))
            })
    });
    let accepted = catalog(&service);
    assert_eq!(accepted.generation(), initial_catalog.generation());
    assert!(accepted.status().theme_revision > initial_catalog.status().theme_revision);
    std::fs::write(
        directory.path().join("syntax-resources/Fixture.tmTheme"),
        "invalid plist",
    )
    .unwrap();
    ui.press("Reload");
    ui.until(|_| {
        TOASTS.with(|slot| {
            slot.borrow()
                .iter()
                .any(|text| text.contains("Reload completed (request"))
        }) && !catalog(&service).status().diagnostics.is_empty()
    });
    assert!(
        !ui.texts.values().any(
            |text| text.text.contains("Import resources completed (request")
                || text.text.contains("Reload completed (request")
        ),
        "resource receipts must not occupy the settings layout"
    );
    let failed = catalog(&service);
    assert_eq!(
        failed.status().theme_revision,
        accepted.status().theme_revision
    );
    assert_eq!(failed.themes(), accepted.themes());
    assert_eq!(ui.preview(false).unwrap().text, preview::SOURCE);
    assert_eq!(service.live_bindings(), 1);

    ui.press("Appearance");
    ui.until(|_| service.live_bindings() == 0 && service.retained_source() == 0);
    ui.press("Code highlighting");
    ui.until(|ui| ui.preview(false).is_some());
    assert_eq!(service.live_bindings(), 1);
    ui.press("Return to workspace");
    ui.until(|_| service.live_bindings() == 0 && service.retained_source() == 0);
    ui.press("Settings");
    ui.until(|ui| ui.preview(false).is_some());
    assert_eq!(service.live_bindings(), 1);
    drop(ui);
    let deadline = Instant::now() + Duration::from_secs(5);
    while service.live_bindings() != 0 || service.retained_source() != 0 {
        assert!(
            Instant::now() < deadline,
            "preview source survived root disposal"
        );
        thread::sleep(Duration::from_millis(2));
    }
}
