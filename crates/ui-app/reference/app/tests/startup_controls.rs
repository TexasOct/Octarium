use std::sync::{Arc, Mutex};

use gpui_kit::{AppContext, ParentElement, TestAppContext, div};
use octarium_ui_terminal::runtime::*;

use super::*;
use crate::client::*;

pub(super) enum Absent {}
pub(super) struct Events;
impl alacritty_terminal::event::EventListener for Events {
    fn send_event(&self, _: alacritty_terminal::event::Event) {}
}
impl TerminalFactory for Absent {
    type Runtime = NoTerminalRuntime;
    fn spawn(self, _: &std::path::Path) -> Result<Arc<Self::Runtime>, String> {
        match self {}
    }
}
impl TerminalRuntime for Absent {
    type Events = Events;
    fn with_term<T>(&self, _: impl FnOnce(&mut alacritty_terminal::Term<Events>) -> T) -> T {
        match *self {}
    }
    fn take_changed(&self) -> bool {
        match *self {}
    }
    fn title(&self) -> String {
        match *self {}
    }
    fn set_default_colors(
        &self,
        _: alacritty_terminal::vte::ansi::Rgb,
        _: alacritty_terminal::vte::ansi::Rgb,
    ) {
        match *self {}
    }
    fn default_color(
        _: usize,
        defaults: [alacritty_terminal::vte::ansi::Rgb; 2],
    ) -> alacritty_terminal::vte::ansi::Rgb {
        defaults[0]
    }
    fn error(&self) -> Option<String> {
        match *self {}
    }
    fn exited(&self) -> bool {
        match *self {}
    }
    fn cleanup_finished(&self) -> bool {
        match *self {}
    }
    fn write(&self, _: Vec<u8>) -> Result<(), String> {
        match *self {}
    }
    fn resize(&self, _: TerminalSize) -> Result<(), String> {
        match *self {}
    }
    fn request_shutdown(&self) {
        match *self {}
    }
    fn shutdown_until(&self, _: std::time::Instant) -> Result<(), String> {
        match *self {}
    }
}
impl<R> SelectedBinding<R> for Absent {
    fn workspace_root(&self) -> &std::path::Path {
        match *self {}
    }
    type TerminalFactory = Self;
    fn terminal_factory(
        &self,
        _: &R,
        _: &octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<Self, String> {
        match *self {}
    }
    fn construct_selected(
        &self,
        _: &R,
        _: Option<&RestoredWorkspace>,
        _: crate::client::MaterialCallbacks,
        _: crate::client::CatalogSink,
        _: &mut Window,
        _: &mut gpui_kit::App,
    ) -> Result<SelectedFeatures, String> {
        match *self {}
    }
}
struct Resources {
    id: u64,
    identity: Arc<()>,
    receipts: Arc<Mutex<Vec<u64>>>,
    preferences: StartupPreferences,
    workspaces: StartupWorkspaces,
}
impl StartupView for Resources {
    fn preferences(&self) -> &StartupPreferences {
        &self.preferences
    }
    fn workspaces(&self) -> &StartupWorkspaces {
        &self.workspaces
    }
    fn restored_workspace(
        &self,
        _: &octarium_domain::workspace::WorkspaceId,
    ) -> Option<&RestoredWorkspace> {
        None
    }
}
impl crate::client::SessionRegistration for Resources {
    fn register_new_session(
        &mut self,
        _: &octarium_api::WorkspaceKey,
        _: &[octarium_domain::SessionId],
    ) -> Result<octarium_domain::SessionSummary, String> {
        Err("no acquired owner".into())
    }
}
impl crate::client::SessionDiscovery for Resources {
    fn begin_discovery(
        &self,
    ) -> Result<Option<Box<dyn crate::client::DiscoveryRequest<Self>>>, String> {
        Ok(None)
    }
}
impl RootStartupResources for Resources {
    type Binding = Absent;
    fn request_id(&self) -> u64 {
        self.id
    }
    fn retire(self, _: gpui_kit::BackgroundExecutor) {
        self.receipts.lock().unwrap().push(self.id);
    }
    fn selected_binding(&self) -> Option<(&octarium_domain::workspace::WorkspaceId, &Absent)> {
        None
    }
}
struct Held {
    ready: Arc<Mutex<Option<Resources>>>,
    waker: Arc<Mutex<Option<std::task::Waker>>>,
}
impl crate::ports::StartupPort for Held {
    type Resources = Resources;
    fn resolve(self, _: u64) -> Resources {
        unreachable!("controlled future")
    }
    fn into_future(
        self,
        _: u64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Resources> + Send>> {
        Box::pin(std::future::poll_fn(move |cx| {
            if let Some(resources) = self.ready.lock().unwrap().take() {
                std::task::Poll::Ready(resources)
            } else {
                *self.waker.lock().unwrap() = Some(cx.waker().clone());
                std::task::Poll::Pending
            }
        }))
    }
}
struct Pane;
impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("startup")
    }
}

#[gpui_kit::test]
fn root_held_startup_replacement_mismatch_and_drop(cx: &mut TestAppContext) {
    for attempt in 0..3 {
        if startup_fresh_route(cx, attempt) {
            return;
        }
    }
    panic!("three fresh original startup routes failed admission; see per-attempt health evidence");
}
fn startup_fresh_route(cx: &mut TestAppContext, attempt: usize) -> bool {
    let logs = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_filter("octarium=debug")
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let health_before = serde_json::to_value(logger.health()).unwrap();
    let directory = logger.directory().unwrap().to_path_buf();
    cx.update(gpui_kit::init);
    let (app, cx) = cx.add_window_view(|window, cx| {
        let pane = cx.new(|_| Pane);
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            ShellView::new(
                octarium_ui_shell::ShellSlots {
                    navigator: pane.clone().into(),
                    center: pane.into(),
                    workspace: None,
                },
                octarium_ui_shell::ShellLabels {
                    sessions: "Sessions".into(),
                    files: "Files".into(),
                    settings: "Settings".into(),
                    dismiss: "Dismiss".into(),
                    new_session: "New session".into(),
                    subagents: "Subagents".into(),
                },
                cx,
            )
        });
        AppView::<Resources>::new(
            shell,
            settings,
            || octarium_domain::settings::locale::SupportedLocale::EnUs,
            window,
            cx,
        )
    });
    app.update(cx, |app, _| app.set_logger(Some(logger.clone())));
    let receipts = Arc::new(Mutex::new(Vec::new()));
    let scope = std::rc::Rc::new(());
    let sink = app.update(cx, |root, cx| {
        root.selected_scope = Some(scope.clone());
        root.set_closing(true, cx);
        let sink = AppView::<Resources>::catalog_sink(scope.clone(), cx);
        sink(
            crate::client::DiscoveredCatalog {
                owned: vec![],
                unowned: vec![],
            },
            cx,
        );
        sink
    });
    app.read_with(cx, |root, _| {
        assert_eq!(
            root.pending_catalog.len(),
            1,
            "synchronous callback survives root borrow and pending close"
        );
        assert!(std::rc::Rc::ptr_eq(
            root.selected_scope.as_ref().unwrap(),
            &scope
        ));
    });
    app.update(cx, |root, cx| root.set_closing(false, cx));
    app.read_with(cx, |root, _| assert!(root.pending_catalog.is_empty()));
    app.update(cx, |root, _| {
        root.selected_scope = Some(std::rc::Rc::new(()))
    });
    cx.update(|_, cx| {
        sink(
            crate::client::DiscoveredCatalog {
                owned: vec![],
                unowned: vec![],
            },
            cx,
        )
    });
    app.read_with(cx, |root, _| {
        assert!(root.pending_catalog.is_empty(), "stale payload discarded")
    });
    let identity = Arc::new(());
    let resource = |id| Resources {
        id,
        identity: identity.clone(),
        receipts: receipts.clone(),
        preferences: StartupPreferences {
            preferences: Preferences {
                appearance: Default::default(),
                theme_preset: Default::default(),
                locale_override: None,
            },
            fonts: Default::default(),
            syntax: Default::default(),
            diagnostic: (id == 4).then(|| "PRIVATE_STARTUP_FAILURE_SENTINEL".into()),
            metadata_changed: false,
        },
        workspaces: StartupWorkspaces {
            projects: vec![],
            workspaces: vec![],
            navigation: Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: None,
            },
        },
    };
    let begin = |id, app: &Entity<AppView<Resources>>, cx: &mut gpui_kit::VisualTestContext| {
        let ready = Arc::new(Mutex::new(None));
        let waker = Arc::new(Mutex::new(None));
        app.update_in(cx, |app, window, cx| {
            let context = octarium_logging::LogContext::new().with_reference(
                octarium_logging::IdentityKind::Operation,
                logger
                    .reference(
                        octarium_logging::IdentityKind::Operation,
                        None,
                        &format!("startup-{id}"),
                    )
                    .unwrap(),
            );
            octarium_logging::LogScope::new(logger.clone(), context).run(|| {
                app.begin_startup(
                    id,
                    Held {
                        ready: ready.clone(),
                        waker: waker.clone(),
                    },
                    window,
                    cx,
                )
            })
        });
        cx.run_until_parked();
        (ready, waker)
    };
    type Release = (
        Arc<Mutex<Option<Resources>>>,
        Arc<Mutex<Option<std::task::Waker>>>,
    );
    let release = |(slot, waker): Release, value, cx: &mut gpui_kit::VisualTestContext| {
        *slot.lock().unwrap() = Some(value);
        if let Some(waker) = waker.lock().unwrap().take() {
            waker.wake();
        }
        cx.run_until_parked();
    };
    let first = begin(1, &app, cx);
    app.update(cx, |app, cx| {
        app.start_logging_diagnostic(
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        )
        .unwrap();
        app.poll_diagnostic_capture(cx);
    });
    let pending_diagnostic =
        serde_json::to_value(logger.diagnostic_observation().context()).unwrap();
    let second = begin(2, &app, cx);
    release(second, resource(2), cx);
    app.read_with(cx, |app, _| {
        assert!(Arc::ptr_eq(
            &app.startup
                .as_ref()
                .unwrap()
                .resources()
                .unwrap()
                .resources
                .as_ref()
                .unwrap()
                .identity,
            &identity
        ))
    });
    std::thread::sleep(std::time::Duration::from_millis(12));
    release(first, resource(1), cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1]);
    let third = begin(3, &app, cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2]);
    release(third, resource(99), cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99]);
    let fourth = begin(4, &app, cx);
    release(fourth, resource(4), cx);
    let pending = begin(5, &app, cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4]);
    let mut capture_attempts = app.read_with(cx, |app, _| app.diagnostic_attempts.borrow().clone());
    cx.update(|window, _| window.remove_window());
    drop(app);
    std::thread::sleep(std::time::Duration::from_millis(12));
    release(pending, resource(5), cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5]);
    let (accepted, visual) = cx.cx.add_window_view(|window, cx| {
        let pane = cx.new(|_| Pane);
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            ShellView::new(
                octarium_ui_shell::ShellSlots {
                    navigator: pane.clone().into(),
                    center: pane.into(),
                    workspace: None,
                },
                octarium_ui_shell::ShellLabels {
                    sessions: "Sessions".into(),
                    files: "Files".into(),
                    settings: "Settings".into(),
                    dismiss: "Dismiss".into(),
                    new_session: "New session".into(),
                    subagents: "Subagents".into(),
                },
                cx,
            )
        });
        AppView::<Resources>::new(
            shell,
            settings,
            || octarium_domain::settings::locale::SupportedLocale::EnUs,
            window,
            cx,
        )
    });
    accepted.update(visual, |app, _| app.set_logger(Some(logger.clone())));
    let held = begin(6, &accepted, visual);
    release(held, resource(6), visual);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5]);
    let cancelled = begin(7, &accepted, visual);
    accepted.update(visual, |app, _| {
        app.startup = None;
    });
    release(cancelled, resource(7), visual);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5, 6, 7]);
    let switching = begin(8, &accepted, visual);
    accepted.update(visual, |app, _| {
        app.switching = true;
    });
    release(switching, resource(8), visual);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5, 6, 7, 8]);
    accepted.update(visual, |app, _| {
        app.switching = false;
    });
    let final_owner = begin(9, &accepted, visual);
    release(final_owner, resource(9), visual);
    capture_attempts
        .extend(accepted.read_with(visual, |app, _| app.diagnostic_attempts.borrow().clone()));
    visual.update(|window, _| window.remove_window());
    drop(accepted);
    visual.cx.update(|_| {});
    visual.run_until_parked();
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5, 6, 7, 8, 9]);
    let health = logger.health();
    eprintln!("startup publication admission evidence: {health:?}");
    assert_eq!(health.invalid_fields(), 0);
    let shutdown = guard.shutdown(std::time::Duration::from_millis(500));
    assert!(shutdown.is_completed());
    let final_health = serde_json::to_value(shutdown.health()).unwrap();
    super::capture_verifier::save_attempt(
        &directory,
        logger.run_id(),
        "startup",
        attempt,
        &health_before,
        &final_health,
        &pending_diagnostic,
    );
    super::capture_verifier::final_health(&final_health);
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry
            .path()
            .extension()
            .is_some_and(|e| e == "jsonl" || e == "log")
        {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains("PRIVATE_"));
            if entry.path().extension().unwrap() == "jsonl" {
                records.extend(
                    text.lines()
                        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                );
            }
        }
    }
    super::capture_verifier::validate_records(&records, logger.run_id());
    super::capture_verifier::attempt_counts(&records, &capture_attempts);
    for record in records
        .iter()
        .filter(|r| r["event"].as_str().unwrap().starts_with("app.startup."))
    {
        let id = (1..=9)
            .find(|id| {
                record["context"]["operation_id"]
                    == logger
                        .reference(
                            octarium_logging::IdentityKind::Operation,
                            None,
                            &format!("startup-{id}"),
                        )
                        .unwrap()
                        .as_str()
            })
            .expect("unexpected present startup context");
        assert_eq!(
            records
                .iter()
                .filter(
                    |other| other["event"].as_str().unwrap().starts_with("app.startup.")
                        && other["context"] == record["context"]
                )
                .count(),
            1,
            "duplicate original startup result"
        );
        assert_eq!(
            record["event"],
            match id {
                2 | 6 | 9 => "app.startup.ready",
                4 => "app.startup.degraded",
                _ => "app.startup.discarded",
            }
        );
        let context = octarium_logging::LogContext::new().with_reference(
            octarium_logging::IdentityKind::Operation,
            logger
                .reference(
                    octarium_logging::IdentityKind::Operation,
                    None,
                    &format!("startup-{id}"),
                )
                .unwrap(),
        );
        assert_eq!(record["context"], serde_json::to_value(context).unwrap());
        assert!(record["fields"]["duration_ms"].is_u64());
        if matches!(id, 2 | 4 | 6 | 9) {
            assert_eq!(record["fields"]["selection_present"], false);
            assert_eq!(record["fields"]["owner_present"], true);
            assert_eq!(record["fields"]["rejected_restore_count"], 0);
            assert_eq!(record["fields"]["restore_admission_error_count"], 0);
        } else {
            assert_eq!(record["fields"]["phase"], "publication");
            assert_eq!(record["fields"]["effect"], "none");
            assert_eq!(
                record["fields"]["reason"],
                if id == 5 {
                    "view_retired"
                } else {
                    "superseded"
                }
            );
        }
    }
    for record in records
        .iter()
        .filter(|r| r["event"] == "diagnostic.features.snapshot")
    {
        assert_eq!(record["context"], pending_diagnostic);
        super::capture_verifier::check_record(
            record,
            &pending_diagnostic,
            &serde_json::json!({"terminals_known":true,"terminal_count":0,"terminal_running_count":0,"terminal_closing_count":0,"terminal_cleanup_pending_count":0}),
        );
        let known = record["fields"]["files_known"]
            .as_bool()
            .expect("file knownness");
        assert_eq!(record["fields"]["admitted_io_known"], known);
        for field in ["admitted_io_count", "file_count"] {
            if known {
                assert_eq!(record["fields"][field], 0);
            } else {
                assert!(record["fields"].get(field).is_none());
            }
        }
    }
    let mut missing = false;
    for (id, event, reason) in [
        (1, "app.startup.discarded", Some("superseded")),
        (2, "app.startup.ready", None),
        (4, "app.startup.degraded", None),
        (5, "app.startup.discarded", Some("view_retired")),
        (7, "app.startup.discarded", Some("superseded")),
        (8, "app.startup.discarded", Some("superseded")),
    ] {
        let operation = logger
            .reference(
                octarium_logging::IdentityKind::Operation,
                None,
                &format!("startup-{id}"),
            )
            .unwrap();
        let matching: Vec<_> = records
            .iter()
            .filter(|r| r["event"] == event && r["context"]["operation_id"] == operation.as_str())
            .collect();
        assert!(matching.len() <= 1);
        missing |= matching.is_empty();
        for record in matching {
            assert_eq!(
                record["context"],
                serde_json::to_value(
                    octarium_logging::LogContext::new().with_reference(
                        octarium_logging::IdentityKind::Operation,
                        operation.clone()
                    )
                )
                .unwrap()
            );
            if let Some(reason) = reason {
                assert_eq!(record["fields"]["reason"], reason);
                assert_eq!(record["fields"]["effect"], "none");
                assert_eq!(record["fields"]["phase"], "publication");
                if id == 1 || id == 5 {
                    assert!(record["fields"]["duration_ms"].as_u64().unwrap() >= 12);
                }
            } else {
                assert_eq!(record["fields"]["selection_present"], false);
            }
        }
    }

    let pending: Vec<_> = records
        .iter()
        .filter(|r| {
            r["event"] == "diagnostic.features.snapshot" && r["context"] == pending_diagnostic
        })
        .collect();
    missing |= pending.is_empty();
    // Owner-ready/replacement supplements legitimately share the diagnostic operation.
    // The initial pending sample is first; later samples were checked above individually.
    for pending in pending.into_iter().take(1) {
        assert_eq!(pending["fields"]["files_known"], false);
        assert_eq!(pending["fields"]["terminals_known"], true);
        assert_eq!(pending["fields"]["admitted_io_known"], false);
        assert!(pending["fields"].get("admitted_io_count").is_none());
        assert!(pending["fields"].get("file_count").is_none());
        assert_eq!(pending["fields"]["terminal_count"], 0);
    }
    super::capture_verifier::finish(missing, &health_before, &final_health)
}
