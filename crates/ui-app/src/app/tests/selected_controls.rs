//! Root routing fixture; registration is a spy, not canonical persistence proof.
use std::sync::{Arc, Mutex};

use gpui_kit::{AppContext, ParentElement, Styled, TestAppContext, div, test::TestWindowExt as _};
use minipi_api::{identity::ResourceKey, *};

use crate::{app::*, client::*};
mod diagnostic_capture;
mod diagnostic_composition;
mod dock_commands;
mod file_controls;
mod restore_logging;

struct Controlled(ServiceId);
impl Backend for Controlled {
    fn identity(&self) -> ServiceId {
        self.0.clone()
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sessions: true,
            settings: true,
            extensions: false,
            files: false,
            file_save: false,
            workspace_registry: true,
            request_capacity: std::num::NonZeroUsize::new(32).unwrap(),
            subscription_capacity: std::num::NonZeroUsize::new(32).unwrap(),
            lifetime: LocalLifetimePolicy::desktop(),
        }
    }
    fn command(&self, _: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Busy,
            "controlled pending service",
        ))
    }
    fn query(&self, _: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Busy,
            "controlled pending service",
        ))
    }
    fn snapshot_subscribe(
        &self,
        _: Vec<ResourceKey>,
        _: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        Err(BackendError::new(
            ErrorCode::Busy,
            "controlled pending service",
        ))
    }
    fn cancel(&self, _: &RequestId) -> Result<Cancellation, BackendError> {
        Ok(Cancellation::AlreadyCompleted)
    }
}
struct Files;
impl minipi_ui_files::client::FilePolicyFactory for Files {
    fn resolve(
        &self,
        _: &minipi_domain::workspace::WorkspaceId,
        _: &minipi_domain::workspace::WorkspaceFileId,
    ) -> Result<Box<dyn minipi_ui_files::client::ResolveFileJob>, String> {
        Err("unused file".into())
    }
    fn bind(
        &self,
        _: &minipi_domain::workspace::WorkspaceId,
        _: &minipi_domain::workspace::WorkspaceFileId,
    ) -> Result<Box<dyn minipi_ui_files::client::FilePolicy>, String> {
        Err("unused file".into())
    }
}
#[derive(Default)]
struct Spy {
    workspace_captures: Vec<WorkspaceCapture>,
    syntax_directory: Option<std::path::PathBuf>,
    files: Option<Arc<dyn minipi_ui_files::client::FilePolicyFactory>>,
    empty_sessions: bool,
    initial_summary: Option<minipi_domain::SessionSummary>,
    diagnostic_writer: Option<Arc<Mutex<minipi_backend::persistence::ClientPreferenceCoordinator>>>,
    navigation_removals: usize,
    navigation_removal_failure: Option<bool>,
    backend: Option<BackendHandle>,
    terminal: Option<Arc<TerminalFixture>>,
    retired: usize,
    terminal_calls: usize,
    inputs: Vec<(WorkspaceKey, Vec<minipi_domain::SessionId>)>,
    fail: bool,
    fail_native_admission: bool,
    classified_retirement_failure: bool,
    native_deadline: Option<std::time::Instant>,
    native_cancelled: usize,
    native_retired: usize,
    readback: Option<DiscoveryReadback>,
}
struct TerminalFixture {
    term: Mutex<alacritty_terminal::Term<super::startup_controls::Events>>,
    writes: Mutex<Vec<Vec<u8>>>,
    requests: std::sync::atomic::AtomicUsize,
    starts: std::sync::atomic::AtomicUsize,
    exited: std::sync::atomic::AtomicBool,
    reaped: std::sync::atomic::AtomicBool,
}
struct FixtureFactory(Arc<TerminalFixture>);
impl minipi_ui_terminal::runtime::TerminalFactory for FixtureFactory {
    type Runtime = TerminalFixture;
    fn spawn(self, _: &std::path::Path) -> Result<Arc<Self::Runtime>, String> {
        self.0
            .starts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self.0)
    }
}
impl minipi_ui_terminal::runtime::TerminalRuntime for TerminalFixture {
    type Events = super::startup_controls::Events;
    fn with_term<V>(&self, f: impl FnOnce(&mut alacritty_terminal::Term<Self::Events>) -> V) -> V {
        f(&mut self.term.lock().unwrap())
    }
    fn take_changed(&self) -> bool {
        false
    }
    fn title(&self) -> String {
        "Controlled terminal".into()
    }
    fn set_default_colors(
        &self,
        _: alacritty_terminal::vte::ansi::Rgb,
        _: alacritty_terminal::vte::ansi::Rgb,
    ) {
    }
    fn default_color(
        _: usize,
        defaults: [alacritty_terminal::vte::ansi::Rgb; 2],
    ) -> alacritty_terminal::vte::ansi::Rgb {
        defaults[0]
    }
    fn error(&self) -> Option<String> {
        None
    }
    fn exited(&self) -> bool {
        self.exited.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn cleanup_finished(&self) -> bool {
        self.reaped.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn write(&self, bytes: Vec<u8>) -> Result<(), String> {
        self.writes.lock().unwrap().push(bytes);
        Ok(())
    }
    fn resize(&self, _: minipi_ui_terminal::runtime::TerminalSize) -> Result<(), String> {
        Ok(())
    }
    fn request_shutdown(&self) {
        self.requests
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    fn shutdown_until(&self, _: std::time::Instant) -> Result<(), String> {
        if self.cleanup_finished() {
            Ok(())
        } else {
            Err("not reaped".into())
        }
    }
}
struct Binding {
    key: WorkspaceKey,
}
impl SelectedBinding<Resources> for Binding {
    type TerminalFactory = FixtureFactory;
    fn workspace_root(&self) -> &std::path::Path {
        std::path::Path::new("/selected")
    }
    fn terminal_factory(
        &self,
        resources: &Resources,
        _: &minipi_domain::workspace::WorkspaceTerminalId,
    ) -> Result<Self::TerminalFactory, String> {
        assert!(std::ptr::eq(self, &resources.binding));
        resources.spy.lock().unwrap().terminal_calls += 1;
        resources
            .spy
            .lock()
            .unwrap()
            .terminal
            .clone()
            .map(FixtureFactory)
            .ok_or("unused terminal".into())
    }
    fn construct_selected(
        &self,
        resources: &Resources,
        restored: Option<&RestoredWorkspace>,
        callbacks: crate::client::MaterialCallbacks,
        catalog: CatalogSink,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> Result<SelectedFeatures, String> {
        assert!(std::ptr::eq(self, &resources.binding));
        let sessions = minipi_ui_sessions::SessionsHandle::from_backend(
            resources
                .spy
                .lock()
                .unwrap()
                .backend
                .clone()
                .unwrap_or_else(|| {
                    Arc::new(Controlled(ServiceId {
                        backend: self.key.backend.clone(),
                        epoch: 1,
                    }))
                }),
            self.key.clone(),
            None,
        )
        .map_err(|e| e.to_string())?;
        let files = minipi_ui_files::FilesSurface::new(
            minipi_ui_files::WorkspaceService::new(self.key.workspace.clone(), |_| Ok(vec![])),
            resources
                .spy
                .lock()
                .unwrap()
                .files
                .clone()
                .unwrap_or_else(|| Arc::new(Files)),
            "Files".into(),
            vec![],
            window,
            cx,
        )
        .map_err(|e| e.to_string())?;
        catalog(
            DiscoveredCatalog {
                owned: vec![summary("closed")],
                unowned: vec![],
            },
            cx,
        );
        let navigator = cx.new(|_| ButtonPane(None));
        let mut features = SelectedFeatures::new(
            sessions,
            files,
            navigator.clone().into(),
            minipi_ui_framework::PanelRegistry::default(),
            callbacks.clone(),
            window,
            cx,
        )?;
        if !resources.spy.lock().unwrap().empty_sessions {
            features
                .sessions
                .open_retained(
                    resources
                        .spy
                        .lock()
                        .unwrap()
                        .initial_summary
                        .clone()
                        .unwrap_or_else(|| summary("anchor")),
                    None,
                    window,
                    cx,
                )
                .map_err(|error| format!("{error:?}"))?;
            features.open_session(&minipi_domain::SessionId::new("anchor"), None, window, cx)?;
        }
        if let Some(restored) = restored {
            let report = features
                .dock
                .restore(&restored.layout.dock, |_| Ok(()), window, cx)?;
            assert!(report.rejected.is_empty());
            assert!(report.admission_errors.is_empty());
        }
        let area = features
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        if !resources.spy.lock().unwrap().empty_sessions {
            let target = current_target(&area, cx);
            navigator.update(cx, |pane, _| pane.0 = Some((callbacks, target, area)));
        }
        Ok(features)
    }
}
struct ButtonPane(
    Option<(
        crate::client::MaterialCallbacks,
        gpui_kit::component::dock::NodeId,
        Entity<gpui_kit::component::dock::DockArea>,
    )>,
);
impl Render for ButtonPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            gpui_kit::component::button::Button::new("fixture-new-session")
                .label("Create")
                .on_click(cx.listener(|view, _, window, cx| {
                    let (callback, _, area) = view.0.as_ref().unwrap();
                    let before = area
                        .read(cx)
                        .layout(gpui_kit::component::dock::DockPlacement::Center)
                        .unwrap();
                    let target = before
                        .node_ids()
                        .into_iter()
                        .find(|node| {
                            matches!(
                                before.find_node(*node).unwrap().kind(),
                                gpui_kit::component::dock::PaneRef::Tabs { .. }
                            )
                        })
                        .unwrap();
                    (callback.0)(
                        crate::client::MaterialIntent::NewSession { target },
                        window,
                        cx,
                    );
                    let tree = area
                        .read(cx)
                        .layout(gpui_kit::component::dock::DockPlacement::Center)
                        .unwrap();
                    let group = tree
                        .node_ids()
                        .into_iter()
                        .find(|node| {
                            matches!(
                                tree.find_node(*node).unwrap().kind(),
                                gpui_kit::component::dock::PaneRef::Tabs { .. }
                            )
                        })
                        .unwrap();
                    match tree.find_node(group).unwrap().kind() {
                        gpui_kit::component::dock::PaneRef::Tabs { panels, .. } => assert_eq!(
                            panels.len(),
                            2,
                            "panel must occupy original captured tab group"
                        ),
                        _ => panic!("captured group changed kind"),
                    }
                })),
        )
    }
}
fn summary(id: &str) -> minipi_domain::SessionSummary {
    minipi_domain::SessionSummary {
        id: minipi_domain::SessionId::new(id),
        session_file: None,
        workspace_root: "/selected".into(),
        name: None,
        name_display: None,
        first_message: None,
        last_activity: 1,
        runtime_state: Default::default(),
        unread_activity: false,
    }
}
struct Resources {
    binding: Binding,
    spy: Arc<Mutex<Spy>>,
    preferences: StartupPreferences,
    workspaces: StartupWorkspaces,
    restored: Option<RestoredWorkspace>,
}
impl StartupView for Resources {
    fn syntax_resource_directory(&self) -> Option<std::path::PathBuf> {
        self.spy.lock().unwrap().syntax_directory.clone()
    }
    fn preferences(&self) -> &StartupPreferences {
        &self.preferences
    }
    fn workspaces(&self) -> &StartupWorkspaces {
        &self.workspaces
    }
    fn restored_workspace(
        &self,
        workspace: &minipi_domain::workspace::WorkspaceId,
    ) -> Option<&RestoredWorkspace> {
        self.restored
            .as_ref()
            .filter(|restored| &restored.layout.workspace == workspace)
    }
}
impl SessionRegistration for Resources {
    fn register_new_session(
        &mut self,
        key: &WorkspaceKey,
        ids: &[minipi_domain::SessionId],
    ) -> Result<minipi_domain::SessionSummary, String> {
        let mut spy = self.spy.lock().unwrap();
        spy.inputs.push((key.clone(), ids.to_vec()));
        if spy.fail {
            Err("original admission error".into())
        } else {
            Ok(summary("created"))
        }
    }
}
impl SessionDiscovery for Resources {
    fn begin_discovery(&self) -> Result<Option<Box<dyn DiscoveryRequest<Self>>>, String> {
        Ok(Some(Box::new(LateRequest(self.spy.clone()))))
    }
}
struct LateRequest(Arc<Mutex<Spy>>);
impl DiscoveryRequest<Resources> for LateRequest {
    fn poll(&mut self, _: &Resources) -> Result<Option<DiscoveryReadback>, String> {
        Ok(self.0.lock().unwrap().readback.take())
    }
    fn cancel(&mut self) -> Result<Cancellation, String> {
        Ok(Cancellation::AlreadyCompleted)
    }
}
impl RootStartupResources for Resources {
    type Binding = Binding;
    fn log_diagnostic_snapshot(
        &self,
        logger: &minipi_logging::Logger,
        observation: &minipi_logging::DiagnosticObservation,
    ) {
        if !logger.diagnostic_is_current(observation) {
            return;
        }
        if let Some(writer) = &self.spy.lock().unwrap().diagnostic_writer {
            writer
                .lock()
                .unwrap()
                .log_diagnostic_snapshot(logger, &observation.context());
        }
    }
    fn request_id(&self) -> u64 {
        1
    }
    fn retire(self, _: gpui_kit::BackgroundExecutor) {
        self.spy.lock().unwrap().retired += 1;
    }
    fn selected_binding(&self) -> Option<(&minipi_domain::workspace::WorkspaceId, &Binding)> {
        Some((&self.binding.key.workspace, &self.binding))
    }
}
struct Startup(Resources);
impl crate::ports::StartupPort for Startup {
    type Resources = Resources;
    fn resolve(self, _: u64) -> Resources {
        self.0
    }
}

#[gpui_kit::test]
fn selected_material_uses_closed_catalog_and_admission_error_is_inert(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let spy = Arc::new(Mutex::new(Spy::default()));
    let key = WorkspaceKey {
        backend: BackendId::parse("root-controlled").unwrap(),
        workspace: minipi_domain::workspace::WorkspaceId::parse("selected").unwrap(),
    };
    let resources = Resources {
        restored: None,
        binding: Binding { key: key.clone() },
        spy: spy.clone(),
        preferences: StartupPreferences {
            preferences: Preferences {
                appearance: Default::default(),
                theme_preset: Default::default(),
                locale_override: Some("zh-CN".into()),
            },
            fonts: Default::default(),
            syntax: Default::default(),
            diagnostic: None,
            metadata_changed: false,
        },
        workspaces: StartupWorkspaces {
            projects: vec![],
            workspaces: vec![],
            navigation: Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: Some(key.workspace.clone()),
            },
        },
    };
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let pane = cx.new(|_| ButtonPane(None));
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            ShellView::new(
                minipi_ui_shell::ShellSlots {
                    navigator: pane.clone().into(),
                    center: pane.into(),
                    workspace: None,
                },
                minipi_ui_shell::ShellLabels {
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
        let root = cx.new(|cx| {
            AppView::<Resources, TerminalFixture>::new(
                shell,
                settings,
                || minipi_domain::settings::locale::SupportedLocale::EnUs,
                window,
                cx,
            )
        });
        root.update(cx, |root, cx| {
            root.begin_startup(1, Startup(resources), window, cx)
        });
        *slot.borrow_mut() = Some(root.clone());
        gpui_kit::component::Root::new(root, window, cx)
    });
    let root = slot.borrow().as_ref().unwrap().clone();
    cx.run_until_parked();
    root.read_with(cx, |root, _| {
        assert!(
            root.catalog
                .sessions
                .contains_key(&minipi_domain::SessionId::new("closed"))
        );
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .resource(&minipi_domain::SessionId::new("closed"))
                .is_none()
        );
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1000.)));
    root.update_in(cx, |root, window, cx| {
        root.apply_locale(
            minipi_domain::settings::locale::SupportedLocale::ZhCn,
            window,
            cx,
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("fixture-new-session", cx);
    });
    assert_eq!(
        spy.lock().unwrap().inputs,
        vec![(key, vec![minipi_domain::SessionId::new("closed")])]
    );
    let before = root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let id = minipi_domain::SessionId::new("created");
        assert!(features.sessions.read().resource(&id).is_some());
        assert!(features.sessions.read().panel(&id).is_some());
        let panel = features.sessions.read().panel(&id).unwrap().clone();
        assert_eq!(
            gpui_kit::component::dock::Panel::tab_name(panel.read(cx), cx)
                .unwrap()
                .as_ref(),
            "新会话",
            "new panels inherit the already selected locale"
        );
        let navigator = features
            .navigator
            .clone()
            .downcast::<ButtonPane>()
            .ok()
            .unwrap();
        let area = navigator.read(cx).0.as_ref().unwrap().2.clone();
        let mounted = area.read(cx).panel(panel.entity_id().into()).unwrap();
        assert_eq!(
            mounted.view().entity_id(),
            panel.entity_id(),
            "Dock adopts the exact retained SessionPanel"
        );
        assert_eq!(root.catalog.selected, Some(id));
        (
            root.catalog.sessions.clone(),
            root.catalog.active_order.clone(),
            root.catalog.selected.clone(),
            features.sessions.read().open_ids(),
            format!("{:?}", features.dock.capture(cx)),
        )
    });
    spy.lock().unwrap().fail = true;
    root.update(cx, |root, cx| {
        root.set_closing(true, cx);
        root.set_closing(false, cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("fixture-new-session", cx);
    });
    assert_eq!(
        spy.lock().unwrap().inputs.len(),
        2,
        "cancel resumes same Material callback"
    );
    let after = root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        (
            root.catalog.sessions.clone(),
            root.catalog.active_order.clone(),
            root.catalog.selected.clone(),
            features.sessions.read().open_ids(),
            format!("{:?}", features.dock.capture(cx)),
        )
    });
    assert_eq!(
        before, after,
        "registration error leaves catalog, open resources and Dock unchanged"
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("shell-toasts").is_some(),
            "original admission error reaches actual Shell feedback"
        );
    });
    let edited_id = minipi_domain::SessionId::new("created");
    let late_id = minipi_domain::SessionId::new("late");
    let original = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        features
            .sessions
            .set_draft(
                &edited_id,
                minipi_domain::session::DraftMode::Prompt,
                "user edit".into(),
                cx,
            )
            .unwrap();
        let identity = features
            .sessions
            .read()
            .resource(&edited_id)
            .unwrap()
            .entity_id();
        use gpui_kit::Focusable as _;
        let focus = features
            .sessions
            .panel(&edited_id)
            .unwrap()
            .read(cx)
            .focus_handle(cx);
        window.focus(&focus, cx);
        let mut saved = features.dock.capture(cx);
        let leaf = minipi_ui_framework::encode_panel_state(
            &minipi_domain::workspace::WorkspacePanelPayload::Session(late_id.clone()),
        );
        fn append(
            state: &mut gpui_kit::component::dock::PanelState,
            leaf: gpui_kit::component::dock::PanelState,
        ) -> bool {
            if matches!(
                state.info,
                gpui_kit::component::dock::PanelInfo::Tabs { .. }
            ) {
                state.children.push(leaf);
                return true;
            }
            for child in &mut state.children {
                if append(child, leaf.clone()) {
                    return true;
                }
            }
            false
        }
        assert!(append(&mut saved.center, leaf));
        let current_without_removed = saved.clone();
        let removed_id = minipi_domain::SessionId::new("removed");
        assert!(append(
            &mut saved.center,
            minipi_ui_framework::encode_panel_state(
                &minipi_domain::workspace::WorkspacePanelPayload::Session(removed_id.clone())
            )
        ));
        let report = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert!(contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(removed_id.clone()),
            cx
        ));
        let report = features
            .dock
            .restore(&current_without_removed, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert!(!contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(removed_id),
            cx
        ));
        assert!(contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(late_id.clone()),
            cx
        ));
        let placement = format!("{:?}", features.dock.capture(cx));
        root.set_closing(true, cx);
        (identity, focus, placement)
    });
    let seed = |id: &str, prompt: &str| SessionCapture {
        id: minipi_domain::SessionId::new(id),
        summary: summary(id),
        prompt: prompt.into(),
        displayed: None,
    };
    spy.lock().unwrap().readback = Some(DiscoveryReadback {
        catalog: DiscoveredCatalog {
            owned: vec![summary("late"), summary("removed")],
            unowned: vec![],
        },
        eligible: vec![
            seed("late", "restored draft"),
            seed("late", "duplicate must not overwrite"),
            seed("created", "must not overwrite"),
            seed("removed", "removed draft"),
        ],
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(4));
    cx.run_until_parked();
    root.read_with(cx, |root, _| {
        assert!(!root.pending_eligible.is_empty());
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .resource(&late_id)
                .is_none()
        );
    });
    let held_sessions = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let read_lease = held_sessions.read();
    root.update(cx, |root, cx| root.set_closing(false, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    root.read_with(cx, |root, _| {
        assert!(
            !root.pending_eligible.is_empty(),
            "Busy preserves the sole eligible result"
        )
    });
    drop(read_lease);
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let read = features.sessions.read();
        assert_eq!(
            read.resource(&late_id)
                .unwrap()
                .read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "restored draft"
        );
        assert!(
            read.resource(&minipi_domain::SessionId::new("removed"))
                .is_none(),
            "removed saved slot is never reopened"
        );
        let edited = read.resource(&edited_id).unwrap();
        assert_eq!(edited.entity_id(), original.0);
        assert_eq!(
            edited.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "user edit"
        );
        assert_eq!(
            read.focused(),
            Some(&edited_id),
            "late retained-open does not select"
        );
        assert_eq!(root.catalog.selected, Some(edited_id.clone()));
        assert!(root.pending_eligible.is_empty());
        assert_eq!(
            format!("{:?}", features.dock.capture(cx)),
            original.2,
            "late fill preserves current placement, active tab and order"
        );
        let panel = features.sessions.panel(&late_id).unwrap();
        let navigator = features
            .navigator
            .clone()
            .downcast::<ButtonPane>()
            .ok()
            .unwrap();
        let area = navigator.read(cx).0.as_ref().unwrap().2.clone();
        assert_eq!(
            area.read(cx)
                .panel(panel.entity_id().into())
                .unwrap()
                .view()
                .entity_id(),
            panel.entity_id()
        );
    });
    cx.update(|window, _| {
        assert!(
            original.1.is_focused(window),
            "late placeholder fill preserves actual editor focus"
        )
    });
    let navigator = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .navigator
            .clone()
            .downcast::<ButtonPane>()
            .ok()
            .unwrap()
    });
    cx.update(|window, cx| {
        let (callback, _, area) = navigator.read(cx).0.as_ref().unwrap().clone();
        let target = current_target(&area, cx);
        (callback.0)(
            crate::client::MaterialIntent::NewTerminal { target },
            window,
            cx,
        );
    });
    assert_eq!(
        spy.lock().unwrap().terminal_calls,
        1,
        "Root forwards its actual resource to terminal admission"
    );
    let runtime = Arc::new(TerminalFixture {
        writes: Default::default(),
        term: Mutex::new(alacritty_terminal::Term::new(
            alacritty_terminal::term::Config::default(),
            &minipi_ui_terminal::runtime::TerminalSize::default(),
            super::startup_controls::Events,
        )),
        requests: Default::default(),
        starts: Default::default(),
        exited: Default::default(),
        reaped: Default::default(),
    });
    spy.lock().unwrap().terminal = Some(runtime.clone());
    cx.update(|window, cx| {
        let (callback, _, area) = navigator.read(cx).0.as_ref().unwrap().clone();
        let target = current_target(&area, cx);
        (callback.0)(
            crate::client::MaterialIntent::NewTerminal { target },
            window,
            cx,
        );
    });
    // Lose the adopted UI continuation before its admitted background job runs.
    root.update(cx, |root, _| {
        root.startup = None;
        root.selected = None;
        root.terminals = Default::default();
    });
    assert_eq!(spy.lock().unwrap().retired, 0);
    cx.run_until_parked();
    assert_eq!(runtime.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        runtime.requests.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    assert_eq!(
        spy.lock().unwrap().retired,
        0,
        "failed physical cleanup retains original resource owner"
    );
    runtime
        .reaped
        .store(true, std::sync::atomic::Ordering::SeqCst);
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(4));
    cx.run_until_parked();
    assert_eq!(
        spy.lock().unwrap().retired,
        1,
        "owner retires only after physical completion"
    );
}

fn current_target(
    area: &Entity<gpui_kit::component::dock::DockArea>,
    cx: &gpui_kit::App,
) -> gpui_kit::component::dock::NodeId {
    let tree = area
        .read(cx)
        .layout(gpui_kit::component::dock::DockPlacement::Center)
        .unwrap();
    tree.node_ids()
        .into_iter()
        .find(|id| {
            matches!(
                tree.find_node(*id).unwrap().kind(),
                gpui_kit::component::dock::PaneRef::Tabs { .. }
            )
        })
        .unwrap()
}
fn contains_slot(
    host: &minipi_ui_framework::DockHost,
    key: &minipi_domain::workspace::WorkspaceTabKey,
    cx: &gpui_kit::App,
) -> bool {
    fn contains(
        state: &gpui_kit::component::dock::PanelState,
        key: &minipi_domain::workspace::WorkspaceTabKey,
    ) -> bool {
        if let gpui_kit::component::dock::PanelInfo::Panel(value) = &state.info
            && let Ok(minipi_domain::workspace::DecodedPanelPayload::Known(payload)) =
                minipi_domain::workspace::decode_panel_payload(value)
        {
            return &payload.key() == key;
        }
        state.children.iter().any(|child| contains(child, key))
    }
    contains(&host.capture(cx).center, key)
}

/// The retained feature controller owns every close intent. This service fixture
/// supplies original asynchronous receipts, including a live opening snapshot;
/// it never substitutes a controller or resolves a Dock request itself.
struct ClosingBackend {
    service: ServiceId,
    workspace: WorkspaceKey,
    hub: minipi_api::events::EventHub<BackendSnapshot, minipi_api::events::BackendEvent>,
    queue: minipi_api::requests::RequestQueue<Command, CommandResult>,
    receiver: Mutex<minipi_api::requests::RequestReceiver<Command, CommandResult>>,
    opens: std::sync::atomic::AtomicUsize,
    pending: Mutex<
        std::collections::VecDeque<minipi_api::requests::AdmittedRequest<Command, CommandResult>>,
    >,
}
impl ClosingBackend {
    fn new(active: bool) -> Arc<Self> {
        use minipi_api::{identity::EventCursor, snapshots::*};
        let workspace = WorkspaceKey {
            backend: BackendId::parse("close-integration").unwrap(),
            workspace: minipi_domain::workspace::WorkspaceId::parse("selected").unwrap(),
        };
        let service = ServiceId {
            backend: workspace.backend.clone(),
            epoch: 4,
        };
        let session = SessionSnapshot {
            key: SessionKey {
                workspace: workspace.clone(),
                session: minipi_domain::SessionId::new("anchor"),
            },
            generation: None,
            transition_prepared: false,
            summary: summary("anchor"),
            opening: Some(OpeningSnapshot {
                incarnation: 1,
                history_loading: false,
                history_error: None,
                source_revision: 0,
            }),
            extension_request_version: None,
            editor_text: None,
            queue: vec![],
            revision: 0,
            transcript: minipi_domain::session::provenance::TranscriptSnapshot {
                sources: 0,
                stream: 0,
                active: None,
                retained: None,
                completed: vec![],
            },
            conversation: (&minipi_domain::ConversationState::default()).into(),
            settings: SettingsSnapshot {
                catalog_loaded: true,
                ..Default::default()
            },
            runtime: if active {
                minipi_domain::RuntimeState::Running
            } else {
                minipi_domain::RuntimeState::Idle
            },
        };
        let state = BackendSnapshot {
            queue_recoveries: Vec::new(),
            cursor: EventCursor {
                service: service.clone(),
                revision: 0,
            },
            registry: RegistrySnapshot {
                projects: vec![],
                workspaces: vec![minipi_domain::workspace::WorkspaceDefinition {
                    id: workspace.workspace.clone(),
                    project_id: minipi_domain::workspace::ProjectId::from_persisted_path(
                        std::path::Path::new("/selected"),
                    )
                    .unwrap(),
                    name: "Fixture workspace".into(),
                    session_ids: vec![],
                }],
            },
            sessions: vec![Arc::new(session)],
        };
        let (queue, receiver) = minipi_api::requests::RequestQueue::bounded(
            service.clone(),
            std::num::NonZeroUsize::new(32).unwrap(),
        );
        Arc::new(Self {
            hub: minipi_api::events::EventHub::new(service.clone(), state),
            service,
            workspace,
            queue,
            receiver: Mutex::new(receiver),
            opens: Default::default(),
            pending: Default::default(),
        })
    }
    fn next(&self) -> minipi_api::requests::AdmittedRequest<Command, CommandResult> {
        self.pending
            .lock()
            .unwrap()
            .pop_front()
            .expect("original owner admitted a command")
    }
    fn prepare(&self) -> minipi_api::identity::PreparationToken {
        let request = self.next();
        let Command::PrepareSessionCloseAtBy { session, .. } = request.payload else {
            panic!("expected original preparation")
        };
        let token = minipi_api::identity::PreparationToken {
            service: self.service.clone(),
            sequence: request.completion.id().sequence,
            revision: 1,
        };
        let state = self
            .hub
            .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
            .unwrap()
            .snapshot;
        let lease = state
            .sessions
            .iter()
            .find(|observed| observed.key == session)
            .and_then(|observed| observed.generation)
            .map(|generation| minipi_api::identity::RuntimeLease {
                service: self.service.clone(),
                session: session.clone(),
                generation,
            });
        request
            .completion
            .complete(Ok(CommandResult::SessionClosePrepared {
                token: token.clone(),
                session,
                lease,
            }))
            .unwrap();
        token
    }
}
impl Backend for ClosingBackend {
    fn new_subagent_inspection(
        &self,
        target: minipi_domain::session::subagents::SubagentInspectionTarget,
        lines: usize,
    ) -> Result<minipi_domain::session::subagents::SubagentInspectionRequest, BackendError> {
        use minipi_domain::session::subagents::*;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        match target {
            SubagentInspectionTarget::Legacy { async_id, child_id } => {
                Ok(SubagentInspectionRequest::Legacy(SubagentInspectRequest {
                    request_id: format!(
                        "legacy-{}",
                        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                    ),
                    async_id,
                    child_id,
                    lines,
                }))
            }
            _ => Err(BackendError::new(
                ErrorCode::Unsupported,
                "controlled observation inspection unavailable",
            )),
        }
    }
    fn new_subagent_steering(
        &self,
        target: minipi_domain::session::subagents::observation::ObservationTarget,
        message: String,
    ) -> Result<minipi_domain::session::subagents::observation::ObservationSteerRequest, BackendError>
    {
        static NEXT_CONTROL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Ok(
            minipi_domain::session::subagents::observation::ObservationSteerRequest {
                request_id: format!(
                    "fixture-control-{}",
                    NEXT_CONTROL.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ),
                target,
                message,
                receipt_only: false,
            },
        )
    }
    fn identity(&self) -> ServiceId {
        self.service.clone()
    }
    fn capabilities(&self) -> Capabilities {
        Controlled(self.service.clone()).capabilities()
    }
    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        let handle = self.queue.submit(command)?;
        let request = self.receiver.lock().unwrap().try_recv().unwrap();
        assert!(request.completion.begin_execution()?);
        match &request.payload {
            Command::OpenSession { session, .. }
            | Command::OpenSessionAt { session, .. }
            | Command::OpenSessionInitialized { session, .. } => {
                self.opens.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                request
                    .completion
                    .complete(Ok(CommandResult::SessionOpened(session.clone())))?;
                // A real OpenSession receipt is accompanied by its owning service
                // observation, including a previously unvisited eligible session.
                let state = self
                    .hub
                    .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)?
                    .snapshot;
                if let Some(observed) = state
                    .sessions
                    .iter()
                    .find(|observed| &observed.key == session)
                    .cloned()
                {
                    self.hub
                        .publish(|_| minipi_api::events::BackendEvent::SessionChanged(observed))?;
                }
            }
            Command::Settings {
                intent: minipi_api::commands::SettingsIntent::Refresh,
                ..
            } => {
                request
                    .completion
                    .complete(Ok(CommandResult::Applied { revision: 0 }))?;
            }
            Command::InspectSubagent {
                lease,
                request: inspect,
            } => {
                let mut snapshot = self
                    .hub
                    .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)?
                    .snapshot;
                let session = snapshot
                    .sessions
                    .iter_mut()
                    .find(|session| session.key == lease.session)
                    .unwrap();
                let reply = serde_json::json!({
                    "kind":"pi-subagents.inspect-reply", "version":1,
                    "requestId":inspect.request_id,"asyncId":inspect.async_id,"childId":inspect.child_id,
                    "task":"legacy task", "messages":[{"role":"assistant", "kind":"text", "text":format!("stream {} {}", inspect.async_id, inspect.child_id.as_deref().unwrap_or("root"))}]
                });
                Arc::make_mut(session)
                    .conversation
                    .subagent_inspections
                    .push_back(minipi_domain::session::subagents::SubagentInspection {
                        history: None,
                        source: reply.to_string(),
                        reply: serde_json::from_value(reply).unwrap(),
                    });
                self.hub.replace_snapshot_and_require_resync(|cursor| {
                    snapshot.cursor = cursor.clone();
                    snapshot
                })?;
                request
                    .completion
                    .complete(Ok(CommandResult::InspectionDispatched {
                        lease: lease.clone(),
                        request: inspect.clone(),
                    }))?;
            }
            Command::InspectSubagentObservation { .. } => {
                request.completion.complete(Err(BackendError::new(
                    ErrorCode::Busy,
                    "controlled inspection unavailable",
                )))?;
            }
            Command::CancelSubagentInspection { .. } => {
                request
                    .completion
                    .complete(Ok(CommandResult::Applied { revision: 0 }))?;
            }
            Command::PrepareSessionCloseAtBy { .. }
            | Command::CancelSessionClose { .. }
            | Command::CommitSessionClose { .. }
            | Command::PromptWithImages { .. }
            | Command::SteerSubagentObservation { .. } => {
                self.pending.lock().unwrap().push_back(request)
            }
            _ => panic!("unexpected service command: {:?}", request.payload),
        }
        Ok(handle)
    }
    fn query(&self, _: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Busy,
            "original completion remains pending",
        ))
    }
    fn snapshot_subscribe(
        &self,
        _: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        let bootstrap = self
            .hub
            .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), wake)?;
        let mut snapshot = bootstrap.snapshot;
        snapshot.cursor = bootstrap.cursor;
        Ok(SnapshotSubscription {
            snapshot,
            subscription: bootstrap.subscription,
        })
    }
    fn cancel(&self, _: &RequestId) -> Result<Cancellation, BackendError> {
        Ok(Cancellation::TooLate)
    }
}

type MountedApp<'a> = (
    Entity<AppView<Resources, TerminalFixture>>,
    Arc<Mutex<Spy>>,
    &'a mut gpui_kit::VisualTestContext,
);

fn mounted_app(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
) -> MountedApp<'_> {
    mounted_app_with_empty(cx, backend, terminal, false)
}
fn mounted_app_with_empty(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    empty_sessions: bool,
) -> MountedApp<'_> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let spy = Arc::new(Mutex::new(Spy {
        empty_sessions,
        backend: Some(backend.clone()),
        terminal,
        ..Default::default()
    }));
    let resources = Resources {
        binding: Binding {
            key: backend.workspace.clone(),
        },
        spy: spy.clone(),
        restored: None,
        preferences: StartupPreferences {
            preferences: Preferences {
                appearance: Default::default(),
                theme_preset: Default::default(),
                locale_override: None,
            },
            fonts: Default::default(),
            syntax: Default::default(),
            diagnostic: None,
            metadata_changed: false,
        },
        workspaces: StartupWorkspaces {
            projects: vec![],
            workspaces: vec![],
            navigation: Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: Some(backend.workspace.workspace.clone()),
            },
        },
    };
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let pane = cx.new(|_| ButtonPane(None));
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            ShellView::new(
                minipi_ui_shell::ShellSlots {
                    navigator: pane.clone().into(),
                    center: pane.into(),
                    workspace: None,
                },
                minipi_ui_shell::ShellLabels {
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
        let root = cx.new(|cx| {
            AppView::<Resources, TerminalFixture>::new(
                shell,
                settings,
                || minipi_domain::settings::locale::SupportedLocale::EnUs,
                window,
                cx,
            )
        });
        root.update(cx, |root, cx| {
            root.begin_startup(1, Startup(resources), window, cx)
        });
        *slot.borrow_mut() = Some(root.clone());
        gpui_kit::component::Root::new(root, window, cx)
    });
    cx.run_until_parked();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1000.)));
    let root = slot.borrow().as_ref().unwrap().clone();
    root.update_in(cx, |root, window, cx| root.poll_hosting(window, cx));
    (root, spy, cx)
}
/// The dock title control reveals its close command on pointer entry; tests
/// must enter the tab before clicking, exactly like an operator moving the
/// pointer onto the tab.
fn click_tab_close(
    window: &mut gpui_kit::Window,
    panel: gpui_kit::EntityId,
    cx: &mut gpui_kit::App,
) {
    use gpui_kit::test::TestWindowExt as _;
    window.render_frame(cx);
    window.hover(("framework-tab-title", panel), cx);
    window.render_frame(cx);
    window.click(("framework-tab-close", panel), cx);
}

fn poll_app(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    root.update_in(cx, |root, _, cx| root.poll_terminals(cx));
    root.update_in(cx, |root, window, cx| root.poll_hosting(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
}

#[gpui_kit::test]
fn visible_stream_stays_mounted_through_input_delivery_and_resync(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = minipi_domain::SessionId::new("anchor");
    let (panel, resource) = root.read_with(cx, |root, _| {
        let sessions = &root.selected.as_ref().unwrap().sessions;
        (
            sessions.panel(&id).unwrap(),
            sessions.read().resource(&id).unwrap(),
        )
    });
    let assert_mounted = |cx: &mut gpui_kit::VisualTestContext| {
        cx.run_until_parked();
        poll_app(&root, cx);
        assert!(panel.read_with(cx, |p, _| p.is_active()));
        resource.read_with(cx, |r, _| assert!(r.mounts_conversation()));
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("session-conversation").visible());
        });
    };
    assert_mounted(cx);
    cx.update(|window, cx| panel.read(cx).composer_focus_handle(cx).focus(window, cx));
    cx.simulate_input("keep streaming after input");
    assert_mounted(cx);
    cx.simulate_keystrokes("enter");
    let request = backend.next();
    let Command::PromptWithImages { session, text, .. } = &request.payload else {
        panic!("expected composer prompt, got {:?}", request.payload);
    };
    assert_eq!(session.session, id);
    assert_eq!(text, "keep streaming after input\n");
    assert_mounted(cx);
    let receipt = minipi_api::commands::DeliveryReceipt {
        lease: minipi_api::identity::RuntimeLease {
            service: backend.service.clone(),
            session: session.clone(),
            generation: 1,
        },
        request: request.completion.id().clone(),
        prompt_version: None,
    };
    request
        .completion
        .complete(Ok(CommandResult::Delivered(receipt)))
        .unwrap();
    assert_mounted(cx);
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    Arc::make_mut(&mut snapshot.sessions[0]).runtime = minipi_domain::RuntimeState::Running;
    Arc::make_mut(&mut snapshot.sessions[0]).generation = Some(1);
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
    assert_mounted(cx);
    resource.read_with(cx, |r, _| {
        assert_eq!(r.runtime_generation(), Some(1));
        assert_eq!(
            r.summary().runtime_state,
            minipi_domain::RuntimeState::Running
        );
    });
}

#[gpui_kit::test]
fn opening_split_stream_preserves_running_peer_and_live_updates(cx: &mut TestAppContext) {
    use gpui_kit::component::dock::{DockArea, DockPlacement, InsertTarget};
    use minipi_domain::session::{
        conversation::TimelineItem,
        message::{ContentBlock, MessageRole, NormalizedMessage},
    };

    let backend = ClosingBackend::new(true);
    let a = minipi_domain::SessionId::new("anchor");
    let b = minipi_domain::SessionId::new("B");
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let mut second = snapshot.sessions[0].clone();
    Arc::make_mut(&mut second).key.session = b.clone();
    Arc::make_mut(&mut second).summary = summary("B");
    Arc::make_mut(&mut second).runtime = minipi_domain::RuntimeState::Idle;
    snapshot.sessions.push(second);
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let right = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.sessions
            .open_retained(summary("B"), None, window, cx)
            .unwrap();
        f.open_session(&b, None, window, cx).unwrap();
        let area = f.dock.mount().downcast::<DockArea>().ok().unwrap();
        let panel_id = |id| {
            let key = minipi_ui_sessions::session_key(f.dock.registry().scope(), id).unwrap();
            f.dock.registry().get(&key).unwrap().panel_id(cx)
        };
        let aid = panel_id(&a);
        let bid = panel_id(&b);
        let left = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(aid)
            .unwrap();
        area.update(cx, |area, cx| {
            area.move_panel(
                bid,
                InsertTarget::Split {
                    node: left,
                    placement: gpui_kit::base::Placement::Right,
                    size: None,
                },
                window,
                cx,
            );
        });
        let tree = area.read(cx).layout(DockPlacement::Center).unwrap();
        let right = tree.find_panel_node(bid).unwrap();
        assert_ne!(tree.find_panel_node(aid).unwrap(), right);
        right
    });
    cx.run_until_parked();
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_session(&a, None, window, cx)
            .unwrap();
    });
    cx.run_until_parked();
    poll_app(&root, cx);
    let panels = root.read_with(cx, |root, _| {
        let sessions = &root.selected.as_ref().unwrap().sessions;
        [a.clone(), b.clone()].map(|id| {
            let panel = sessions.panel(&id).unwrap();
            let resource = sessions.read().resource(&id).unwrap();
            (id, panel, resource)
        })
    });
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_session(&b, Some(right), window, cx)
            .unwrap();
    });
    cx.run_until_parked();
    poll_app(&root, cx);
    for (id, panel, resource) in &panels {
        assert!(panel.read_with(cx, |panel, _| panel.is_active()));
        resource.read_with(cx, |r, _| {
            assert!(r.is_active(), "visible stream {id:?} must stay active");
            assert!(r.mounts_conversation());
        });
        backend
            .hub
            .publish(|state| {
                let session = state
                    .sessions
                    .iter_mut()
                    .find(|s| s.key.session == *id)
                    .unwrap();
                Arc::make_mut(session)
                    .conversation
                    .timeline
                    .push(TimelineItem::Message(NormalizedMessage::new(
                        MessageRole::Assistant,
                        vec![ContentBlock::Text("live update".into())],
                        Default::default(),
                    )));
                minipi_api::events::BackendEvent::SessionChanged(session.clone())
            })
            .unwrap();
    }
    poll_app(&root, cx);
    for (id, panel, resource) in &panels {
        resource.read_with(cx, |r, _| {
            assert!(r.mounts_conversation());
            assert!(r.conversation().unwrap().timeline.iter().any(|item| {
                matches!(item, TimelineItem::Message(message) if message.plain_text() == "live update")
            }));
            if *id == a {
                assert_eq!(r.summary().runtime_state, minipi_domain::RuntimeState::Running);
            }
        });
        root.read_with(cx, |root, _| {
            let sessions = &root.selected.as_ref().unwrap().sessions;
            assert_eq!(sessions.panel(id).unwrap().entity_id(), panel.entity_id());
            assert_eq!(sessions.read().focused(), Some(&b));
        });
    }
}

#[gpui_kit::test]
fn painted_idle_session_close_ignores_peer_and_metadata_loading(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let backend = ClosingBackend::new(true);
    let id = minipi_domain::SessionId::new("idle");
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let mut idle = snapshot.sessions[0].clone();
    let value = Arc::make_mut(&mut idle);
    value.key.session = id.clone();
    value.summary = summary("idle");
    value.runtime = minipi_domain::RuntimeState::Idle;
    value.settings.catalog_loading = true;
    value.opening.as_mut().unwrap().history_loading = true;
    snapshot.sessions.push(idle);
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
    let (root, spy, cx) = mounted_app(cx, backend.clone(), None);
    root.update_in(cx, |root, window, cx| root.enable_native(window, cx));
    let panel = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.sessions
            .open_retained(summary("idle"), None, window, cx)
            .unwrap();
        f.open_session(&id, None, window, cx).unwrap();
        f.open_session(&minipi_domain::SessionId::new("anchor"), None, window, cx)
            .unwrap();
        f.sessions.panel(&id).unwrap()
    });
    poll_app(&root, cx);
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("session-close-confirm").is_none());
        assert!(window.try_find("window-close-confirm").is_none());
    });
    let token = backend.prepare();
    poll_app(&root, cx);
    let commit = backend.next();
    assert!(
        matches!(&commit.payload, Command::CommitSessionClose { token: original } if original == &token)
    );
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert!(f.sessions.panel(&id).is_none());
        assert!(!contains_slot(
            &f.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(id.clone()),
            cx
        ));
        let peer = minipi_domain::SessionId::new("anchor");
        assert!(f.sessions.panel(&peer).is_some());
        assert!(contains_slot(
            &f.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(peer.clone()),
            cx
        ));
        assert!(
            f.sessions
                .read()
                .resource(&peer)
                .unwrap()
                .read_with(cx, |r, _| r.has_active_work())
        );
    });
    root.read_with(cx, |root, cx| {
        let expected = root.selected.as_ref().unwrap().dock.capture(cx);
        let spy = spy.lock().unwrap();
        let capture = spy
            .workspace_captures
            .last()
            .expect("accepted painted close schedules persistence");
        assert_eq!(capture.layout.dock, expected);
        assert_eq!(capture.layout.workspace, backend.workspace.workspace);
    });
    assert!(backend.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn painted_session_close_keeps_exact_intent_through_cancel_refuse_pending_and_accept(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestWindowExt as _;
    let backend = ClosingBackend::new(true);
    let (root, spy, cx) = mounted_app(cx, backend.clone(), None);
    root.update_in(cx, |root, window, cx| root.enable_native(window, cx));
    let id = minipi_domain::SessionId::new("anchor");
    let (panel, resource) = root.read_with(cx, |root, _| {
        let sessions = &root.selected.as_ref().unwrap().sessions;
        (
            sessions.panel(&id).unwrap(),
            sessions.read().resource(&id).unwrap().clone(),
        )
    });
    root.update(cx, |root, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .sessions
            .set_draft(
                &id,
                minipi_domain::session::DraftMode::Prompt,
                " exact\n draft\t".into(),
                cx,
            )
            .unwrap()
    });
    let held_sessions = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let observation_lease = held_sessions.read();
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        let features = root.selected.as_ref().unwrap();
        assert_eq!(
            features.close_requests.lock().unwrap().len(),
            1,
            "Busy keeps the original captured host request queued"
        );
        assert!(features.session_closes.is_empty());
    });
    assert!(backend.pending.lock().unwrap().is_empty());
    drop(observation_lease);
    poll_app(&root, cx);
    assert_eq!(backend.pending.lock().unwrap().len(), 1);
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    assert_eq!(
        backend.pending.lock().unwrap().len(),
        1,
        "repeated painted close cannot duplicate acquisition"
    );
    let original = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().session_closes[0]
            .intent
            .clone()
    });
    cx.update(|window, cx| {
        assert!(window.try_find("session-close-cancel").is_some());
        window.click("session-close-cancel", cx);
    });
    let token = backend.prepare();
    poll_app(&root, cx);
    let cancel = backend.next();
    assert!(
        matches!(cancel.payload, Command::CancelSessionClose { token: ref original } if original == &token)
    );
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(features.session_closes.is_empty());
        assert!(!features.sessions.read().backend_close_completed(&original));
        assert_eq!(
            features.sessions.panel(&id).unwrap().entity_id(),
            panel.entity_id()
        );
        assert_eq!(
            features.sessions.read().resource(&id).unwrap().entity_id(),
            resource.entity_id()
        );
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            " exact\n draft\t"
        );
    });
    assert!(
        spy.lock().unwrap().workspace_captures.is_empty(),
        "cancelled close must not schedule persistence"
    );
    // A producer refusal keeps the same retained resource and permits another
    // explicit user attempt after its original cancellation settles.
    cx.update(|window, cx| click_tab_close(window, panel.entity_id(), cx));
    poll_app(&root, cx);
    backend
        .next()
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::Rejected,
            "original refusal",
        )))
        .unwrap();
    poll_app(&root, cx);
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .panel(&id)
                .is_some()
        )
    });
    cx.update(|window, cx| click_tab_close(window, panel.entity_id(), cx));
    poll_app(&root, cx);
    let token = backend.prepare();
    poll_app(&root, cx);
    root.update(cx, |root, cx| {
        root.decide_session_close(&original, true, cx)
    });
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "a stale callback captures the original intent and cannot commit a later close of the same SessionId"
    );
    cx.update(|window, cx| window.click("session-close-confirm", cx));
    poll_app(&root, cx);
    let commit = backend.next();
    assert!(
        matches!(commit.payload, Command::CommitSessionClose { token: ref original } if original == &token)
    );
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert_eq!(
            features.sessions.panel(&id).unwrap().entity_id(),
            panel.entity_id()
        );
        assert!(features.session_closes.is_empty());
        assert!(
            !contains_slot(
                &features.dock,
                &minipi_domain::workspace::WorkspaceTabKey::session(id.clone()),
                cx
            ),
            "pending cleanup must not keep the confirmed tab mounted"
        );
    });
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 3 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(features.session_closes.is_empty());
        assert!(features.sessions.read().resource(&id).is_none());
        assert!(
            features
                .dock
                .registry()
                .get(
                    &minipi_ui_sessions::session_key(features.dock.registry().scope(), &id)
                        .unwrap()
                )
                .is_none()
        );
        assert!(!contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(id.clone()),
            cx
        ));
    });
}

fn terminal_runtime() -> Arc<TerminalFixture> {
    Arc::new(TerminalFixture {
        writes: Default::default(),
        term: Mutex::new(alacritty_terminal::Term::new(
            alacritty_terminal::term::Config::default(),
            &minipi_ui_terminal::runtime::TerminalSize::default(),
            super::startup_controls::Events,
        )),
        requests: Default::default(),
        starts: Default::default(),
        exited: Default::default(),
        reaped: Default::default(),
    })
}
fn mount_test_terminal(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    id: &minipi_domain::workspace::WorkspaceTerminalId,
    cx: &mut gpui_kit::VisualTestContext,
) {
    root.update_in(cx, |root, window, cx| {
        let area = root
            .selected
            .as_ref()
            .unwrap()
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        let target = current_target(&area, cx);
        root.mount_terminal(id.clone(), terminals::Placement::New(target), window, cx)
            .unwrap();
    });
    cx.run_until_parked();
    poll_app(root, cx);
}
fn without_terminal(state: &mut gpui_kit::component::dock::PanelState) {
    state.children.retain(|child| !matches!(&child.info, gpui_kit::component::dock::PanelInfo::Panel(value) if value.get("kind").and_then(|kind| kind.as_str()) == Some("terminal")));
    if let gpui_kit::component::dock::PanelInfo::Tabs { active_index } = &mut state.info {
        *active_index = (*active_index).min(state.children.len().saturating_sub(1));
    }
    for child in &mut state.children {
        without_terminal(child);
    }
}
#[gpui_kit::test]
fn painted_terminal_close_waits_for_cleanup_reuses_entity_and_rejects_stale_completion(
    cx: &mut TestAppContext,
) {
    painted_terminal_close_persistence(cx, false);
}

#[gpui_kit::test]
fn terminal_close_during_native_cleanup_does_not_schedule_mutated_layout(cx: &mut TestAppContext) {
    painted_terminal_close_persistence(cx, true);
}

fn painted_terminal_close_persistence(cx: &mut TestAppContext, native_cleanup: bool) {
    use std::sync::atomic::Ordering::SeqCst;
    let runtime = terminal_runtime();
    let backend = ClosingBackend::new(false);
    let (root, spy, cx) = mounted_app(cx, backend, Some(runtime.clone()));
    root.update_in(cx, |root, window, cx| root.enable_native(window, cx));
    let id = minipi_domain::workspace::WorkspaceTerminalId::parse("real-terminal").unwrap();
    mount_test_terminal(&root, &id, cx);
    let panel = root.read_with(cx, |root, _| {
        root.terminals
            .get(root.terminal_active.as_ref().unwrap(), &id)
            .unwrap()
            .clone()
    });
    mount_test_terminal(&root, &id, cx);
    assert_eq!(spy.lock().unwrap().terminal_calls, 1);
    assert_eq!(runtime.starts.load(SeqCst), 1);
    assert_eq!(
        root.read_with(cx, |root, _| root
            .terminals
            .get(root.terminal_active.as_ref().unwrap(), &id)
            .unwrap()
            .entity_id()),
        panel.entity_id()
    );
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    root.update_in(cx, |root, window, cx| {
        let area = root
            .selected
            .as_ref()
            .unwrap()
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        let target = current_target(&area, cx);
        assert!(
            root.mount_terminal(id.clone(), terminals::Placement::New(target), window, cx)
                .is_err(),
            "a queued close refuses duplicate opening"
        );
        assert_eq!(
            runtime.requests.load(SeqCst),
            0,
            "failed duplicate open cannot start shutdown before original close dispatch"
        );
    });
    poll_app(&root, cx);
    let (old_request, registration) = root.read_with(cx, |root, cx| {
        assert_eq!(root.terminal_closes.len(), 1);
        let close = &root.terminal_closes[0];
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .dock
                .is_mounted(&close.registration, cx)
        );
        (
            close.request.as_ref().unwrap().clone(),
            close.registration.clone(),
        )
    });
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    assert_eq!(runtime.requests.load(SeqCst), 1);
    root.read_with(cx, |root, _| assert_eq!(root.terminal_closes.len(), 1));
    assert!(spy.lock().unwrap().workspace_captures.is_empty());
    root.update(cx, |root, _| root.closing = native_cleanup);
    runtime.reaped.store(true, SeqCst);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let spy = spy.lock().unwrap();
        if native_cleanup {
            assert!(
                spy.workspace_captures.is_empty(),
                "native cleanup preserves the retained restart capture"
            );
        } else {
            assert_eq!(spy.workspace_captures.len(), 1);
            assert_eq!(
                spy.workspace_captures[0].layout.dock,
                root.selected.as_ref().unwrap().dock.capture(cx)
            );
        }
    });
    root.update(cx, |root, _| root.closing = false);
    root.read_with(cx, |root, cx| {
        assert!(root.terminal_closes.is_empty());
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .dock
                .registry()
                .get(registration.key())
                .is_none()
        );
        assert!(!contains_slot(
            &root.selected.as_ref().unwrap().dock,
            &minipi_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
            cx
        ));
    });
    let replacement = terminal_runtime();
    spy.lock().unwrap().terminal = Some(replacement.clone());
    mount_test_terminal(&root, &id, cx);
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        assert!(!features.dock.resolve_close(
            &old_request,
            minipi_ui_framework::CloseResolution::Accepted,
            window,
            cx
        ));
        assert!(contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
            cx
        ));
        assert_ne!(
            root.terminals
                .get(root.terminal_active.as_ref().unwrap(), &id)
                .unwrap()
                .entity_id(),
            panel.entity_id()
        );
    });
    assert_eq!(replacement.requests.load(SeqCst), 0);
    // Layout removal cannot drop the admitted resource or its registration.
    let saved = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let saved = features.dock.capture(cx);
        let mut omitted = saved.clone();
        without_terminal(&mut omitted.center);
        let report = features
            .dock
            .restore(&omitted, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        saved
    });
    poll_app(&root, cx);
    assert_eq!(replacement.requests.load(SeqCst), 1);
    root.read_with(cx, |root, _| {
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .dock
                .registry()
                .get(registration.key())
                .is_some()
        )
    });
    // Reattaching the exact settling registration does not evade its original
    // cleanup. Once it settles, that same instance is removed and retired.
    root.update_in(cx, |root, window, cx| {
        let report = root
            .selected
            .as_mut()
            .unwrap()
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
    });
    replacement.reaped.store(true, SeqCst);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(features.dock.registry().get(registration.key()).is_none());
        assert!(!contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
            cx
        ));
        assert!(root.terminal_closes.is_empty());
    });
}

#[gpui_kit::test]
fn shell_exit_closes_its_terminal_tab_through_the_owner_close_request(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering::SeqCst;

    let runtime = terminal_runtime();
    let backend = ClosingBackend::new(false);
    let (root, spy, cx) = mounted_app(cx, backend, Some(runtime.clone()));
    let id = minipi_domain::workspace::WorkspaceTerminalId::parse("exited-terminal").unwrap();
    mount_test_terminal(&root, &id, cx);
    // A live shell keeps its tab across ordinary poll passes.
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(root.terminal_closes.is_empty());
        assert!(
            root.terminals
                .get(root.terminal_active.as_ref().unwrap(), &id)
                .is_some()
        );
    });
    runtime.exited.store(true, SeqCst);
    // The observed exit becomes the tab's ordinary close request; the panel is
    // retained until its physical cleanup completes.
    poll_app(&root, cx);
    assert_eq!(runtime.requests.load(SeqCst), 1);
    root.read_with(cx, |root, cx| {
        assert_eq!(root.terminal_closes.len(), 1);
        assert!(
            root.terminal_closes[0].request.is_some(),
            "exit close uses the same owner request as the tab control"
        );
        assert!(
            root.terminals
                .get(root.terminal_active.as_ref().unwrap(), &id)
                .is_none(),
            "the retiring registry owns the panel until cleanup ends"
        );
        assert!(
            contains_slot(
                &root.selected.as_ref().unwrap().dock,
                &minipi_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
                cx
            ),
            "a pending close keeps the tab mounted"
        );
    });
    poll_app(&root, cx);
    assert_eq!(
        runtime.requests.load(SeqCst),
        1,
        "a second poll pass must not request the same exit again"
    );
    runtime.reaped.store(true, SeqCst);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        assert!(root.terminal_closes.is_empty());
        let features = root.selected.as_ref().unwrap();
        assert!(
            features
                .dock
                .registry()
                .get(
                    &minipi_ui_terminal::terminal_key(features.dock.registry().scope(), &id)
                        .unwrap()
                )
                .is_none()
        );
        assert!(!contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
            cx
        ));
        assert_eq!(spy.lock().unwrap().terminal_calls, 1);
    });
}

#[gpui_kit::test]
fn retired_targets_are_inert_and_same_key_restore_requires_original_current_slot(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    let (root, spy, cx) = mounted_app(cx, backend, None);
    let late_id = minipi_domain::SessionId::new("correlated-late");
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let area = features
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        let target = current_target(&area, cx);
        let mut saved = features.dock.capture(cx);
        fn append(
            state: &mut gpui_kit::component::dock::PanelState,
            leaf: gpui_kit::component::dock::PanelState,
        ) -> bool {
            if matches!(
                state.info,
                gpui_kit::component::dock::PanelInfo::Tabs { .. }
            ) {
                state.children.push(leaf);
                return true;
            }
            state
                .children
                .iter_mut()
                .any(|child| append(child, leaf.clone()))
        }
        assert!(append(
            &mut saved.center,
            minipi_ui_framework::encode_panel_state(
                &minipi_domain::workspace::WorkspacePanelPayload::Session(late_id.clone())
            )
        ));
        let first = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(first.rejected.is_empty());
        assert!(first.admission_errors.is_empty());
        let original = features.restores.lock().unwrap().last().unwrap().clone();
        assert!(features.dock.is_restore_current(&original, cx));
        // Replacing the layout recreates the same saved logical key, but cannot
        // transfer authority from the original unavailable entity to its successor.
        let second = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(second.rejected.is_empty());
        assert!(second.admission_errors.is_empty());
        assert!(!features.dock.is_restore_current(&original, cx));
        assert!(!features.dock.has_target(target, cx));
        let stale = target;
        let before = features.dock.capture(cx);
        root.material_intent(
            &root.selected_scope.clone().unwrap(),
            MaterialIntent::NewSession { target: stale },
            window,
            cx,
        );
        root.material_intent(
            &root.selected_scope.clone().unwrap(),
            MaterialIntent::NewTerminal { target: stale },
            window,
            cx,
        );
        assert!(
            spy.lock().unwrap().inputs.is_empty(),
            "retired target cannot admit session metadata"
        );
        assert_eq!(
            spy.lock().unwrap().terminal_calls,
            0,
            "retired target cannot admit terminal work"
        );
        assert_eq!(
            format!("{before:?}"),
            format!("{:?}", root.selected.as_ref().unwrap().dock.capture(cx))
        );
        root.pending_eligible.push((
            root.selected_scope.clone().unwrap(),
            vec![SessionCapture {
                id: late_id.clone(),
                summary: summary(&late_id.0),
                prompt: "restored once".into(),
                displayed: None,
            }],
        ));
        root.drain_eligible(window, cx);
        let features = root.selected.as_mut().unwrap();
        assert!(features.sessions.panel(&late_id).is_some());
        let registration = features
            .registrations
            .get(
                &minipi_ui_sessions::session_key(features.dock.registry().scope(), &late_id)
                    .unwrap(),
            )
            .unwrap()
            .clone();
        assert!(
            features
                .dock
                .complete_restore(&original, registration, window, cx)
                .is_err(),
            "stale original request cannot adopt its same-key replacement"
        );
        assert_eq!(
            features
                .sessions
                .read()
                .resource(&late_id)
                .unwrap()
                .read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "restored once"
        );
        assert!(features.restores.lock().unwrap().is_empty());
    });
}

#[gpui_kit::test]
fn saved_terminal_adopts_original_request_without_moving_active_tab_or_focus(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::Ordering::SeqCst;

    use gpui_kit::Focusable as _;
    let runtime = terminal_runtime();
    let (root, spy, cx) = mounted_app(cx, ClosingBackend::new(false), Some(runtime.clone()));
    let id = minipi_domain::workspace::WorkspaceTerminalId::parse("restored-terminal").unwrap();
    let (request, expected, focus) = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let anchor = features
            .sessions
            .panel(&minipi_domain::SessionId::new("anchor"))
            .unwrap();
        let focus = anchor.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        let mut saved = features.dock.capture(cx);
        let leaf = minipi_ui_framework::encode_panel_state(
            &minipi_domain::workspace::WorkspacePanelPayload::Terminal(id.clone()),
        );
        fn append(
            state: &mut gpui_kit::component::dock::PanelState,
            leaf: gpui_kit::component::dock::PanelState,
        ) -> bool {
            if matches!(
                state.info,
                gpui_kit::component::dock::PanelInfo::Tabs { .. }
            ) {
                state.children.push(leaf);
                return true;
            }
            state
                .children
                .iter_mut()
                .any(|child| append(child, leaf.clone()))
        }
        assert!(append(&mut saved.center, leaf.clone()));
        let report = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        let request = features
            .restores
            .lock()
            .unwrap()
            .iter()
            .find(|request| request.key().kind().as_str() == "terminal")
            .unwrap()
            .clone();
        assert_eq!(
            request.saved_leaf(),
            &leaf,
            "original legacy payload is retained unchanged"
        );
        let expected = features.dock.capture(cx);
        root.restore_terminals(window, cx);
        (request, expected, focus)
    });
    cx.run_until_parked();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(!features.dock.is_restore_current(&request, cx));
        assert_eq!(format!("{:?}", features.dock.capture(cx)), format!("{expected:?}"),
            "complete_restore fills the original current slot without changing active indexes or leaf bytes");
        let panel = root.terminals.get(root.terminal_active.as_ref().unwrap(), &id).unwrap();
        let key = minipi_ui_terminal::terminal_key(features.dock.registry().scope(), &id).unwrap();
        assert_eq!(features.dock.registry().get(&key).unwrap().view().entity_id(), panel.entity_id());
        assert_eq!(root.startup.as_ref().unwrap().resources().unwrap().terminals.len(), 1);
    });
    cx.update(|window, _| {
        assert!(
            focus.is_focused(window),
            "restoring a saved background terminal preserves actual Session focus"
        )
    });
    assert_eq!(spy.lock().unwrap().terminal_calls, 1);
    assert_eq!(runtime.starts.load(SeqCst), 1);
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let panel = root
            .terminals
            .get(root.terminal_active.as_ref().unwrap(), &id)
            .unwrap();
        let duplicate = minipi_ui_terminal::terminal_registration(
            request.key().scope(),
            &id,
            panel.clone(),
            "Close".into(),
        )
        .unwrap();
        assert!(
            features
                .dock
                .complete_restore(&request, duplicate, window, cx)
                .is_err(),
            "a completed original restore cannot be replayed"
        );
    });
    runtime.reaped.store(true, SeqCst);
}

struct PendingSessionCommit {
    command: minipi_api::requests::AdmittedRequest<Command, CommandResult>,
    intent: minipi_ui_sessions::CloseIntentKey,
    host_request: minipi_ui_framework::CloseRequest,
    registration: minipi_ui_framework::PanelRegistration,
}

#[gpui_kit::test]
fn confirmed_session_tab_closes_before_cleanup_and_stays_closed_after_timeout(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let pending = pending_session_commit(&root, &backend, cx);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(!features.dock.is_mounted(&pending.registration, cx));
        assert!(!features.dock.is_retained(&pending.registration));
        assert!(features.session_closes.is_empty());
        assert!(
            !features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
        assert!(
            features
                .sessions
                .read()
                .resource(&minipi_domain::SessionId::new("anchor"))
                .is_some()
        );
    });
    pending
        .command
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::DeadlineExceeded,
            "exact stop deadline exceeded",
        )))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(!features.dock.is_mounted(&pending.registration, cx));
        assert!(!contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(minipi_domain::SessionId::new(
                "anchor"
            )),
            cx
        ));
        assert!(features.session_closes.is_empty());
        assert!(
            !features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
    });
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "cleanup failure must not replay the commit"
    );
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let id = minipi_domain::SessionId::new("anchor");
        assert!(features.background_closes.contains_key(&id));
        assert!(features.open_session(&id, None, window, cx).is_err());
    });
}

#[gpui_kit::test]
fn idle_session_tab_closes_while_original_preparation_is_still_pending(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = minipi_domain::SessionId::new("anchor");
    let panel = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.panel(&id).unwrap()
    });
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(!contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(id.clone()),
            cx
        ));
        assert!(features.session_closes.is_empty());
        assert!(features.sessions.read().resource(&id).is_some());
    });
    // Workspace transitions must keep driving already dismissed cleanup.
    root.update(cx, |root, _| root.switching = true);
    let token = backend.prepare();
    poll_app(&root, cx);
    let commit = backend.next();
    assert!(
        matches!(commit.payload, Command::CommitSessionClose { token: original } if original == token)
    );
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 3 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .resource(&id)
                .is_none()
        )
    });
    root.update(cx, |root, _| root.switching = false);
}

/// Enter the production painted Close/Confirm path and hold the original
/// service receipt. Tests below vary placement only after commit admission.
fn pending_session_commit(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    backend: &ClosingBackend,
    cx: &mut gpui_kit::VisualTestContext,
) -> PendingSessionCommit {
    let id = minipi_domain::SessionId::new("anchor");
    let panel = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.panel(&id).unwrap()
    });
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(root, cx);
    let token = backend.prepare();
    poll_app(root, cx);
    cx.update(|window, cx| window.click("session-close-confirm", cx));
    // Capture the original registration before the next hosting pass dismisses
    // it. The tests can then race layout changes with local UI retirement.
    let command = backend.next();
    assert!(
        matches!(&command.payload, Command::CommitSessionClose { token: original } if original == &token)
    );
    let (intent, host_request, registration) = root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert_eq!(features.session_closes.len(), 1);
        let close = &features.session_closes[0];
        assert!(!close.decision);
        assert!(
            !features
                .sessions
                .read()
                .backend_close_completed(&close.intent)
        );
        assert!(features.dock.is_close_current(&close.request, cx));
        assert!(features.dock.is_mounted(&close.registration, cx));
        (
            close.intent.clone(),
            close.request.clone(),
            close.registration.clone(),
        )
    });
    PendingSessionCommit {
        command,
        intent,
        host_request,
        registration,
    }
}

fn omit_session(state: &mut gpui_kit::component::dock::PanelState, id: &minipi_domain::SessionId) {
    state.children.retain(|child| {
        let gpui_kit::component::dock::PanelInfo::Panel(value) = &child.info else {
            return true;
        };
        !matches!(minipi_domain::workspace::decode_panel_payload(value),
            Ok(minipi_domain::workspace::DecodedPanelPayload::Known(
                minipi_domain::workspace::WorkspacePanelPayload::Session(actual))) if &actual == id)
    });
    if let gpui_kit::component::dock::PanelInfo::Tabs { active_index } = &mut state.info {
        *active_index = (*active_index).min(state.children.len().saturating_sub(1));
    }
    for child in &mut state.children {
        omit_session(child, id);
    }
}

fn omit_committing_session(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    pending: &PendingSessionCommit,
    cx: &mut gpui_kit::VisualTestContext,
) -> gpui_kit::component::dock::DockAreaState {
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let saved = features.dock.capture(cx);
        let mut omitted = saved.clone();
        omit_session(
            &mut omitted.center,
            &minipi_domain::SessionId::new("anchor"),
        );
        let report = features
            .dock
            .restore(&omitted, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert!(
            !features.dock.is_close_current(&pending.host_request, cx),
            "omitting the page prunes its original HostCloseRequest"
        );
        assert!(!features.dock.is_mounted(&pending.registration, cx));
        assert!(features.dock.is_retained(&pending.registration));
        assert!(
            features
                .sessions
                .read()
                .resource(&minipi_domain::SessionId::new("anchor"))
                .is_some()
        );
        saved
    })
}

fn assert_committed_session_retired(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    registration: &minipi_ui_framework::PanelRegistration,
    cx: &mut gpui_kit::VisualTestContext,
) {
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let id = minipi_domain::SessionId::new("anchor");
        assert!(features.sessions.read().resource(&id).is_none());
        assert!(features.sessions.panel(&id).is_none());
        assert!(!features.dock.is_mounted(registration, cx));
        assert!(!features.dock.is_retained(registration));
        assert!(features.dock.registry().get(registration.key()).is_none());
        assert!(!contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(id),
            cx
        ));
        assert!(!features.registrations.contains_key(registration.key()));
        assert!(features.session_closes.is_empty());
        assert!(features.close_requests.lock().unwrap().is_empty());
    });
}

#[gpui_kit::test]
fn session_commit_settlement_retires_exact_registration_after_omit_and_remount(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let pending = pending_session_commit(&root, &backend, cx);
    let saved = omit_committing_session(&root, &pending, cx);
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let report = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert!(
            !features
                .open_session(&minipi_domain::SessionId::new("anchor"), None, window, cx)
                .unwrap(),
            "opening after restore reuses the exact original registration"
        );
        assert!(
            features
                .registrations
                .get(pending.registration.key())
                .unwrap()
                .same_instance(&pending.registration)
        );
        assert!(features.dock.is_mounted(&pending.registration, cx));
        assert!(!features.dock.is_close_current(&pending.host_request, cx));
        assert!(
            !features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
    });
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 4 }))
        .unwrap();
    poll_app(&root, cx);
    assert_committed_session_retired(&root, &pending.registration, cx);
}

#[gpui_kit::test]
fn session_commit_settlement_preserves_different_registration_with_same_key(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let pending = pending_session_commit(&root, &backend, cx);
    let original_resource = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .sessions
            .read()
            .resource(&minipi_domain::SessionId::new("anchor"))
            .unwrap()
            .entity_id()
    });
    omit_committing_session(&root, &pending, cx);
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 5 }))
        .unwrap();
    // Settle through the real Session owner before retiring its detached view.
    // Install an actual new resource/panel before App sees the old completion;
    // the old SessionClose must not target this same-key replacement.
    let (replacement, panel, resource) = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        features.sessions.try_drain(cx).unwrap();
        assert!(
            features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
        assert!(
            features
                .sessions
                .read()
                .resource(&minipi_domain::SessionId::new("anchor"))
                .is_none()
        );
        assert!(features.dock.retire_detached(&pending.registration, cx));
        assert_eq!(
            features
                .sessions
                .open_retained(summary("anchor"), None, window, cx)
                .unwrap(),
            minipi_ui_sessions::OpenResult::Opened
        );
        let id = minipi_domain::SessionId::new("anchor");
        features
            .sessions
            .set_draft(
                &id,
                minipi_domain::session::DraftMode::Prompt,
                "replacement survives".into(),
                cx,
            )
            .unwrap();
        let panel = features.sessions.panel(&id).unwrap();
        let resource = features.sessions.read().resource(&id).unwrap().clone();
        assert_ne!(resource.entity_id(), original_resource);
        let replacement = minipi_ui_sessions::session_registration(
            pending.registration.key().scope(),
            &id,
            panel.clone(),
            "Close".into(),
        )
        .unwrap();
        assert_eq!(replacement.key(), pending.registration.key());
        assert!(!replacement.same_instance(&pending.registration));
        assert!(features.dock.open(replacement.clone(), window, cx).unwrap());
        features
            .registrations
            .insert(replacement.key().clone(), replacement.clone());
        (replacement, panel, resource)
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let id = minipi_domain::SessionId::new("anchor");
        assert!(
            features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
        assert_eq!(
            features.sessions.read().resource(&id).unwrap().entity_id(),
            resource.entity_id()
        );
        assert_eq!(
            features.sessions.panel(&id).unwrap().entity_id(),
            panel.entity_id()
        );
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "replacement survives"
        );
        assert!(features.dock.is_mounted(&replacement, cx));
        assert!(features.dock.is_retained(&replacement));
        assert!(!features.dock.is_retained(&pending.registration));
        assert_eq!(
            features
                .dock
                .registry()
                .get(replacement.key())
                .unwrap()
                .view()
                .entity_id(),
            panel.entity_id()
        );
        assert!(contains_slot(
            &features.dock,
            &minipi_domain::workspace::WorkspaceTabKey::session(id),
            cx
        ));
        assert!(
            features
                .registrations
                .get(replacement.key())
                .unwrap()
                .same_instance(&replacement)
        );
        assert!(features.session_closes.is_empty());
        assert!(features.close_requests.lock().unwrap().is_empty());
    });
}

#[gpui_kit::test]
fn session_commit_settlement_keeps_tracking_until_exact_host_removal_succeeds(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let pending = pending_session_commit(&root, &backend, cx);
    omit_committing_session(&root, &pending, cx);
    let fence = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        assert!(
            features
                .open_session(&minipi_domain::SessionId::new("anchor"), None, window, cx)
                .unwrap()
        );
        features
            .dock
            .request_close(&pending.registration, cx)
            .unwrap()
    });
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 6 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(
            features
                .sessions
                .read()
                .resource(&minipi_domain::SessionId::new("anchor"))
                .is_none()
        );
        assert!(features.dock.is_mounted(&pending.registration, cx));
        assert!(features.dock.is_retained(&pending.registration));
        assert!(
            features
                .registrations
                .get(pending.registration.key())
                .unwrap()
                .same_instance(&pending.registration)
        );
        assert_eq!(
            features.session_closes.len(),
            1,
            "failed exact host removal cannot discard the original owner's completion record"
        );
        assert_eq!(features.session_closes[0].intent, pending.intent);
        assert!(features.session_closes[0].completed);
    });
    root.update_in(cx, |root, window, cx| {
        assert!(root.selected.as_mut().unwrap().dock.resolve_close(
            &fence,
            minipi_ui_framework::CloseResolution::Cancelled,
            window,
            cx
        ));
    });
    poll_app(&root, cx);
    assert_committed_session_retired(&root, &pending.registration, cx);
}

#[gpui_kit::test]
fn production_subagents_views_reuse_original_registration_and_restore_exact_owner(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = minipi_domain::SessionId::new("anchor");
    let (overview, child, saved) = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        features.open_subagents(&id, window, cx).unwrap();
        let identity = minipi_domain::session::subagents::observation::ObservationIdentity {
            owner_session_uuid: id.0.clone(),
            provider_id: "provider:a".into(),
            run_id: "run:b".into(),
            node_id: "child".into(),
        };
        features.open_agent(&id, &identity, window, cx).unwrap();
        let overview_key =
            minipi_ui_subagents::host::subagents_key(features.dock.registry().scope(), &id)
                .unwrap();
        let agent_key =
            minipi_ui_subagents::host::agent_key(features.dock.registry().scope(), &id, &identity)
                .unwrap();
        let overview = features.registrations[&overview_key].clone();
        let child = features.registrations[&agent_key].clone();
        let saved = features.dock.capture(cx);
        for registration in [&overview, &child] {
            let request = features.dock.request_close(registration, cx).unwrap();
            features.close_requests.lock().unwrap().push(request);
        }
        (overview, child, saved)
    });
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        assert!(features.sessions.read().is_open(&id));
        assert!(!features.dock.is_mounted(&overview, cx));
        assert!(!features.dock.is_mounted(&child, cx));
        // A different current selection cannot replace either saved owner or exact child.
        features
            .sessions
            .open_retained(summary("other"), None, window, cx)
            .unwrap();
        features
            .sessions
            .focus(&minipi_domain::SessionId::new("other"), cx);
        let report = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        for original in [&overview, &child] {
            let retained = &features.registrations[original.key()];
            assert!(original.same_instance(retained));
            assert!(features.dock.is_mounted(retained, cx));
        }
        assert!(features.sessions.read().is_open(&id));
        assert!(features.session_closes.is_empty());
    });
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "view removal/restoration must not prepare, cancel or commit a Session close"
    );
}

#[gpui_kit::test]
fn production_agent_keys_keep_provider_run_node_and_reject_foreign_owner(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let id = minipi_domain::SessionId::new("anchor");
        let scope = features.dock.registry().scope();
        let mut registrations = Vec::new();
        for (provider, run, node) in [
            ("a:b", "c", "node"),
            ("a", "b:c", "node"),
            ("a", "b:c", "other"),
        ] {
            let identity = minipi_domain::session::subagents::observation::ObservationIdentity {
                owner_session_uuid: id.0.clone(),
                provider_id: provider.into(),
                run_id: run.into(),
                node_id: node.into(),
            };
            assert!(features.open_agent(&id, &identity, window, cx).unwrap());
            let key = minipi_ui_subagents::host::agent_key(scope, &id, &identity).unwrap();
            let original = features.registrations[&key].clone();
            assert!(
                !registrations
                    .iter()
                    .any(|other: &minipi_ui_framework::PanelRegistration| other.key()
                        == original.key())
            );
            assert!(!features.open_agent(&id, &identity, window, cx).unwrap());
            assert!(original.same_instance(&features.registrations[&key]));
            registrations.push(original);
        }
        let foreign = minipi_domain::session::subagents::observation::ObservationIdentity {
            owner_session_uuid: "other".into(),
            provider_id: "a".into(),
            run_id: "b:c".into(),
            node_id: "node".into(),
        };
        assert!(features.open_agent(&id, &foreign, window, cx).is_err());
        assert!(features.session_closes.is_empty());
    });
    assert!(backend.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn native_idle_preparation_waits_for_original_commit_and_can_withdraw(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = minipi_domain::SessionId::new("anchor");
    let (sessions, key, resource) = root.update(cx, |root, cx| {
        let sessions = root.selected.as_ref().unwrap().sessions.clone();
        let resource = sessions.read().resource(&id).unwrap();
        sessions
            .set_draft(
                &id,
                minipi_domain::session::DraftMode::Prompt,
                "native original draft".into(),
                cx,
            )
            .unwrap();
        assert!(
            sessions
                .prepare_native_close(
                    &id,
                    std::time::Instant::now(),
                    std::time::Instant::now() + std::time::Duration::from_secs(2),
                    cx
                )
                .is_some()
        );
        let key = sessions.read().backend_close_key(&id).unwrap();
        (sessions, key, resource)
    });
    let token = backend.prepare();
    poll_app(&root, cx);
    poll_app(&root, cx);
    assert!(
        matches!(sessions.read().backend_close_status(&key),Some(minipi_ui_sessions::CloseDecisionStatus::Prepared{token:ref original,..}) if original==&token)
    );
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "an idle native preflight must never auto-commit before capture"
    );
    root.update(cx, |_, cx| {
        assert!(sessions.withdraw_native_preparation(&id, cx))
    });
    let cancel = backend.next();
    assert!(
        matches!(cancel.payload,Command::CancelSessionClose{token:ref original} if original==&token)
    );
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    poll_app(&root, cx);
    assert!(sessions.read().is_open(&id));
    assert_eq!(
        sessions.read().resource(&id).unwrap().entity_id(),
        resource.entity_id()
    );
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().prompt, "native original draft")
    });
    assert!(backend.pending.lock().unwrap().is_empty());
}

// Review rework: these fixtures enter through the real captured WindowHost request.
impl ClientPreferencesWriter for Resources {
    fn schedule_preferences(&mut self, _: Preferences) -> Result<u64, String> {
        Ok(1)
    }
    fn schedule_fonts(
        &mut self,
        _: minipi_domain::settings::fonts::FontPreferences,
    ) -> Result<u64, String> {
        Ok(1)
    }
    fn schedule_syntax_theme(
        &mut self,
        _: minipi_domain::settings::syntax::SyntaxThemePatch,
    ) -> Result<u64, String> {
        Ok(1)
    }
    fn schedule_navigation(&mut self, _: Navigation) -> Result<u64, String> {
        Ok(1)
    }
}
impl ClientWriteEvents for Resources {
    fn drain_client_events(&mut self) -> Vec<ClientWriteEvent> {
        Vec::new()
    }
}
impl WorkspaceCaptureWriter for Resources {
    fn schedule_workspace_capture(&mut self, capture: WorkspaceCapture) -> Result<u64, String> {
        self.spy.lock().unwrap().workspace_captures.push(capture);
        Ok(1)
    }
}
impl NativeWindowResources for Resources {
    fn remove_navigation(
        &mut self,
        request: &NavigationRemoval,
        _: std::time::Instant,
    ) -> Result<(), crate::client::NavigationRemovalFailure> {
        self.spy.lock().unwrap().navigation_removals += 1;
        if let Some(effect_uncertain) = self.spy.lock().unwrap().navigation_removal_failure {
            return Err(crate::client::NavigationRemovalFailure {
                error: "injected removal failure".into(),
                effect_uncertain,
            });
        }
        self.workspaces
            .workspaces
            .retain(|w| !request.workspaces.iter().any(|r| r.id == w.id));
        self.workspaces
            .navigation
            .workspace_order
            .retain(|id| !request.workspaces.iter().any(|w| &w.id == id));
        Ok(())
    }
    fn hold_close_admission(&mut self, deadline: std::time::Instant) -> Result<(), String> {
        let mut spy = self.spy.lock().unwrap();
        spy.native_deadline = Some(deadline);
        if spy.fail_native_admission {
            Err("controlled precommit refusal".into())
        } else {
            Ok(())
        }
    }
    fn hold_close_admission_classified(
        &mut self,
        deadline: std::time::Instant,
    ) -> Result<(), crate::client::CloseFailure> {
        self.hold_close_admission(deadline).map_err(|detail| {
            crate::client::CloseFailure::new(
                ClosePhase::Admission,
                CloseFailureReason::Busy,
                detail,
            )
        })
    }
    fn retire_window_classified(
        self,
        executor: gpui_kit::BackgroundExecutor,
        deadline: std::time::Instant,
    ) -> std::sync::mpsc::Receiver<Result<(), crate::client::CloseFailure>> {
        let fail = self.spy.lock().unwrap().classified_retirement_failure;
        let original = self.retire_window(executor, deadline);
        let result = original.try_recv().unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(if fail {
            Err(crate::client::CloseFailure::new(
                ClosePhase::Writers,
                CloseFailureReason::FinalizationFailed,
                "PRIVATE_FINALIZATION_SENTINEL".into(),
            ))
        } else {
            result.map_err(|detail| {
                crate::client::CloseFailure::new(
                    ClosePhase::Retirement,
                    CloseFailureReason::Unknown,
                    detail,
                )
            })
        })
        .unwrap();
        receive
    }
    fn cancel_close_admission(&mut self) {
        self.spy.lock().unwrap().native_cancelled += 1;
    }
    fn retire_window(
        self,
        _: gpui_kit::BackgroundExecutor,
        deadline: std::time::Instant,
    ) -> std::sync::mpsc::Receiver<Result<(), String>> {
        let mut spy = self.spy.lock().unwrap();
        assert_eq!(spy.native_deadline, Some(deadline));
        spy.native_retired += 1;
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Ok(())).unwrap();
        receive
    }
}
type MountedNativeApp = (
    Entity<AppView<Resources, TerminalFixture>>,
    minipi_ui_framework::WindowHost,
    Arc<Mutex<Spy>>,
    gpui_kit::VisualTestContext,
);
fn mounted_native_app(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
) -> MountedNativeApp {
    mounted_native_app_with_files(cx, backend, terminal, None)
}
fn mounted_native_app_with_files(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    files: Option<Arc<dyn minipi_ui_files::client::FilePolicyFactory>>,
) -> MountedNativeApp {
    mounted_native_app_with_syntax(cx, backend, terminal, files, None)
}
fn mounted_native_app_with_syntax(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    files: Option<Arc<dyn minipi_ui_files::client::FilePolicyFactory>>,
    syntax_directory: Option<std::path::PathBuf>,
) -> MountedNativeApp {
    mounted_native_app_logged(cx, backend, terminal, files, syntax_directory, None)
}
fn mounted_native_app_logged(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    files: Option<Arc<dyn minipi_ui_files::client::FilePolicyFactory>>,
    syntax_directory: Option<std::path::PathBuf>,
    logger: Option<minipi_logging::Logger>,
) -> MountedNativeApp {
    mounted_native_app_composed(
        cx,
        backend,
        terminal,
        files,
        syntax_directory,
        logger,
        None,
        None,
    )
}
#[allow(clippy::too_many_arguments)]
fn mounted_native_app_composed(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    files: Option<Arc<dyn minipi_ui_files::client::FilePolicyFactory>>,
    syntax_directory: Option<std::path::PathBuf>,
    logger: Option<minipi_logging::Logger>,
    actual_backend: Option<BackendHandle>,
    diagnostic_writer: Option<Arc<Mutex<minipi_backend::persistence::ClientPreferenceCoordinator>>>,
) -> MountedNativeApp {
    use std::{cell::RefCell, rc::Rc};
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let initial_summary = actual_backend
        .as_ref()
        .and_then(|backend| backend.snapshot_subscribe(vec![], None).ok())
        .and_then(|snapshot| {
            snapshot
                .snapshot
                .sessions
                .first()
                .map(|session| session.summary.clone())
        });
    let spy = Arc::new(Mutex::new(Spy {
        initial_summary,
        backend: Some(actual_backend.unwrap_or_else(|| backend.clone())),
        diagnostic_writer,
        terminal,
        files,
        syntax_directory,
        ..Default::default()
    }));
    let resources = Resources {
        binding: Binding {
            key: backend.workspace.clone(),
        },
        spy: spy.clone(),
        restored: None,
        preferences: StartupPreferences {
            preferences: Preferences {
                appearance: Default::default(),
                theme_preset: Default::default(),
                locale_override: None,
            },
            fonts: Default::default(),
            syntax: Default::default(),
            diagnostic: None,
            metadata_changed: false,
        },
        workspaces: StartupWorkspaces {
            projects: vec![],
            workspaces: vec![],
            navigation: Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: Some(backend.workspace.workspace.clone()),
            },
        },
    };
    let captured = Rc::new(RefCell::new(
        None::<(
            minipi_ui_framework::WindowHost,
            gpui_kit::WeakEntity<AppView<Resources, TerminalFixture>>,
        )>,
    ));
    let sink = captured.clone();
    let (host, root) = cx.update(|cx| {
        crate::launch::open_app(
            cx,
            Rc::new(move |request, window, cx| {
                let state = sink.borrow();
                let (host, root) = state.as_ref().unwrap();
                root.update(cx, |root, cx| {
                    root.request_native_close(host.clone(), request, window, cx)
                })
                .unwrap();
            }),
            move |_, window, cx| {
                let pane = cx.new(|_| ButtonPane(None));
                let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
                let shell = cx.new(|cx| {
                    ShellView::new(
                        minipi_ui_shell::ShellSlots {
                            navigator: pane.clone().into(),
                            center: pane.into(),
                            workspace: None,
                        },
                        minipi_ui_shell::ShellLabels {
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
                let root = cx.new(|cx| {
                    AppView::<Resources, TerminalFixture>::new(
                        shell,
                        settings,
                        || minipi_domain::settings::locale::SupportedLocale::EnUs,
                        window,
                        cx,
                    )
                });
                root.update(cx, |root, cx| {
                    root.set_logger(logger.clone());
                    root.begin_startup(1, Startup(resources), window, cx)
                });
                root
            },
        )
        .unwrap()
    });
    *captured.borrow_mut() = Some((host.clone(), root.downgrade()));
    cx.run_until_parked();
    let mut visual = gpui_kit::VisualTestContext::from_window(host.window(), cx);
    visual.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1000.)));
    poll_app(&root, &mut visual);
    (root, host, spy, visual)
}
fn poll_native_root(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    root.update_in(cx, |root, window, cx| {
        root.poll_hosting(window, cx);
        if let Some(tick) = root.native_tick {
            tick(root, window, cx);
        }
    });
}
fn root_precommit_refusal(cx: &mut TestAppContext, active: bool) {
    let backend = ClosingBackend::new(active);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
    spy.lock().unwrap().fail_native_admission = true;
    let id = minipi_domain::SessionId::new("anchor");
    let sessions = root.read_with(&visual, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let original = sessions.read().resource(&id).unwrap();
    root.update(&mut visual, |_, cx| {
        sessions
            .set_draft(
                &id,
                minipi_domain::session::DraftMode::Prompt,
                "root original draft".into(),
                cx,
            )
            .unwrap()
    });
    assert!(!visual.simulate_close());
    assert!(host.is_closing());
    if active {
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.click("window-close-confirm", cx);
        });
    }
    poll_native_root(&root, &mut visual);
    assert!(!host.is_closing());
    assert!(!root.read_with(&visual, |root, _| root.closing));
    let token = backend.prepare();
    poll_native_root(&root, &mut visual);
    let cancel = backend.next();
    assert!(
        matches!(cancel.payload,Command::CancelSessionClose{token:ref actual} if actual==&token)
    );
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    poll_native_root(&root, &mut visual);
    assert_eq!(
        sessions.read().resource(&id).unwrap().entity_id(),
        original.entity_id()
    );
    original.read_with(&visual, |r, _| {
        assert_eq!(r.drafts().prompt, "root original draft")
    });
    assert_eq!(spy.lock().unwrap().native_retired, 0);
    assert_eq!(spy.lock().unwrap().native_cancelled, 1);
}
#[gpui_kit::test]
fn rework_root_idle_close_withdraws_original_preparation_without_borrow_panic(
    cx: &mut TestAppContext,
) {
    root_precommit_refusal(cx, false);
}
#[gpui_kit::test]
fn rework_root_active_confirm_withdraws_original_preparation_without_borrow_panic(
    cx: &mut TestAppContext,
) {
    root_precommit_refusal(cx, true);
}
#[gpui_kit::test]
fn rework_root_terminal_physically_settles_before_native_bundle_retirement(
    cx: &mut TestAppContext,
) {
    let runtime = terminal_runtime();
    let backend = ClosingBackend::new(false);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend, Some(runtime.clone()));
    mount_test_terminal(
        &root,
        &minipi_domain::workspace::WorkspaceTerminalId::new(),
        &mut visual,
    );
    // This root has no Session presentations; the terminal still has its admitted start guard.
    let retained = root.update(&mut visual, |root, _| root.selected.take());
    assert!(!visual.simulate_close());
    poll_native_root(&root, &mut visual);
    poll_native_root(&root, &mut visual);
    assert!(runtime.requests.load(std::sync::atomic::Ordering::SeqCst) > 0);
    assert_eq!(
        spy.lock().unwrap().native_retired,
        0,
        "Backend/writers must retain the original bundle while terminal cleanup is blocked"
    );
    assert!(host.is_closing());
    runtime
        .reaped
        .store(true, std::sync::atomic::Ordering::SeqCst);
    for _ in 0..100 {
        visual.run_until_parked();
        poll_native_root(&root, &mut visual);
        if spy.lock().unwrap().native_retired == 1 {
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(spy.lock().unwrap().native_retired, 1);
    drop(retained);
}

fn rework_identity(
    id: &minipi_domain::SessionId,
) -> minipi_domain::session::subagents::observation::ObservationIdentity {
    minipi_domain::session::subagents::observation::ObservationIdentity {
        owner_session_uuid: id.0.clone(),
        provider_id: "p".into(),
        run_id: "r".into(),
        node_id: "opaque".into(),
    }
}
fn rework_publish_tree(backend: &ClosingBackend, id: &str, label: &str) {
    use minipi_domain::session::subagents::{SubagentState, observation::*};
    let id = minipi_domain::SessionId::new(id);
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let mut session = snapshot
        .sessions
        .iter()
        .find(|s| s.key.session == id)
        .unwrap_or(&snapshot.sessions[0])
        .clone();
    let value = Arc::make_mut(&mut session);
    value.key.session = id.clone();
    value.summary = summary(&id.0);
    value.conversation.subagent_observation.snapshot = Some(ObservationSnapshot {
        inventory_mode: None,
        kind: OBSERVATION_KIND.into(),
        version: 1,
        owner_session_uuid: id.0.clone(),
        epoch: "captured".into(),
        revision: 1,
        coverage: ObservationCoverage {
            complete: true,
            modes: vec![],
            limitations: vec![],
        },
        roots: vec![ObservationNode {
            identity: rework_identity(&id),
            parent: None,
            kind: ObservationNodeKind::Agent,
            label: label.into(),
            state: SubagentState::Complete,
            mode: None,
            execution: None,
            detached: false,
            workflow_key: None,
            predecessor: None,
            context: None,
            runner: None,
            freshness: Some(ObservationFreshness::LastKnown),
            controls: None,
            started_at: None,
            updated_at: None,
            ended_at: None,
            activity: None,
            host_step: None,
            children: vec![],
        }],
        active_executions: 0,
        omitted: ObservationOmitted {
            roots: 0,
            nodes: 0,
            history: 0,
        },
        history_error: None,
    });
    value.conversation.subagent_observation.connected = false;
    snapshot.sessions.retain(|s| s.key.session != id);
    snapshot.sessions.push(session);
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
}
#[gpui_kit::test]
fn rework_subagents_same_id_new_resource_retires_old_observation_and_restores_new_tree(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    rework_publish_tree(&backend, "anchor", "Old child");
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = minipi_domain::SessionId::new("anchor");
    let identity = rework_identity(&id);
    let (old, saved) = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.open_subagents(&id, window, cx).unwrap();
        f.open_agent(&id, &identity, window, cx).unwrap();
        (f.subagents.overviews[&id].clone(), f.dock.capture(cx))
    });
    assert_eq!(
        old.read_with(cx, |s, _| s.agent_label(&identity)),
        Some("Old child".into())
    );
    let pending = pending_session_commit(&root, &backend, cx);
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 5 }))
        .unwrap();
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.sessions
            .open_retained(summary("anchor"), None, window, cx)
            .unwrap();
    });
    rework_publish_tree(&backend, "anchor", "New child");
    poll_app(&root, cx);
    let replacement = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.open_subagents(&id, window, cx).unwrap();
        let report = f.dock.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        f.subagents.overviews[&id].clone()
    });
    poll_app(&root, cx);
    poll_app(&root, cx);
    assert_ne!(old.entity_id(), replacement.entity_id());
    assert_eq!(
        replacement.read_with(cx, |s, _| s.agent_label(&identity)),
        Some("New child".into())
    );
    assert_eq!(
        old.read_with(cx, |s, _| s.agent_label(&identity)),
        Some("Old child".into()),
        "old controls/observations are never retargeted to a new owner"
    );
    let weak = old.downgrade();
    drop(old);
    assert!(
        weak.upgrade().is_some(),
        "retired original surface remains owned, rather than losing accepted-control state"
    );
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        let key = minipi_ui_subagents::host::agent_key(f.dock.registry().scope(), &id, &identity)
            .unwrap();
        assert!(f.dock.is_mounted(&f.registrations[&key], cx));
        assert_eq!(
            f.subagents.panels[&key].read(cx).agent_label(),
            Some("New child")
        );
    });
}
type ReworkBrowser<'a> = (
    Entity<AppView<Resources, TerminalFixture>>,
    Entity<minipi_ui_subagents::SubagentsBrowser>,
    Arc<ClosingBackend>,
    &'a mut gpui_kit::VisualTestContext,
);
fn rework_browser_with_b(cx: &mut TestAppContext) -> ReworkBrowser<'_> {
    let backend = ClosingBackend::new(false);
    rework_publish_tree(&backend, "anchor", "A child");
    rework_publish_tree(&backend, "B", "B child");
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let browser = root.update_in(cx, |root, window, cx| {
        let scope = root.selected_scope.clone().unwrap();
        root.pending_eligible.push((
            scope,
            vec![SessionCapture {
                id: minipi_domain::SessionId::new("B"),
                summary: summary("B"),
                prompt: "B original draft".into(),
                displayed: None,
            }],
        ));
        root.drain_eligible(window, cx);
        let f = root.selected.as_mut().unwrap();
        f.open_workspace_subagents(window, cx).unwrap();
        assert!(
            !f.subagents
                .overviews
                .contains_key(&minipi_domain::SessionId::new("B"))
        );
        f.subagents.browser.as_ref().unwrap().clone()
    });
    (root, browser, backend, cx)
}
#[gpui_kit::test]
fn rework_all_conversations_hydrates_unvisited_b_and_preserves_parent_focus(
    cx: &mut TestAppContext,
) {
    let (root, browser, _, cx) = rework_browser_with_b(cx);
    browser.update(cx, |browser, cx| browser.select_scope(None, cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    poll_app(&root, cx);
    cx.run_until_parked();
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.overviews[&minipi_domain::SessionId::new("B")]
                .read(cx)
                .agent_label(&rework_identity(&minipi_domain::SessionId::new("B"))),
            Some("B child".into())
        );
        assert_eq!(
            f.sessions.read().focused(),
            Some(&minipi_domain::SessionId::new("anchor"))
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("sa-conversation-anchor").visible());
        assert!(window.find("sa-conversation-B").visible());
    });
}
#[gpui_kit::test]
fn rework_delayed_all_hydration_busy_retry_does_not_restore_old_selection(cx: &mut TestAppContext) {
    let (root, browser, _, cx) = rework_browser_with_b(cx);
    let sessions = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let held = sessions.read();
    browser.update(cx, |browser, cx| browser.select_scope(None, cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(
            !root
                .selected
                .as_ref()
                .unwrap()
                .subagents
                .overviews
                .contains_key(&minipi_domain::SessionId::new("B"))
        )
    });
    browser.update(cx, |browser, cx| {
        browser.select_scope(Some(minipi_domain::SessionId::new("B")), cx)
    });
    drop(held);
    cx.run_until_parked();
    poll_app(&root, cx);
    poll_app(&root, cx);
    assert_eq!(
        browser.read_with(cx, |b, _| b.scope().cloned()),
        Some(minipi_domain::SessionId::new("B"))
    );
    root.read_with(cx, |root, _| {
        let f = root.selected.as_ref().unwrap();
        assert!(
            f.subagents
                .overviews
                .contains_key(&minipi_domain::SessionId::new("B"))
        );
        assert_eq!(
            f.sessions.read().focused(),
            Some(&minipi_domain::SessionId::new("anchor"))
        );
    });
}
#[gpui_kit::test]
fn rework_agent_real_open_event_keeps_label_and_updates_same_surface(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    rework_publish_tree(&backend, "anchor", "Readable worker");
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = minipi_domain::SessionId::new("anchor");
    let identity = rework_identity(&id);
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_subagents(&id, window, cx)
            .unwrap();
    });
    poll_app(&root, cx);
    cx.update(|window, cx| window.click("sa-node-[\"anchor\",\"p\",\"r\",\"opaque\"]", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("sa-open-agent").label(),
            Some("Open conversation")
        );
        window.click("sa-open-agent", cx);
    });
    poll_app(&root, cx);
    let (key, surface, registration) = root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        let key = minipi_ui_subagents::host::agent_key(f.dock.registry().scope(), &id, &identity)
            .unwrap();
        assert_eq!(
            f.subagents.panels[&key].read(cx).agent_label(),
            Some("Readable worker")
        );
        (
            key.clone(),
            f.subagents.children[&key].entity_id(),
            f.registrations[&key].clone(),
        )
    });
    let saved = root.read_with(cx, |root, cx| {
        root.selected.as_ref().unwrap().dock.capture(cx)
    });
    rework_publish_tree(&backend, "anchor", "Renamed worker");
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        let close = f
            .dock
            .request_close(&registration, cx)
            .expect("original child presentation close");
        assert!(f.dock.resolve_close(
            &close,
            minipi_ui_framework::CloseResolution::Accepted,
            window,
            cx
        ));
        let report = f.dock.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.admission_errors.is_empty());
        assert!(report.rejected.is_empty());
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.panels[&key].read(cx).agent_label(),
            Some("Renamed worker"),
            "restore resolves label from the exact original owner observation"
        );
        assert_eq!(f.subagents.children[&key].entity_id(), surface);
        assert!(f.registrations[&key].same_instance(&registration));
    });
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_subagents(&id, window, cx)
            .unwrap();
    });
    poll_app(&root, cx);
    cx.update(|window, cx| window.click("sa-node-[\"anchor\",\"p\",\"r\",\"opaque\"]", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("sa-open-agent").label(),
            Some("Open conversation")
        );
        window.click("sa-open-agent", cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.panels[&key].read(cx).agent_label(),
            Some("Renamed worker")
        );
        assert_eq!(f.subagents.children[&key].entity_id(), surface);
        assert!(f.registrations[&key].same_instance(&registration));
    });
}

fn retirement_composer_input(window: &gpui_kit::Window) -> gpui_kit::test::ElementSnapshot {
    gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .find(|snapshot| {
            snapshot
                .path()
                .contains(&gpui_kit::ElementId::from("agent-composer"))
                && snapshot.value().is_some()
        })
        .expect("real observed child composer input")
}

fn retirement_direct_close_fence(
    cx: &mut TestAppContext,
    resolution: minipi_ui_framework::CloseResolution,
) {
    let backend = ClosingBackend::new(true);
    rework_publish_tree(&backend, "anchor", "Old child");
    // A real observed live lease enables the original child's typed steering
    // path. Both generation and controls come from this service projection.
    let mut state = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let session = Arc::make_mut(&mut state.sessions[0]);
    session.generation = Some(41);
    session.conversation.subagent_observation.connected = true;
    let node = &mut session
        .conversation
        .subagent_observation
        .snapshot
        .as_mut()
        .unwrap()
        .roots[0];
    node.state = minipi_domain::session::subagents::SubagentState::Running;
    node.freshness =
        Some(minipi_domain::session::subagents::observation::ObservationFreshness::Live);
    node.controls =
        Some(minipi_domain::session::subagents::observation::ObservationControls { steer: true });
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            state.cursor = cursor.clone();
            state
        })
        .unwrap();

    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = minipi_domain::SessionId::new("anchor");
    let identity = rework_identity(&id);
    let (old, old_child, original, direct, resource) = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.sessions
            .set_draft(
                &id,
                minipi_domain::session::DraftMode::Prompt,
                "original parent draft".into(),
                cx,
            )
            .unwrap();
        f.open_subagents(&id, window, cx).unwrap();
        f.open_agent(&id, &identity, window, cx).unwrap();
        let key = minipi_ui_subagents::host::agent_key(f.dock.registry().scope(), &id, &identity)
            .unwrap();
        let original = f.registrations[&key].clone();
        // This is the public direct protocol. It never emits into App's queue.
        let direct = f
            .dock
            .request_close(&original, cx)
            .expect("original direct close");
        assert!(f.close_requests.lock().unwrap().is_empty());
        (
            f.subagents.overviews[&id].clone(),
            f.subagents.children[&key].clone(),
            original,
            direct,
            f.sessions.read().resource(&id).unwrap(),
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let input = retirement_composer_input(window);
        window.click(input.path().last().unwrap().clone(), cx);
        window.input("original accepted child draft", cx);
        window.click("agent-send", cx);
    });
    let sending = backend.next();
    let Command::SteerSubagentObservation {
        lease,
        request: control,
    } = sending.payload
    else {
        panic!("original child steering command")
    };
    assert_eq!(control.message, "original accepted child draft");
    sending
        .completion
        .complete(Ok(CommandResult::ChildSteeringDispatched {
            lease: lease.clone(),
            request: control.clone(),
        }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(matches!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .child_control_dispatch(&id, &control.request_id),
            Some(minipi_ui_sessions::InspectionDispatchState::Sent)
        ))
    });
    cx.update(|window, _| {
        assert_eq!(
            retirement_composer_input(window).value(),
            Some("original accepted child draft")
        )
    });
    let pending = pending_session_commit(&root, &backend, cx);
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Released {
            lease: lease.clone(),
        }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(
            !root.selected.as_ref().unwrap().sessions.read().is_open(&id),
            "original live resource really completed retirement"
        )
    });
    let mut released = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    Arc::make_mut(&mut released.sessions[0]).generation = None;
    Arc::make_mut(&mut released.sessions[0]).runtime = minipi_domain::RuntimeState::Idle;
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            released.cursor = cursor.clone();
            released
        })
        .unwrap();
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .sessions
            .open_retained(summary("anchor"), None, window, cx)
            .unwrap();
    });
    rework_publish_tree(&backend, "anchor", "New child");
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        assert!(
            f.dock.is_close_current(&direct, cx),
            "retirement must not steal the caller's original request"
        );
        assert!(f.dock.is_mounted(&original, cx));
        assert!(f.dock.is_retained(&original));
        assert!(
            f.registrations
                .get(original.key())
                .is_some_and(|r| r.same_instance(&original)),
            "blocked exact instance must still occupy App mapping"
        );
        assert!(
            f.open_agent(&id, &identity, window, cx).is_err(),
            "new incarnation cannot publish through a blocked exact old host instance"
        );
        assert!(f.registrations[original.key()].same_instance(&original));
        assert_eq!(
            f.subagents.children[original.key()].entity_id(),
            old_child.entity_id()
        );
        assert!(f.dock.resolve_close(&direct, resolution, window, cx));
    });
    // A normal poll must make progress after the direct caller settles its own
    // request; the next open must not require a workspace or application restart.
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        assert!(!f.dock.is_mounted(&original, cx));
        assert!(!f.dock.is_retained(&original));
        f.open_agent(&id, &identity, window, cx).unwrap();
        let replacement = f.registrations[original.key()].clone();
        assert!(!replacement.same_instance(&original));
        assert!(f.dock.is_retained(&replacement));
        assert!(
            f.dock.is_mounted(&replacement, cx),
            "App and Framework must agree on the exact new registration"
        );
        assert_ne!(
            f.subagents.children[original.key()].entity_id(),
            old_child.entity_id()
        );
        assert_eq!(
            f.subagents.panels[original.key()].read(cx).agent_label(),
            Some("New child")
        );
        assert!(
            !f.dock.resolve_close(
                &direct,
                minipi_ui_framework::CloseResolution::Accepted,
                window,
                cx
            ),
            "a late original receipt must not remove the new instance"
        );
        assert!(f.registrations[original.key()].same_instance(&replacement));
        assert!(f.dock.is_retained(&replacement));
        assert!(f.dock.is_mounted(&replacement, cx));
    });
    poll_app(&root, cx);
    assert_eq!(
        old.read_with(cx, |old, _| old.agent_label(&identity)),
        Some("Old child".into())
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "original parent draft"
    );
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert!(
            matches!(
                f.sessions
                    .read()
                    .child_control_dispatch(&id, &control.request_id),
                Some(minipi_ui_sessions::InspectionDispatchState::Sent)
            ),
            "original accepted steering correlation remains retained"
        );
        assert!(f.dock.is_mounted(&f.registrations[original.key()], cx));
        assert!(!f.registrations[original.key()].same_instance(&original));
    });
    cx.update(|window, _| {
        assert_eq!(
            retirement_composer_input(window).value(),
            Some(""),
            "new incarnation has its own empty child draft"
        )
    });
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "no new stop/release or steer-cancellation commands"
    );
    drop(original);
    drop(direct);
    let weak = old_child.downgrade();
    drop(old_child);
    let retained = weak
        .upgrade()
        .expect("the retired original accepted-control surface remains owned");
    let original_window = cx.update(|_, cx| {
        cx.open_window(Default::default(), |window, cx| {
            cx.new(|cx| gpui_kit::component::Root::new(retained.clone(), window, cx))
        })
        .unwrap()
    });
    cx.update_window(original_window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            retirement_composer_input(window).value(),
            Some("original accepted child draft")
        );
        window.click("agent-send", cx);
        assert_eq!(
            retirement_composer_input(window).value(),
            Some("original accepted child draft")
        );
    })
    .unwrap();
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "old original control cannot dispatch against the replacement resource"
    );
}
#[gpui_kit::test]
fn retirement_direct_pending_cancelled_retries_exact_owner(cx: &mut TestAppContext) {
    retirement_direct_close_fence(cx, minipi_ui_framework::CloseResolution::Cancelled);
}
#[gpui_kit::test]
fn retirement_direct_pending_accepted_keeps_new_instance_after_late_receipt(
    cx: &mut TestAppContext,
) {
    retirement_direct_close_fence(cx, minipi_ui_framework::CloseResolution::Accepted);
}

fn navigator_removal_case(cx: &mut TestAppContext, remove_project: bool, failure: Option<bool>) {
    use std::rc::Rc;

    use minipi_domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};
    use minipi_ui_workspace::navigation::{Navigator, ProjectRow, WorkspaceRow};
    let backend = ClosingBackend::new(false);
    let (root, _, spy, mut visual) = mounted_native_app(cx, backend, None);
    spy.lock().unwrap().navigation_removal_failure = failure;
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    root.update(&mut visual, |root, _| root.set_logger(Some(logger.clone())));
    let other = WorkspaceId::parse("other").unwrap();
    let project = ProjectId::from_persisted_path(std::path::Path::new("/selected")).unwrap();
    root.update_in(&mut visual, |view, window, cx| {
        view.enable_native(window, cx);
        let metadata = ProjectMetadata {
            id: project.clone(),
            display_name: "Project".into(),
            description: None,
        };
        let definition = WorkspaceDefinition {
            id: other.clone(),
            project_id: project.clone(),
            name: "Other".into(),
            session_ids: vec![],
        };
        let resources = view
            .startup
            .as_mut()
            .unwrap()
            .resources_mut()
            .unwrap()
            .resources
            .as_mut()
            .unwrap();
        resources.workspaces.projects = vec![metadata];
        resources.workspaces.workspaces = vec![definition];
        resources.workspaces.navigation.project_order = vec![project.clone()];
        resources.workspaces.navigation.workspace_order = vec![other.clone()];
        let navigator = cx.new(|_| {
            Navigator::new(
                vec![ProjectRow {
                    id: project.clone(),
                    display_name: "Project".into(),
                    workspaces: vec![WorkspaceRow {
                        id: other.clone(),
                        name: "Other".into(),
                    }],
                }],
                None,
            )
        });
        let weak = cx.weak_entity();
        let scope = view.selected_scope.clone().unwrap();
        let callbacks = MaterialCallbacks(Rc::new(move |intent, window, cx| {
            let _ = weak.update(cx, |view, cx| {
                view.material_intent(&scope, intent, window, cx)
            });
        }));
        let prior = view.selected.as_ref().unwrap();
        let mut features = SelectedFeatures::new(
            prior.sessions.clone(),
            prior.files.clone(),
            navigator.clone().into(),
            minipi_ui_framework::PanelRegistry::default(),
            callbacks,
            window,
            cx,
        )
        .unwrap();
        view._subscriptions
            .push(features.navigation_subscription.take().unwrap());
        let slots = minipi_ui_shell::ShellSlots {
            navigator: navigator.clone().into(),
            center: features.dock.mount(),
            workspace: Some(features.files.mount()),
        };
        view.navigator = Some(navigator);
        view.shell
            .update(cx, |shell, cx| shell.hydrate_slots(slots, cx));
        view.selected = Some(features);
    });
    let click_remove = |visual: &mut gpui_kit::VisualTestContext| {
        visual.update(|window, cx| {
            window.render_frame(cx);
            let menu = if remove_project {
                format!("project-menu-{}", project.as_path().display())
            } else {
                format!("workspace-menu-{}", other.as_str())
            };
            window.hover(
                if remove_project {
                    format!("project-row-{}", project.as_path().display())
                } else {
                    format!("workspace-row-{}", other.as_str())
                },
                cx,
            );
            window.render_frame(cx);
            window.click(menu, cx);
            window.render_frame(cx);
            window.within("popup-menu").click(2usize, cx);
        });
        visual.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("navigation-remove-confirm").visible());
        });
    };
    click_remove(&mut visual);
    let (original_context, original_started) = root.read_with(&visual, |root, _| {
        let (context, started) = root.removal.as_ref().unwrap().logging_origin();
        (context.clone(), started)
    });
    std::thread::sleep(std::time::Duration::from_millis(12));
    visual.update(|window, cx| window.click("navigation-remove-cancel", cx));
    poll_native_root(&root, &mut visual);
    assert_eq!(spy.lock().unwrap().navigation_removals, 0);
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(
        guard
            .shutdown(std::time::Duration::from_millis(500))
            .is_completed()
    );
    let mut cancelled = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains("PRIVATE_"));
            cancelled.extend(
                text.lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                    .filter(|r| r["event"] == "workspace.removal.cancelled"),
            );
        }
    }
    assert_eq!(cancelled.len(), 1);
    let event = &cancelled[0];
    assert_eq!(event["fields"]["origin"], "user");
    assert_eq!(event["fields"]["effect"], "none");
    assert_eq!(event["fields"]["phase"], "decision");
    assert_eq!(event["fields"]["reason"], "declined");
    assert_eq!(event["fields"]["committed"], false);
    let elapsed = event["fields"]["duration_ms"].as_u64().unwrap();
    assert!(elapsed >= 12 && elapsed <= original_started.elapsed().as_millis() as u64);
    assert_eq!(
        event["context"],
        serde_json::to_value(original_context).unwrap()
    );
    root.update(&mut visual, |root, _| root.set_logger(None));
    click_remove(&mut visual);
    visual.update(|window, cx| window.click("navigation-remove-confirm", cx));
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        poll_native_root(&root, &mut visual);
        visual.run_until_parked();
        if root.read_with(&visual, |view, _| {
            view.removal.is_none() || view.removal.as_ref().is_some_and(|r| r.failed())
        }) {
            break;
        }
        assert!(std::time::Instant::now() < limit);
        std::thread::yield_now();
    }
    assert_eq!(spy.lock().unwrap().navigation_removals, 1);
    if let Some(uncertain) = failure {
        assert_eq!(root.read_with(&visual, |view, _| view.closing), uncertain);
        assert_eq!(
            root.read_with(&visual, |view, _| view.removal.is_some()),
            uncertain
        );
        visual.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("other").visible());
        });
        return;
    }
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("other").is_none());
        assert!(window.try_find("navigation-remove-confirm").is_none());
    });
    assert!(root.read_with(&visual, |view, _| view.selected.is_some()));
}

#[gpui_kit::test]
fn navigator_remove_menu_confirms_cancels_and_refreshes_retained_rows(cx: &mut TestAppContext) {
    navigator_removal_case(cx, false, None);
}

#[gpui_kit::test]
fn navigator_project_remove_menu_routes_a_single_cascade_confirmation(cx: &mut TestAppContext) {
    navigator_removal_case(cx, true, None);
}

#[gpui_kit::test]
fn navigator_pre_effect_refusal_preserves_rows_and_reopens_admission(cx: &mut TestAppContext) {
    navigator_removal_case(cx, false, Some(false));
}

#[gpui_kit::test]
fn navigator_uncertain_removal_preserves_rows_and_keeps_admission_closed(cx: &mut TestAppContext) {
    navigator_removal_case(cx, false, Some(true));
}

#[gpui_kit::test]
fn drawer_subagents_menu_acquires_the_browser_before_any_panel_is_open(cx: &mut TestAppContext) {
    let backend = empty_subagents_backend();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    poll_app(&root, cx);
    assert_empty_browser_sessions(&root, &backend, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("chrome-title").label(), Some("MiniPi"));
        assert!(window.try_find("open-subagents").is_none());
        window.click("toggle-workspace-files", cx);
        window.render_frame(cx);
        assert!(window.try_find("sa-workspace-browser").is_none());
        assert!(window.find("drawer-menu-subagents").visible());
        window.click("drawer-menu-subagents", cx);
    });
    poll_app(&root, cx);
    assert_empty_browser_sessions(&root, &backend, cx);
    let browser = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .subagents_drawer()
            .unwrap()
            .entity_id()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("sa-workspace-browser").visible());
        window.click("drawer-menu-files", cx);
        window.render_frame(cx);
        assert!(window.find("files-card").visible());
        window.click("drawer-menu-subagents", cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert_eq!(
            root.selected
                .as_ref()
                .unwrap()
                .subagents_drawer()
                .unwrap()
                .entity_id(),
            browser
        );
    });
}

#[gpui_kit::test]
fn dock_request_opens_the_subagents_card_beside_the_files_card(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend, None);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("subagents-card").is_none(),
            "the docked panel starts closed"
        );
        assert!(window.try_find("open-subagents").is_none());
        assert!(
            window.try_find("open-subagents-count").is_none(),
            "a conversation without agents has no count badge"
        );
        // The files card lives in the workspace panel, which starts hidden.
        window.click("toggle-workspace-files", cx);
    });
    root.update(cx, |root, cx| {
        root.selected.as_ref().unwrap().request_subagents(cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let key = minipi_ui_subagents::host::browser_key(features.dock.registry().scope()).unwrap();
        let registration = features
            .registrations
            .get(&key)
            .expect("the request registers the docked subagents panel");
        assert!(
            features.dock.is_mounted(registration, cx),
            "the retained owner handles the dock request"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("subagents-card").visible());
        assert_eq!(
            window.find("subagents-card-title").label(),
            Some("Subagents")
        );
        assert!(window.try_find("open-subagents").is_none());
        assert!(window.find("files-card").visible());
        assert!(window.try_find("files-card-heading").is_none());
        assert!(window.try_find("files-card-root").is_none());
        // Even an unsplit dock retains its tabs in the pane, below the window
        // controls. The same row remains reachable for switching panels.
        let band = window.find("conversation-chrome").bounds();
        let workspace = window.find("workspace-window").bounds();
        assert!(window.try_find("dock-tab-strip").is_none());
        let tab = window.within("dock-area").find(0usize).bounds();
        assert!(tab.top() >= workspace.top());
        assert!(tab.top() >= band.bottom());
        window.within("dock-area").click(0usize, cx);
        window.render_frame(cx);
        assert!(window.try_find("subagents-card").is_none());
        window.within("dock-area").click(1usize, cx);
        window.render_frame(cx);
        assert!(window.find("subagents-card").visible());
    });
}

mod navigation_controls;

fn empty_subagents_backend() -> Arc<ClosingBackend> {
    let backend = ClosingBackend::new(false);
    backend
        .hub
        .publish(|state| {
            state.sessions.clear();
            minipi_api::events::BackendEvent::RegistryChanged(state.registry.clone())
        })
        .unwrap();
    backend
}
fn assert_empty_browser_sessions(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    backend: &ClosingBackend,
    cx: &gpui_kit::VisualTestContext,
) {
    root.read_with(cx, |root, _| {
        let sessions = root.selected.as_ref().unwrap().sessions.read();
        assert!(sessions.open_ids().is_empty());
        assert!(sessions.focused().is_none());
        assert!(root.catalog.selected.is_none());
    });
    assert_eq!(
        backend.opens.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "workspace browser open/restore/placement must never issue OpenSession"
    );
}

#[gpui_kit::test]
fn workspace_subagents_zero_sessions_dock_restore_and_placement_reuse(cx: &mut TestAppContext) {
    let backend = empty_subagents_backend();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    assert_empty_browser_sessions(&root, &backend, cx);
    let (browser, saved) = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        let browser = f.subagents.browser.as_ref().unwrap().clone();
        assert_eq!(browser.read(cx).scope(), None);
        let key = minipi_ui_subagents::host::browser_key(f.dock.registry().scope()).unwrap();
        assert!(f.dock.is_mounted(&f.registrations[&key], cx));
        assert!(contains_slot(
            &f.dock,
            &minipi_domain::workspace::WorkspaceTabKey::SubagentsBrowser,
            cx
        ));
        (browser, f.dock.capture(cx))
    });
    assert_empty_browser_sessions(&root, &backend, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.request_subagents_sidebar(cx);
        f.poll_subagents(window, cx).unwrap();
        assert_eq!(
            f.subagents.sidebar.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        let report = f.dock.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        f.poll_subagents(window, cx).unwrap();
        let key = minipi_ui_subagents::host::browser_key(f.dock.registry().scope()).unwrap();
        assert!(f.dock.is_mounted(&f.registrations[&key], cx));
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        assert!(f.subagents.sidebar.is_none());
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
    });
    assert_empty_browser_sessions(&root, &backend, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("sa-workspace-browser").visible());
        assert!(window.try_find("open-subagents").is_none());
    });
}

#[gpui_kit::test]
fn workspace_subagents_late_discovery_from_empty_workspace_keeps_browser_and_all_scope(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    rework_publish_tree(&backend, "anchor", "Late child");
    let late = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot
        .sessions[0]
        .clone();
    backend
        .hub
        .publish(|state| {
            state.sessions.clear();
            minipi_api::events::BackendEvent::RegistryChanged(state.registry.clone())
        })
        .unwrap();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    root.update(cx, |root, cx| {
        root.selected
            .as_ref()
            .unwrap()
            .request_subagents_sidebar(cx)
    });
    poll_app(&root, cx);
    assert_empty_browser_sessions(&root, &backend, cx);
    let browser = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .subagents
            .browser
            .as_ref()
            .unwrap()
            .clone()
    });
    backend
        .hub
        .publish(|state| {
            state.sessions.push(late.clone());
            minipi_api::events::BackendEvent::SessionChanged(late)
        })
        .unwrap();
    root.update_in(cx, |root, window, cx| {
        root.pending_eligible.push((
            root.selected_scope.clone().unwrap(),
            vec![SessionCapture {
                id: summary("anchor").id,
                summary: summary("anchor"),
                prompt: "late draft".into(),
                displayed: None,
            }],
        ));
        root.drain_eligible(window, cx);
    });
    for _ in 0..3 {
        poll_app(&root, cx);
        cx.run_until_parked();
    }
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(browser.read(cx).scope(), None);
        let id = minipi_domain::SessionId::new("anchor");
        assert_eq!(
            f.subagents.overviews[&id]
                .read(cx)
                .agent_label(&rework_identity(&id)),
            Some("Late child".into())
        );
        assert!(
            f.sessions.read().focused().is_none(),
            "discovery never steals main focus"
        );
        assert_eq!(
            f.sessions
                .read()
                .resource(&id)
                .unwrap()
                .read_with(cx, |r, _| r.drafts().prompt.clone()),
            "late draft"
        );
    });
}

#[gpui_kit::test]
fn workspace_subagents_browser_survives_retiring_former_anchor(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(true);
    rework_publish_tree(&backend, "anchor", "Anchor child");
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    root.update(cx, |root, cx| {
        root.selected
            .as_ref()
            .unwrap()
            .request_subagents_sidebar(cx)
    });
    poll_app(&root, cx);
    let browser = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .subagents
            .browser
            .as_ref()
            .unwrap()
            .clone()
    });
    browser.update(cx, |b, cx| b.select_scope(None, cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    let pending = pending_session_commit(&root, &backend, cx);
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 5 }))
        .unwrap();
    poll_app(&root, cx);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.sidebar.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(browser.read(cx).scope(), None);
        assert!(
            !f.subagents
                .overviews
                .contains_key(&minipi_domain::SessionId::new("anchor"))
        );
    });
}

#[gpui_kit::test]
fn workspace_subagents_main_focus_and_placement_keep_chosen_source(cx: &mut TestAppContext) {
    let (root, browser, _, cx) = rework_browser_with_b(cx);
    let chosen = minipi_domain::SessionId::new("B");
    browser.update(cx, |b, cx| b.select_scope(Some(chosen.clone()), cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.open_session(&chosen, None, window, cx).unwrap();
        f.request_subagents_sidebar(cx);
        f.poll_subagents(window, cx).unwrap();
        assert_eq!(
            f.subagents.sidebar.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(browser.read(cx).scope(), Some(&chosen));
        f.sessions
            .focus(&minipi_domain::SessionId::new("anchor"), cx);
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(browser.read(cx).scope(), Some(&chosen));
        assert_eq!(
            f.sessions.read().focused(),
            Some(&minipi_domain::SessionId::new("anchor"))
        );
    });
}

#[gpui_kit::test]
fn workspace_subagents_stale_dormant_hydration_cannot_adopt_replacement_seed(
    cx: &mut TestAppContext,
) {
    let (root, browser, backend, cx) = rework_browser_with_b(cx);
    assert_eq!(
        backend.opens.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "creating browser with dormant eligible sources issues no additional OpenSession"
    );
    let sessions = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let held = sessions.read();
    let id = minipi_domain::SessionId::new("B");
    browser.update(cx, |browser, cx| browser.select_scope(Some(id.clone()), cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    root.update(cx, |root, _| {
        root.selected
            .as_mut()
            .unwrap()
            .subagents
            .eligible
            .get_mut(&id)
            .unwrap()
            .prompt = "replacement seed".into();
    });
    drop(held);
    poll_app(&root, cx);
    assert!(
        sessions.read().resource(&id).is_none(),
        "old queued hydration must not acquire replacement seed"
    );
    assert_eq!(backend.opens.load(std::sync::atomic::Ordering::SeqCst), 1);
    browser.update(cx, |browser, cx| browser.select_scope(Some(id.clone()), cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    poll_app(&root, cx);
    root.read_with(cx, |_, cx| {
        assert_eq!(
            sessions
                .read()
                .resource(&id)
                .unwrap()
                .read_with(cx, |r, _| r.drafts().prompt.clone()),
            "replacement seed"
        );
    });
}

#[gpui_kit::test]
fn workspace_subagents_placement_waits_for_original_dock_close_fence(cx: &mut TestAppContext) {
    let backend = empty_subagents_backend();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        let browser = f.subagents.browser.as_ref().unwrap().clone();
        let key = minipi_ui_subagents::host::browser_key(f.dock.registry().scope()).unwrap();
        let registration = f.registrations[&key].clone();
        let original = f.dock.request_close(&registration, cx).unwrap();
        f.request_subagents_sidebar(cx);
        f.poll_subagents(window, cx).unwrap();
        assert!(f.dock.is_mounted(&registration, cx));
        assert!(
            f.subagents.sidebar.is_none(),
            "pending exact close must not mount the same browser in a second host"
        );
        assert!(f.dock.is_close_current(&original, cx));
        assert!(f.dock.resolve_close(
            &original,
            minipi_ui_framework::CloseResolution::Cancelled,
            window,
            cx
        ));
        f.poll_subagents(window, cx).unwrap();
        assert!(!f.dock.is_mounted(&registration, cx));
        assert_eq!(
            f.subagents.sidebar.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        assert!(f.registrations[&key].same_instance(&registration));
        assert!(f.dock.is_mounted(&registration, cx));
        assert!(f.subagents.sidebar.is_none());
    });
    assert_empty_browser_sessions(&root, &backend, cx);
}

#[gpui_kit::test]
fn workspace_subagents_fresh_owner_restores_browser_without_session_membership(
    cx: &mut TestAppContext,
) {
    let backend = empty_subagents_backend();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.open_workspace_subagents(window, cx).unwrap();
        let original = f.subagents.browser.as_ref().unwrap().entity_id();
        let saved = f.dock.capture(cx);
        let sessions = minipi_ui_sessions::SessionsHandle::from_backend(
            backend.clone(),
            backend.workspace.clone(),
            None,
        )
        .unwrap();
        let files = minipi_ui_files::FilesSurface::new(
            minipi_ui_files::WorkspaceService::new(backend.workspace.workspace.clone(), |_| {
                Ok(vec![])
            }),
            Arc::new(Files),
            "Files".into(),
            vec![],
            window,
            cx,
        )
        .unwrap();
        let mut fresh = SelectedFeatures::new(
            sessions,
            files,
            f.navigator.clone(),
            minipi_ui_framework::PanelRegistry::default(),
            MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
            window,
            cx,
        )
        .unwrap();
        assert!(fresh.subagents.browser.is_none());
        let report = fresh.dock.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        fresh.poll_subagents(window, cx).unwrap();
        let restored = fresh.subagents.browser.as_ref().unwrap();
        assert_ne!(
            restored.entity_id(),
            original,
            "factory creates a browser in the fresh workspace owner"
        );
        assert_eq!(restored.read(cx).scope(), None);
        assert!(fresh.sessions.read().open_ids().is_empty());
        assert!(fresh.sessions.read().focused().is_none());
        let key = minipi_ui_subagents::host::browser_key(fresh.dock.registry().scope()).unwrap();
        assert!(fresh.dock.is_mounted(&fresh.registrations[&key], cx));
        assert!(contains_slot(
            &fresh.dock,
            &minipi_domain::workspace::WorkspaceTabKey::SubagentsBrowser,
            cx
        ));
    });
    assert_empty_browser_sessions(&root, &backend, cx);
}

#[gpui_kit::test]
fn legacy_children_open_real_host_streams_and_keep_same_name_siblings(cx: &mut TestAppContext) {
    use minipi_domain::workspace::AgentIdentity;
    let backend = ClosingBackend::new(false);
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let session = Arc::make_mut(&mut snapshot.sessions[0]);
    session.generation = Some(1);
    session.runtime = minipi_domain::RuntimeState::Running;
    session.conversation.subagent_observation = Default::default();
    session.conversation.subagents = Some(serde_json::from_value(serde_json::json!({
        "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
        "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
        "runs":[{"id":"flow","kind":"workflow","label":"Workflow","state":"running","children":[
            {"id":"step:0","kind":"step","label":"Same","state":"running"},
            {"id":"step:1","kind":"step","label":"Same","state":"running"}]},
            {"id":"builtin","kind":"subagent","label":"Same","state":"running","children":[
            {"id":"step:0","kind":"step","label":"Same","state":"running"}]}]
    })).unwrap());
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = minipi_domain::SessionId::new("anchor");
    let mut originals = Vec::new();
    for (run, child, row) in [
        ("flow", "step:0", "sa-node-/4:flow/6:step:0"),
        ("flow", "step:1", "sa-node-/4:flow/6:step:1"),
        ("builtin", "step:0", "sa-node-/7:builtin"),
    ] {
        root.update_in(cx, |root, window, cx| {
            root.selected
                .as_mut()
                .unwrap()
                .open_subagents(&id, window, cx)
                .unwrap();
        });
        poll_app(&root, cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(row, cx);
        });
        poll_app(&root, cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("sa-open-agent", cx);
        });
        for _ in 0..8 {
            poll_app(&root, cx);
            cx.run_until_parked();
        }
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("agent-stream-content").is_some(),
                "stream missing for {run}/{child}, error {:?}",
                window
                    .try_find("agent-error")
                    .map(|error| error.label().map(str::to_owned))
            );
            window.click("sa-copy", cx);
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().unwrap(),
                format!("stream {run} {child}")
            );
            assert!(
                window.try_find("agent-send").is_none(),
                "legacy child has no steering surface"
            );
        });
        root.update_in(cx, |root, window, cx| {
            let f = root.selected.as_mut().unwrap();
            let identity = AgentIdentity::legacy(&id, run.into(), child.into());
            let key =
                minipi_ui_subagents::host::agent_key(f.dock.registry().scope(), &id, &identity)
                    .unwrap();
            let original = f.registrations[&key].clone();
            assert!(f.dock.is_mounted(&original, cx));
            assert!(
                !originals
                    .iter()
                    .any(|other: &minipi_ui_framework::PanelRegistration| other.key() == &key)
            );
            f.open_agent(&id, &identity, window, cx).unwrap();
            assert!(original.same_instance(&f.registrations[&key]));
            let close = f.dock.request_close(&original, cx).unwrap();
            assert!(f.dock.resolve_close(
                &close,
                minipi_ui_framework::CloseResolution::Accepted,
                window,
                cx
            ));
            assert!(!f.dock.is_mounted(&original, cx));
            f.open_agent(&id, &identity, window, cx).unwrap();
            assert!(original.same_instance(&f.registrations[&key]));
            originals.push(original);
        });
    }
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert!(
            originals
                .iter()
                .all(|registration| f.dock.is_mounted(registration, cx))
        );
    });
}

#[gpui_kit::test]
fn logging_final_close_waits_off_frame_after_business_cleanup_and_callback_runs_once(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let backend = ClosingBackend::new(false);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend, None);
    let retained = root.update(&mut visual, |root, _| root.selected.take());
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let entered = Arc::new(AtomicBool::new(false));
    let calls = Arc::new(AtomicUsize::new(0));
    let (release, held) = std::sync::mpsc::channel();
    let (finished, done) = std::sync::mpsc::channel();
    let entered_worker = entered.clone();
    let calls_worker = calls.clone();
    let spy_worker = spy.clone();
    let foreground = std::thread::current().id();
    root.update(&mut visual, |root, _| {
        root.set_logger(Some(logger.clone()));
        root.set_logging_shutdown(Some(Box::new(move || {
            assert_ne!(std::thread::current().id(), foreground);
            assert_eq!(spy_worker.lock().unwrap().native_retired, 1);
            calls_worker.fetch_add(1, Ordering::SeqCst);
            entered_worker.store(true, Ordering::SeqCst);
            held.recv_timeout(std::time::Duration::from_secs(2))
                .unwrap();
            let report = guard.shutdown(std::time::Duration::from_millis(500));
            finished.send(()).unwrap();
            if report.is_completed() {
                crate::LoggingShutdownStatus::Completed
            } else {
                crate::LoggingShutdownStatus::Incomplete
            }
        })));
    });
    assert!(!visual.simulate_close());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !entered.load(Ordering::SeqCst) {
        assert!(std::time::Instant::now() < deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
        if cx.update(|cx| cx.windows().contains(&host.window())) {
            poll_native_root(&root, &mut visual);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(host.is_closing());
    assert!(!logger.health().is_closed());
    root.update(&mut visual, |root, _| {
        assert!(root.logging_shutdown_status().is_none())
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(spy.lock().unwrap().native_retired, 1);
    release.send(()).unwrap();
    done.recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    while cx.update(|cx| cx.windows().contains(&host.window())) {
        assert!(std::time::Instant::now() < deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
        if cx.update(|cx| cx.windows().contains(&host.window())) {
            poll_native_root(&root, &mut visual);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(
        root.read_with(cx, |root, _| root.logging_shutdown_status()),
        Some(crate::LoggingShutdownStatus::Completed)
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(spy.lock().unwrap().native_retired, 1);
    let mut events = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "jsonl") {
            events.extend(
                std::fs::read_to_string(path)
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    assert_eq!(
        events
            .iter()
            .filter(|r| r["event"] == "app.close.completed")
            .count(),
        1
    );
    drop(retained);
}

#[gpui_kit::test]
fn logging_stalled_callback_times_out_without_reversing_business_close(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let backend = ClosingBackend::new(false);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend, None);
    let retained = root.update(&mut visual, |root, _| root.selected.take());
    let calls = Arc::new(AtomicUsize::new(0));
    let invoked = calls.clone();
    let (release, held) = std::sync::mpsc::channel();
    let (finished, done) = std::sync::mpsc::channel();
    root.update(&mut visual, |root, _| {
        root.set_logging_shutdown(Some(Box::new(move || {
            invoked.fetch_add(1, Ordering::SeqCst);
            held.recv_timeout(std::time::Duration::from_secs(2))
                .unwrap();
            finished.send(()).unwrap();
            crate::LoggingShutdownStatus::Completed
        })))
    });
    assert!(!visual.simulate_close());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while cx.update(|cx| cx.windows().contains(&host.window())) {
        assert!(std::time::Instant::now() < deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
        if cx.update(|cx| cx.windows().contains(&host.window())) {
            poll_native_root(&root, &mut visual);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(
        root.read_with(cx, |root, _| root.logging_shutdown_status()),
        Some(crate::LoggingShutdownStatus::TimedOut)
    );
    assert_eq!(spy.lock().unwrap().native_retired, 1);
    release.send(()).unwrap();
    done.recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    drop(retained);
}

#[gpui_kit::test]
fn logging_diagnostic_control_emits_safe_current_snapshot_with_unknown_measurements(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    let (root, _, _, mut visual) = mounted_native_app(cx, backend, None);
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    root.update(&mut visual, |root, cx| {
        root.set_logger(Some(logger.clone()));
        root.start_logging_diagnostic_with_snapshot(
            minipi_logging::DiagnosticOptions::new(&[
                minipi_logging::DiagnosticScope::UiPerformance,
                minipi_logging::DiagnosticScope::Sessions,
                minipi_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
            cx,
        )
        .unwrap();
    });
    let diagnostic_operation =
        serde_json::to_value(logger.diagnostic_observation().context()).unwrap();
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(
        guard
            .shutdown(std::time::Duration::from_millis(500))
            .is_completed()
    );
    let mut events = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "jsonl") {
            events.extend(
                std::fs::read_to_string(path)
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let ui = events
        .iter()
        .find(|r| r["event"] == "diagnostic.ui_performance.snapshot")
        .unwrap();
    assert_eq!(ui["context"], diagnostic_operation);
    assert_eq!(ui["fields"]["counts_known"], false);
    assert!(ui["fields"].get("session_count").is_none());
    let sessions = events
        .iter()
        .find(|r| r["event"] == "diagnostic.sessions.snapshot")
        .unwrap();
    assert_eq!(sessions["fields"]["counts_known"], true);
    assert_eq!(sessions["fields"]["resident_count"], 0);
    assert_eq!(
        ui["context"]["operation_id"],
        sessions["context"]["operation_id"]
    );
}

#[gpui_kit::test]
fn logging_close_cancel_and_precommit_refusal_never_call_shutdown(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    for refused in [false, true] {
        let (root, host, spy, mut visual) =
            mounted_native_app(cx, ClosingBackend::new(!refused), None);
        let calls = Arc::new(AtomicUsize::new(0));
        let invoked = calls.clone();
        root.update(&mut visual, |root, _| {
            root.set_logging_shutdown(Some(Box::new(move || {
                invoked.fetch_add(1, Ordering::SeqCst);
                crate::LoggingShutdownStatus::Completed
            })))
        });
        spy.lock().unwrap().fail_native_admission = refused;
        assert!(!visual.simulate_close());
        if !refused {
            root.update(&mut visual, |root, _| root.decide_native_close(false));
        }
        poll_native_root(&root, &mut visual);
        assert!(!host.is_closing());
        assert!(cx.update(|cx| cx.windows().contains(&host.window())));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(spy.lock().unwrap().native_retired, 0);
        assert!(root.read_with(&visual, |root, _| root.selected.is_some()));
    }
}

#[gpui_kit::test]
fn logging_environment_startup_and_ordinary_control_capture_owner_ready_and_running_not_cleanup(
    cx: &mut TestAppContext,
) {
    for attempt in 0..3 {
        if environment_diagnosis_fresh_route(cx, attempt) {
            return;
        }
    }
    panic!(
        "three fresh real environment diagnosis routes failed admission; see per-attempt health evidence"
    );
}
fn environment_diagnosis_fresh_route(cx: &mut TestAppContext, attempt: usize) -> bool {
    let logs = tempfile::tempdir().unwrap();
    let options = minipi_logging::LoggingOptions::new()
        .with_directory(logs.path())
        .unwrap()
        .with_stderr(false)
        .with_diagnostic(
            minipi_logging::DiagnosticOptions::new(&[
                minipi_logging::DiagnosticScope::Startup,
                minipi_logging::DiagnosticScope::Sessions,
                minipi_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        );
    let guard = minipi_logging::start(options).unwrap();
    let logger = guard.logger();
    let health_before = serde_json::to_value(logger.health()).unwrap();
    let directory = logger.directory().unwrap().to_path_buf();
    let operation = minipi_logging::LogContext::new().with_reference(
        minipi_logging::IdentityKind::Operation,
        logger
            .reference(
                minipi_logging::IdentityKind::Operation,
                None,
                "PRIVATE_STARTUP_ORIGINAL",
            )
            .unwrap(),
    );
    let initial_diagnostic = logger.diagnostic_observation();
    let runtime = terminal_runtime();
    let (root, _host, _spy, mut visual) =
        minipi_logging::LogScope::new(logger.clone(), operation.clone()).run(|| {
            mounted_native_app_logged(
                cx,
                ClosingBackend::new(false),
                Some(runtime.clone()),
                None,
                None,
                Some(logger.clone()),
            )
        });
    mount_test_terminal(
        &root,
        &minipi_domain::workspace::WorkspaceTerminalId::new(),
        &mut visual,
    );
    logger.end_diagnostic();
    root.update(&mut visual, |root, _| {
        root.start_logging_diagnostic(
            minipi_logging::DiagnosticOptions::new(&[
                minipi_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        )
        .unwrap()
    });
    for _ in 0..5 {
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
    }
    let active = logger.diagnostic_observation();
    root.update(&mut visual, |root, _| {
        root.start_logging_diagnostic(
            minipi_logging::DiagnosticOptions::new(&[
                minipi_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        )
        .unwrap()
    });
    logger
        .renew_diagnostic(std::time::Duration::from_secs(60))
        .unwrap();
    for _ in 0..5 {
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
    }
    let capture_attempts =
        root.read_with(&visual, |root, _| root.diagnostic_attempts.borrow().clone());
    let health = logger.health();
    eprintln!(
        "environment diagnosis admission evidence: {:?}; observation generation={}",
        health,
        active.generation()
    );
    assert_eq!(health.invalid_fields(), 0);
    let shutdown = guard.shutdown(std::time::Duration::from_millis(500));
    assert!(shutdown.is_completed());
    let final_health = serde_json::to_value(shutdown.health()).unwrap();
    super::capture_verifier::save_attempt(
        &directory,
        logger.run_id(),
        "environment",
        attempt,
        &health_before,
        &final_health,
        &serde_json::json!({"initialGeneration":initial_diagnostic.generation(),"activeGeneration":active.generation()}),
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
    let mut missing = super::capture_verifier::required(
        &records,
        "app.startup.ready",
        &serde_json::to_value(&operation).unwrap(),
        |record| {
            super::capture_verifier::check_record(
                record,
                &serde_json::to_value(&operation).unwrap(),
                &serde_json::json!({"owner_present":true,"selection_present":true,"rejected_restore_count":0,"restore_admission_error_count":0}),
            );
            assert!(record["fields"]["duration_ms"].is_u64());
        },
    );
    let initial_context = serde_json::to_value(initial_diagnostic.context()).unwrap();
    assert!(
        records
            .iter()
            .filter(|r| r["event"] == "diagnostic.startup.snapshot"
                && r["fields"]["startup_phase"] == "resolving")
            .count()
            <= 1,
        "duplicate resolving capture"
    );
    let mut startup = Vec::new();
    for record in records
        .iter()
        .filter(|r| r["event"] == "diagnostic.startup.snapshot")
    {
        assert_eq!(record["context"], initial_context);
        match record["fields"]["startup_phase"].as_str() {
            Some("resolving") => {
                assert_eq!(record["fields"]["selected_present"], false);
                assert_eq!(record["fields"]["owner_resources_known"], false);
                assert_eq!(record["fields"]["counts_known"], false);
            }
            Some("ready") => startup.push(record),
            _ => panic!("invalid present startup phase"),
        }
    }
    assert!(startup.len() <= 1);
    missing |= startup.is_empty();
    let (workspace, service) = root.read_with(&visual, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .sessions
            .read()
            .typed_client_scope()
            .map(|(workspace, service)| (workspace.clone(), service.clone()))
            .unwrap()
    });
    let service_ref = logger
        .reference(
            minipi_logging::IdentityKind::Service,
            None,
            &format!(
                "{}:{}:{}",
                service.backend.as_str().len(),
                service.backend.as_str(),
                service.epoch
            ),
        )
        .unwrap();
    for record in startup {
        super::capture_verifier::check_record(
            record,
            &serde_json::to_value(initial_diagnostic.context()).unwrap(),
            &serde_json::json!({"startup_phase":"ready","selected_present":true,"owner_resources_known":true,"counts_known":true}),
        );
        assert_eq!(
            record["fields"]["selected_owner_ref"],
            logger
                .reference(
                    minipi_logging::IdentityKind::Workspace,
                    Some(&service_ref),
                    workspace.workspace.as_str()
                )
                .unwrap()
                .as_str()
        );
    }
    let expected = serde_json::to_value(active.context()).unwrap();
    for record in records
        .iter()
        .filter(|r| r["event"] == "diagnostic.features.snapshot")
    {
        assert!(
            record["context"] == initial_context || record["context"] == expected,
            "unknown present diagnostic operation"
        );
        super::capture_verifier::check_record(
            record,
            &record["context"],
            &serde_json::json!({"files_known":true,"terminals_known":true,"file_count":0,"admitted_io_known":true,"admitted_io_count":0,"terminal_count":if record["context"]==expected{1}else{0},"terminal_running_count":if record["context"]==expected{1}else{0},"terminal_closing_count":0,"terminal_cleanup_pending_count":0}),
        );
    }
    assert!(
        records
            .iter()
            .filter(
                |r| r["event"] == "diagnostic.features.snapshot" && r["context"] == initial_context
            )
            .count()
            <= 1,
        "duplicate initial feature capture"
    );
    let feature: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "diagnostic.features.snapshot" && r["context"] == expected)
        .collect();
    assert!(feature.len() <= 1);
    missing |= feature.is_empty();
    for record in feature {
        assert_eq!(record["fields"]["terminal_count"], 1);
        assert_eq!(record["fields"]["terminal_running_count"], 1);
        assert_eq!(record["fields"]["terminal_cleanup_pending_count"], 0);
        assert_eq!(record["fields"]["terminal_closing_count"], 0);
    }
    super::capture_verifier::finish(missing, &health_before, &final_health)
}

#[gpui_kit::test]
fn logging_selected_root_cleanup_and_final_record_precede_shutdown_callback(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let backend = ClosingBackend::new(false);
    let runtime = terminal_runtime();
    let (root, host, spy, mut visual) =
        mounted_native_app(cx, backend.clone(), Some(runtime.clone()));
    mount_test_terminal(
        &root,
        &minipi_domain::workspace::WorkspaceTerminalId::new(),
        &mut visual,
    );
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let callback_directory = directory.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let invoked = calls.clone();
    let retired = spy.clone();
    let physical = runtime.clone();
    let (send, done) = std::sync::mpsc::channel();
    root.update(&mut visual, |root, _| {
        assert!(root.selected.is_some());
        root.set_logger(Some(logger.clone()));
        root.set_logging_shutdown(Some(Box::new(move || {
            assert_eq!(retired.lock().unwrap().native_retired, 1);
            assert!(physical.reaped.load(Ordering::SeqCst));
            invoked.fetch_add(1, Ordering::SeqCst);
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(400);
            let record = loop {
                let mut found = None;
                for entry in std::fs::read_dir(&callback_directory).unwrap().flatten() {
                    if entry.path().extension().is_some_and(|e| e == "jsonl") {
                        for line in std::fs::read_to_string(entry.path()).unwrap().lines() {
                            if let Ok(record) = serde_json::from_str::<serde_json::Value>(line)
                                && record["event"] == "app.close.completed"
                            {
                                found = Some(record);
                            }
                        }
                    }
                }
                if let Some(record) = found {
                    break record;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "finalbusinessrecord before callback shutdown"
                );
                std::thread::sleep(std::time::Duration::from_millis(2));
            };
            send.send(record).unwrap();
            let report = guard.shutdown(std::time::Duration::from_millis(500));
            if report.is_completed() {
                crate::LoggingShutdownStatus::Completed
            } else {
                crate::LoggingShutdownStatus::Incomplete
            }
        })));
    });
    assert!(!visual.simulate_close());
    poll_native_root(&root, &mut visual);
    let admission_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while backend.pending.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < admission_deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..10 {
            cx.background_executor.tick();
        }
        poll_native_root(&root, &mut visual);
    }
    let token = backend.prepare();
    poll_native_root(&root, &mut visual);
    while backend.pending.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < admission_deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..10 {
            cx.background_executor.tick();
        }
        poll_native_root(&root, &mut visual);
    }
    let commit = backend.next();
    assert!(
        matches!(commit.payload,Command::CommitSessionClose{token:ref actual}if actual==&token)
    );
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    for _ in 0..10 {
        poll_native_root(&root, &mut visual);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..10 {
            cx.background_executor.tick();
        }
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(spy.lock().unwrap().native_retired, 0);
    runtime.reaped.store(true, Ordering::SeqCst);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while cx.update(|cx| cx.windows().contains(&host.window())) {
        assert!(std::time::Instant::now() < deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..10 {
            cx.background_executor.tick();
        }
        if cx.update(|cx| cx.windows().contains(&host.window())) {
            poll_native_root(&root, &mut visual);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let finalrecord = done
        .recv_timeout(std::time::Duration::from_secs(1))
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            records.extend(
                std::fs::read_to_string(entry.path())
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let requested = records
        .iter()
        .find(|r| r["event"] == "app.close.requested")
        .unwrap();
    assert_eq!(finalrecord["context"], requested["context"]);
    assert_eq!(requested["fields"]["session_count"], 1);
    assert_eq!(requested["fields"]["terminal_count"], 1);
}

#[gpui_kit::test]
fn logging_close_decline_refusal_and_postcommit_failure_metadata_preserve_original_operation(
    cx: &mut TestAppContext,
) {
    for mode in [
        "decline",
        "admission",
        "preparation",
        "retirement",
        "early_refusal",
    ] {
        let backend = ClosingBackend::new(mode == "decline");
        let (root, host, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
        let logs = tempfile::tempdir().unwrap();
        let guard = minipi_logging::start(
            minipi_logging::LoggingOptions::new()
                .with_directory(logs.path())
                .unwrap()
                .with_filter("minipi=debug")
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        root.update(&mut visual, |root, _| root.set_logger(Some(logger.clone())));
        spy.lock().unwrap().fail_native_admission = mode == "admission";
        spy.lock().unwrap().classified_retirement_failure = mode == "retirement";
        if mode == "early_refusal" {
            root.update(&mut visual, |root, _| root.switching = true);
        }
        let original_started = std::time::Instant::now();
        assert!(!visual.simulate_close());
        std::thread::sleep(std::time::Duration::from_millis(12));
        if mode == "decline" {
            root.update(&mut visual, |root, _| root.decide_native_close(false));
        }
        poll_native_root(&root, &mut visual);
        if mode == "preparation" {
            let preparation = backend.next();
            assert!(matches!(
                preparation.payload,
                Command::PrepareSessionCloseAtBy { .. }
            ));
            preparation
                .completion
                .complete(Err(BackendError::new(
                    ErrorCode::DeadlineExceeded,
                    "PRIVATE_PREPARATION_SENTINEL",
                )))
                .unwrap();
            poll_native_root(&root, &mut visual);
        }
        if mode == "retirement" {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while backend.pending.lock().unwrap().is_empty() {
                assert!(std::time::Instant::now() < deadline);
                cx.background_executor
                    .advance_clock(std::time::Duration::from_millis(2));
                for _ in 0..10 {
                    cx.background_executor.tick();
                }
                poll_native_root(&root, &mut visual);
            }
            let token = backend.prepare();
            poll_native_root(&root, &mut visual);
            while backend.pending.lock().unwrap().is_empty() {
                assert!(std::time::Instant::now() < deadline);
                cx.background_executor
                    .advance_clock(std::time::Duration::from_millis(2));
                for _ in 0..10 {
                    cx.background_executor.tick();
                }
                poll_native_root(&root, &mut visual);
            }
            let commit = backend.next();
            assert!(
                matches!(commit.payload,Command::CommitSessionClose{token:ref actual}if actual==&token)
            );
            commit
                .completion
                .complete(Ok(CommandResult::Applied { revision: 2 }))
                .unwrap();
            while spy.lock().unwrap().native_retired == 0 || host.is_closing() {
                assert!(std::time::Instant::now() < deadline);
                cx.background_executor
                    .advance_clock(std::time::Duration::from_millis(2));
                for _ in 0..10 {
                    cx.background_executor.tick();
                }
                poll_native_root(&root, &mut visual);
            }
        }
        {
            assert!(!host.is_closing());
            for _ in 0..3 {
                poll_native_root(&root, &mut visual);
            }
            assert_eq!(
                spy.lock().unwrap().native_retired,
                usize::from(mode == "retirement")
            );
            assert_eq!(logger.health().invalid_fields(), 0);
            assert!(
                guard
                    .shutdown(std::time::Duration::from_millis(500))
                    .is_completed()
            );
            let mut records = Vec::new();
            for entry in std::fs::read_dir(directory).unwrap().flatten() {
                if entry.path().extension().is_some_and(|e| e == "jsonl") {
                    let text = std::fs::read_to_string(entry.path()).unwrap();
                    assert!(!text.contains("PRIVATE_"));
                    records.extend(
                        text.lines()
                            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                    );
                }
            }
            if mode == "early_refusal" {
                assert!(!records.iter().any(|r| r["event"] == "app.close.requested"));
                let refused: Vec<_> = records
                    .iter()
                    .filter(|r| r["event"] == "app.close.disposition")
                    .collect();
                assert_eq!(refused.len(), 1);
                assert_eq!(refused[0]["fields"]["phase"], "admission");
                assert_eq!(refused[0]["fields"]["reason"], "startup_pending");
                assert_eq!(refused[0]["fields"]["effect"], "none");
                continue;
            }
            let requested = records
                .iter()
                .find(|r| r["event"] == "app.close.requested")
                .unwrap();
            let terminal = records
                .iter()
                .find(|r| {
                    r["event"]
                        == if mode == "decline" {
                            "app.close.cancelled"
                        } else if mode != "retirement" {
                            "app.close.refused"
                        } else {
                            "app.close.failed"
                        }
                })
                .unwrap();
            assert_eq!(terminal["context"], requested["context"]);
            assert_eq!(
                records
                    .iter()
                    .filter(|r| r["event"] == terminal["event"])
                    .count(),
                1
            );
            let elapsed = terminal["fields"]["duration_ms"].as_u64().unwrap();
            assert!(elapsed >= 12 && elapsed <= original_started.elapsed().as_millis() as u64);
            assert_eq!(terminal["fields"]["committed"], mode == "retirement");
            assert_eq!(
                terminal["fields"]["effect"],
                if mode == "retirement" {
                    "uncertain"
                } else {
                    "none"
                }
            );
            assert_eq!(
                terminal["fields"]["phase"],
                if mode == "decline" {
                    "decision"
                } else if mode == "admission" {
                    "admission"
                } else if mode == "preparation" {
                    "sessions"
                } else {
                    "writers"
                }
            );
            assert_eq!(
                terminal["fields"]["reason"],
                if mode == "decline" {
                    "declined"
                } else if mode == "admission" {
                    "busy"
                } else if mode == "preparation" {
                    "deadline_exceeded"
                } else {
                    "finalization_failed"
                }
            );
            if mode == "decline" {
                assert_eq!(terminal["fields"]["origin"], "user");
            }
        }
    }
}
