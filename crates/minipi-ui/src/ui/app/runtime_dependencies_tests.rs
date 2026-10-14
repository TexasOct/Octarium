use super::AppView;
use crate::domain::SessionId;
use crate::pi::history::saved::RecordedSelection;
use crate::pi::protocol::ExtensionUiResponse;
use crate::pi::runtime::{RuntimeCommandError, RuntimeEvent, RuntimeStatus, RuntimeStopOutcome};
use gpui_kit::component::Root;
use gpui_kit::{AppContext as _, TestAppContext};
use minipi_backend::app::{AppServices, RuntimeDependencies, StartupConfig};
use minipi_backend::sessions::RuntimeAdapter;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

struct ObservedRuntime;

impl RuntimeAdapter for ObservedRuntime {
    fn status(&self, _: &SessionId) -> RuntimeStatus {
        RuntimeStatus::NotRunning
    }
    fn start_selected(
        &mut self,
        _: SessionId,
        _: &Path,
        _: &Path,
        _: Option<&Path>,
        _: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        panic!("startup observation must not activate a legacy session")
    }
    fn send_command(
        &mut self,
        _: &SessionId,
        _: serde_json::Value,
    ) -> Result<String, RuntimeCommandError> {
        panic!("startup observation must not deliver a runtime command")
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: ExtensionUiResponse,
    ) -> Result<(), RuntimeCommandError> {
        panic!("startup observation must not deliver an extension response")
    }
    fn stop(&mut self, _: &SessionId, _: Duration) -> RuntimeStopOutcome {
        panic!("startup observation owns no runtime lease")
    }
    fn poll(&mut self) -> Vec<RuntimeEvent> {
        Vec::new()
    }
}

#[gpui_kit::test]
fn stock_root_async_startup_forwards_dependencies_to_public_backend_catalog(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("selected");
    let sessions = directory.path().join("exact-sessions");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&sessions).unwrap();
    let service = crate::files::WorkspaceService::new(&root).unwrap();
    let mut state = crate::persistence::UiStateV3::default();
    let project = crate::domain::workspace::ProjectId::from_persisted_path(service.root()).unwrap();
    let workspace = service.workspace_id().unwrap();
    state.project_order.push(project.clone());
    state.projects.insert(
        project.clone(),
        crate::domain::workspace::ProjectMetadata {
            id: project.clone(),
            display_name: "Startup".into(),
            description: None,
        },
    );
    state.workspace_order.push(workspace.clone());
    state.workspaces.insert(
        workspace.clone(),
        crate::domain::workspace::WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            name: "Startup".into(),
            session_ids: vec![],
        },
    );
    state.snapshots.insert(
        workspace.clone(),
        crate::workspaces::dock::WorkspaceSnapshot::empty(&service).unwrap(),
    );
    state.active_workspace = Some(workspace.clone());
    let factory_count = Arc::new(AtomicUsize::new(0));
    let factory = Arc::clone(&factory_count);
    let reader_count = Arc::new(AtomicUsize::new(0));
    let reader = Arc::clone(&reader_count);
    let services = AppServices::from_config_with_runtime_dependencies(
        StartupConfig {
            metadata_path: directory.path().join("metadata.json"),
            session_root_override: Some(sessions.clone()),
        },
        RuntimeDependencies::new(
            move || {
                factory.fetch_add(1, Ordering::SeqCst);
                Box::new(ObservedRuntime)
            },
            Arc::new(move |_| {
                reader.fetch_add(1, Ordering::SeqCst);
                Err("injected catalog failure".into())
            }),
        ),
    );
    services.metadata_store.save(&state).unwrap();
    let rollback = std::fs::read(services.metadata_store.path()).unwrap();
    let adopted =
        minipi_backend::app::activate_for_desktop(&services.metadata_store, &services.draft_store)
            .unwrap();
    assert_eq!(factory_count.load(Ordering::SeqCst), 0);
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = captured.clone();
    let (_stock_root, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *capture.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    cx.run_until_parked();
    let (handle, key) = view.read_with(cx, |view, _| {
        assert!(view.saved.metadata_ready);
        assert!(view.saved.startup_metadata_request.is_none());
        assert_eq!(
            view.workspace.workspace_root.as_deref(),
            Some(service.root())
        );
        assert_eq!(view.workspace.session_root, Some(sessions));
        // Startup now retains one application owner and a scoped acquisition,
        // rather than a selectable single-host driver.
        let (handle, key) = view.catalog_source().unwrap();
        let mut owner = view.saved.backend_owner.as_ref().unwrap().lock().unwrap();
        let host = &mut *owner;
        assert_eq!(host.backend_id(), &adopted.backend_id);
        assert_eq!(host.generation(), adopted.generation);
        assert_eq!(host.paths().root(), directory.path());
        assert_eq!(key.workspace, workspace);
        let token = host
            .workspace_tokens()
            .into_iter()
            .find(|token| token.workspace() == &key)
            .unwrap();
        let minipi_backend::app::WorkspaceAcquirePoll::Ready {
            binding,
            handle: owned,
        } = host.poll_workspace(&token).unwrap()
        else {
            panic!("startup must retain its ready scoped host")
        };
        assert_eq!(owned.identity(), handle.identity());
        assert_eq!(binding.service(), Some(&handle.identity()));
        let preferences = view.saved.client_preference_store.as_ref().unwrap();
        assert_eq!(preferences.generation(), host.generation());
        assert_eq!(
            preferences.client_state_path(),
            host.paths().client_state_path(host.generation())
        );
        (handle, key)
    });
    assert_eq!(factory_count.load(Ordering::SeqCst), 1);
    let request = handle
        .query(minipi_api::Query::DiscoverSessions {
            workspace: key.clone(),
        })
        .unwrap();
    assert!(
        matches!(request.wait_timeout(Duration::from_secs(2)).unwrap(), minipi_api::RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) if records.is_empty())
    );
    let minipi_api::RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionCreated(session))) =
        handle
            .command(minipi_api::Command::CreateSession { workspace: key })
            .unwrap()
            .wait_timeout(Duration::from_secs(2))
            .unwrap()
    else {
        panic!("actual catalog session creation failed")
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let minipi_api::RequestPoll::Ready(Ok(minipi_api::QueryResult::Settings(settings))) =
            handle
                .query(minipi_api::Query::Settings {
                    session: session.clone(),
                })
                .unwrap()
                .wait_timeout(Duration::from_secs(2))
                .unwrap()
        else {
            panic!("actual catalog query failed")
        };
        if settings.catalog_error.as_deref() == Some("injected catalog failure") {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(reader_count.load(Ordering::SeqCst), 1);
    assert_eq!(
        std::fs::read(directory.path().join("metadata.json")).unwrap(),
        rollback
    );
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    owner
        .lock()
        .unwrap()
        .begin_shutdown(Duration::from_secs(2))
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        match owner.lock().unwrap().poll_shutdown().unwrap() {
            minipi_backend::app::OwnerShutdownPoll::Complete => break,
            minipi_backend::app::OwnerShutdownPoll::Failed(error) => panic!("{error}"),
            minipi_backend::app::OwnerShutdownPoll::Pending => {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

#[gpui_kit::test]
fn stock_root_async_none_invokes_neither_supplied_boundary(cx: &mut TestAppContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let services = AppServices::from_config_with_runtime_dependencies(
        StartupConfig {
            metadata_path: directory.path().join("metadata.json"),
            session_root_override: Some(directory.path().join("raw-policy")),
        },
        RuntimeDependencies::new(
            || panic!("None must not construct an adapter"),
            Arc::new(|_| panic!("None must not read a catalog")),
        ),
    );
    services
        .metadata_store
        .save(&crate::persistence::UiStateV3::default())
        .unwrap();
    minipi_backend::app::activate_for_desktop(&services.metadata_store, &services.draft_store)
        .unwrap();
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = captured.clone();
    let (_stock_root, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *capture.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(view.saved.metadata_ready);
        assert!(
            view.saved
                .backend_owner
                .as_ref()
                .unwrap()
                .lock()
                .unwrap()
                .workspace_tokens()
                .is_empty()
        );
        assert!(view.workspace.workspace_root.is_none());
        assert!(view.workspace.session_root.is_none());
        assert!(view.session_ui.sessions.is_none());
        assert!(view.session_ui.catalog.sessions.is_empty());
    });
}
