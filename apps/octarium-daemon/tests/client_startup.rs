//! Exercise the actual UI startup worker against a disposable real daemon.
//! No GPUI window, installed agent or developer store is used.
use std::{
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use octarium_api::{Command as ApiCommand, CommandResult};
use octarium_client::{ClientControl, startup::RemoteStartup};
use octarium_domain::workspace::{ProjectId, WorkspaceDefinition, WorkspaceId};
use octarium_store::persistence::{UiMetadataStore, paths_for_metadata_store};
use octarium_ui_app::{
    client::{ClientPreferencesWriter, Navigation, StartupView},
    ports::StartupPort,
};

mod support;
use support::TestDaemon;

fn daemon(socket: &Path, data: &Path) -> (TestDaemon, ClientControl) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_octarium-daemon"));
    command
        .arg("--listen")
        .arg(socket)
        .env("OCTARIUM_UI_DATA_DIR", data)
        .env("OCTARIUM_SESSION_DIR", data.join("sessions"))
        .env("OCTARIUM_DAEMON_FIXTURE_AGENT", "1");
    let mut daemon = TestDaemon::spawn(command);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = daemon.try_wait().expect("daemon status") {
            panic!("daemon exited: {status}: {}", daemon.diagnostics());
        }
        if let Ok(control) = ClientControl::connect_socket(socket, "client-startup-test", "0.0.0") {
            return (daemon, control);
        }
        assert!(Instant::now() < deadline, "daemon did not become ready");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn chosen_project_validation_uses_daemon_authority_without_registry_mutation() {
    use octarium_client::project_validation::validate_project_directory;
    let temporary = tempfile::tempdir().unwrap();
    let socket = temporary.path().join("daemon.sock");
    let (_daemon, control) = daemon(&socket, &temporary.path().join("data"));
    let root = temporary.path().join(" project λ ");
    let job = validate_project_directory(root.clone()).with_control(control.clone());
    // Capturing a chooser result does no I/O and need not see the directory yet.
    std::fs::create_dir(&root).unwrap();
    let before = control.registry_authority().unwrap();
    let project = job.run().unwrap();
    assert_eq!(project.id.as_path(), root.canonicalize().unwrap());
    assert_eq!(project.display_name, "project λ");
    assert_eq!(project.description, None);
    assert_eq!(control.registry_authority().unwrap(), before);
    let alias = temporary.path().join("alias");
    std::os::unix::fs::symlink(&root, &alias).unwrap();
    assert_eq!(control.validate_project(&alias).unwrap(), project);
    let file = temporary.path().join("file");
    std::fs::write(&file, "untouched").unwrap();
    let error = control.validate_project(&file).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("selected path is not a directory")
    );
    assert!(
        control
            .validate_project(temporary.path().join("missing"))
            .is_err()
    );
    let invalid: Result<octarium_wire::WireProjectMetadata, _> = control.client().call(
        octarium_wire::OPERATION_PROJECT_VALIDATE,
        serde_json::json!({"schema": 999, "path": root}),
    );
    assert!(invalid.is_err());
    assert_eq!(control.registry_authority().unwrap(), before);
    // Root aliases are sent as data: the daemon canonicalizes registration and resolution.
    let registered = control.register_project(&alias, "Alias", None).unwrap();
    assert_eq!(
        registered.project.id.to_path_buf(),
        root.canonicalize().unwrap()
    );
}

#[test]
fn production_startup_restores_client_preferences_without_a_backend_writer() {
    let temporary = tempfile::tempdir().unwrap();
    let data = temporary.path().join("daemon-data");
    let client = temporary.path().join("client-data");
    let project = temporary.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let project = project.canonicalize().unwrap();
    let socket = temporary.path().join("daemon.sock");
    let (_daemon, control) = daemon(&socket, &data);
    let result = control
        .registry_command(&ApiCommand::RegisterProject {
            root: project.clone(),
            display_name: "Remote startup".into(),
            description: None,
        })
        .unwrap();
    assert!(matches!(result, CommandResult::ProjectRegistered(_)));
    let workspace = WorkspaceId::parse("client-startup").unwrap();
    control
        .registry_command(&ApiCommand::RegisterWorkspace {
            definition: WorkspaceDefinition {
                id: workspace.clone(),
                project_id: ProjectId::from_persisted_path(&project).unwrap(),
                name: "Workspace".into(),
                session_ids: Vec::new(),
            },
        })
        .unwrap();
    let authority = control.registry_authority().unwrap();
    let paths = paths_for_metadata_store(&UiMetadataStore::new(data.join("ui-metadata.json")));
    let backend_path = paths.backend_state_path(&authority.generation);
    let backend_before = std::fs::read(&backend_path).unwrap();

    let mut resources = RemoteStartup::connect_to(socket.clone(), client.clone(), None).resolve(7);
    assert!(
        resources.backend_error.is_none(),
        "{:?}",
        resources.backend_error
    );
    assert!(
        resources.writer.legacy.is_none(),
        "no in-process metadata writer"
    );
    assert!(
        resources
            .owner
            .as_ref()
            .unwrap()
            .0
            .remote_client()
            .is_some(),
        "only a daemon observation owner"
    );
    assert!(resources.selected.is_none());
    assert!(
        resources
            .metadata
            .workspaces()
            .workspaces
            .iter()
            .any(|item| item.id == workspace)
    );
    let mut preferences = resources.metadata.preferences().preferences.clone();
    preferences.locale_override = Some("en-US".into());
    resources.writer.schedule_preferences(preferences).unwrap();
    resources
        .writer
        .schedule_navigation(Navigation {
            project_order: vec![ProjectId::from_persisted_path(&project).unwrap()],
            workspace_order: vec![workspace.clone()],
            active_workspace: Some(workspace.clone()),
        })
        .unwrap();
    resources
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(5))
        .unwrap();
    drop(resources);
    assert_eq!(
        std::fs::read(&backend_path).unwrap(),
        backend_before,
        "client preference writes must not rewrite the daemon registry"
    );
    assert!(!client.join("activation.json").exists());
    assert!(!client.join("generations").exists());

    let restored = RemoteStartup::connect_to(socket.clone(), client.clone(), None).resolve(8);
    assert!(
        restored.backend_error.is_none(),
        "{:?}",
        restored.backend_error
    );
    assert!(
        restored.workspace_error.is_none(),
        "{:?}",
        restored.workspace_error
    );
    assert_eq!(
        restored
            .metadata
            .preferences()
            .preferences
            .locale_override
            .as_deref(),
        Some("en-US")
    );
    let scope = restored
        .selected
        .as_ref()
        .expect("the retained workspace acquisition");
    assert_eq!(scope.workspace.workspace, workspace);
    assert!(
        scope.session_root.is_none(),
        "the UI has no session-store authority"
    );
    let service = scope.handle.identity();
    let key = scope.workspace.clone();
    let restored = octarium_client::startup::NativeStartupResources::new(restored);
    let factory = restored
        .file_factory(&key)
        .expect("production file factory");
    assert!(
        matches!(
            &factory.service,
            octarium_client::files::FileAccess::Daemon { .. }
        ),
        "no client filesystem service"
    );
    std::fs::write(project.join("editor.txt"), "daemon original\r\n").unwrap();
    use octarium_domain::workspace::WorkspaceFileId;
    use octarium_store::files::{
        FileIoOutcome, FileIoRequest, FileLoadRequest, FileSaveRequest, FileSaveTarget, LineEnding,
    };
    let file = WorkspaceFileId::new("editor.txt").unwrap();
    let executor = factory.service.executor();
    let FileIoOutcome::Loaded {
        workspace_id,
        file_id,
        generation,
        result,
    } = executor.run(FileIoRequest::Load(FileLoadRequest {
        workspace_id: workspace.clone(),
        file_id: file.clone(),
        generation: 123,
    }))
    else {
        panic!("original file completion")
    };
    assert_eq!(
        (workspace_id, file_id, generation),
        (workspace.clone(), file.clone(), 123)
    );
    let loaded = result.unwrap();
    assert_eq!(loaded.text, "daemon original\r\n");
    let FileIoOutcome::Saved {
        generation, result, ..
    } = executor.run(FileIoRequest::Save(FileSaveRequest {
        workspace_id: workspace.clone(),
        file_id: file.clone(),
        generation: 124,
        text: std::sync::Arc::new("daemon saved\n".into()),
        line_ending: LineEnding::CrLf,
        target: FileSaveTarget::Existing {
            expected: loaded.fingerprint,
        },
    }))
    else {
        panic!("original save completion")
    };
    assert_eq!(generation, 124);
    result.unwrap();
    assert_eq!(
        std::fs::read(project.join("editor.txt")).unwrap(),
        b"daemon saved\r\n"
    );
    assert!(
        restored
            .directory_service(&key)
            .unwrap()
            .list_dir(Path::new(""))
            .unwrap()
            .iter()
            .any(|entry| entry.name == "editor.txt")
    );
    let image_bytes: Vec<_> = (0..(1024 * 1024 + 71)).map(|i| (i % 251) as u8).collect();
    std::fs::write(project.join("image.png"), &image_bytes).unwrap();
    let image = factory
        .service
        .load_image(&WorkspaceFileId::new("image.png").unwrap())
        .unwrap();
    assert_eq!(image.bytes().as_ref(), image_bytes.as_slice());
    // Every image open in the production assembler closes its resource, even
    // while this client remains attached. Exceed the per-origin open limit.
    for _ in 0..6 {
        factory
            .service
            .load_image(&WorkspaceFileId::new("image.png").unwrap())
            .unwrap();
    }
    #[allow(unreachable_patterns)] // Client's explicit legacy test feature adds a local variant.
    let files = match &factory.service {
        octarium_client::files::FileAccess::Daemon { files, .. } => files,
        _ => panic!("production file factory must use the daemon"),
    };
    use octarium_wire::{WireFileFailure, WireFileOperation, WireFileValue};
    let mut reserved = Vec::new();
    for _ in 0..3 {
        let WireFileValue::Watch { watch } = files
            .execute(WireFileOperation::WatchOpen)
            .unwrap()
            .unwrap()
        else {
            panic!("watch reservation")
        };
        reserved.push(watch);
    }
    for cycle in 0..6 {
        let mut watch = factory.service.directory_watch().unwrap();
        watch.set_directories(vec![std::path::PathBuf::new()]);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut writes = 0;
        loop {
            if let Some(changes) = watch.poll() {
                assert!(
                    changes.failure.is_none(),
                    "production watch failed: {:?}",
                    changes.failure
                );
                if writes > 0 && (changes.all || !changes.directories.is_empty()) {
                    break;
                }
            }
            assert!(
                Instant::now() < deadline,
                "production watch did not publish a daemon invalidation"
            );
            std::fs::write(project.join("watch.txt"), format!("{cycle}-{writes}")).unwrap();
            writes += 1;
            thread::sleep(Duration::from_millis(20));
        }
        // Drop must be memory-only. Its worker releases the fourth daemon slot;
        // a confirmed pre-allocation refusal can be retried, not an unknown call.
        drop(watch);
        let deadline = Instant::now() + Duration::from_secs(3);
        let released = loop {
            match files.execute(WireFileOperation::WatchOpen).unwrap() {
                Ok(WireFileValue::Watch { watch }) => break watch,
                Err(WireFileFailure::ReadFailed { detail })
                    if detail == "connection watch limit reached" => {}
                other => panic!("watch release probe: {other:?}"),
            }
            assert!(
                Instant::now() < deadline,
                "client observer Drop leaked a native watch slot"
            );
            thread::sleep(Duration::from_millis(10));
        };
        files
            .execute(WireFileOperation::WatchClose { watch: released })
            .unwrap()
            .unwrap();
    }
    for watch in reserved {
        files
            .execute(WireFileOperation::WatchClose { watch })
            .unwrap()
            .unwrap();
    }
    use octarium_ui_files::client::{FileIntent, FilePolicyFactory};
    let mut policy = factory.bind(&workspace, &file).unwrap();
    policy
        .command(FileIntent::Load, &mut || unreachable!())
        .unwrap();
    for job in policy.take_jobs() {
        job.run();
    }
    policy.poll_one(false).unwrap();
    policy.observe_dirty(true, 1);
    let draft = policy
        .capture(1, &mut || "client-only draft".into())
        .unwrap()
        .unwrap();
    draft.persist().unwrap();
    assert_eq!(
        std::fs::read(project.join("editor.txt")).unwrap(),
        b"daemon saved\r\n"
    );
    let mut restored = restored.into_resources();
    restored
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(5))
        .unwrap();
    drop(restored);

    let mut again = RemoteStartup::connect_to(socket, client, None).resolve(9);
    assert!(again.backend_error.is_none(), "{:?}", again.backend_error);
    assert_eq!(
        again.selected.as_ref().unwrap().handle.identity(),
        service,
        "dropping the last UI observation must not retire the daemon runtime"
    );
    again
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(5))
        .unwrap();
    assert_eq!(control.registry_authority().unwrap(), authority);
    assert_eq!(std::fs::read(backend_path).unwrap(), backend_before);
}

#[test]
fn production_client_removal_flushes_references_and_uses_daemon_release_proof() {
    use octarium_ui_app::client::{NativeWindowResources, NavigationRemoval};
    let temporary = tempfile::tempdir().unwrap();
    let data = temporary.path().join("daemon-data");
    let client = temporary.path().join("client-data");
    let root = temporary.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let socket = temporary.path().join("daemon.sock");
    let (_daemon, control) = daemon(&socket, &data);
    control
        .registry_command(&ApiCommand::RegisterProject {
            root: root.clone(),
            display_name: "Remove remotely".into(),
            description: None,
        })
        .unwrap();
    let id = WorkspaceId::parse("remote-removal").unwrap();
    control
        .registry_command(&ApiCommand::RegisterWorkspace {
            definition: WorkspaceDefinition {
                id: id.clone(),
                project_id: ProjectId::from_persisted_path(&root).unwrap(),
                name: "Workspace".into(),
                session_ids: Vec::new(),
            },
        })
        .unwrap();
    let original = control.registry_authority().unwrap();
    let raw = octarium_wire::WireRegistryRemoval {
        schema: octarium_wire::WIRE_SCHEMA_VERSION,
        authority: (&original).into(),
        workspaces: vec![id.as_str().into()],
        project: None,
        releases: vec![],
        client_state_flushed: true,
        timeout_ms: 5_000,
    };
    assert!(
        control
            .client()
            .call::<octarium_wire::WireRegistryRemovalReceipt>(
                octarium_wire::OPERATION_REGISTRY_REMOVE,
                serde_json::to_value(raw).unwrap(),
            )
            .is_err(),
        "a peer's assertion alone cannot authorize workspace deletion"
    );
    assert_eq!(control.registry_authority().unwrap(), original);
    let resources = RemoteStartup::connect_to(socket.clone(), client.clone(), None).resolve(12);
    assert!(
        resources.backend_error.is_none(),
        "{:?}",
        resources.backend_error
    );
    let mut native = octarium_client::startup::NativeStartupResources::new(resources);
    let mut removal = NavigationRemoval {
        authority: None,
        workspaces: vec![original.workspaces[&id].clone()],
        project: Some(original.projects[&ProjectId::from_persisted_path(&root).unwrap()].clone()),
    };
    native.capture_navigation_removal(&mut removal).unwrap();
    native
        .remove_navigation(&removal, Instant::now() + Duration::from_secs(10))
        .expect("the actual client release/flush/delete/adopt transaction");
    let current = control.registry_authority().unwrap();
    assert_eq!(current.revision, original.revision + 1);
    assert!(!current.workspaces.contains_key(&id));
    assert!(current.projects.is_empty());
    let mut resources = native.into_resources();
    resources
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(5))
        .unwrap();
    drop(resources);
    let mut restored = RemoteStartup::connect_to(socket, client, None).resolve(13);
    assert!(
        restored.backend_error.is_none(),
        "{:?}",
        restored.backend_error
    );
    assert!(restored.metadata.workspaces().workspaces.is_empty());
    restored
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(5))
        .unwrap();
}

#[test]
fn failed_startup_preserves_existing_client_document_and_creates_no_writer() {
    let temporary = tempfile::tempdir().unwrap();
    let client = temporary.path().join("client");
    std::fs::create_dir(&client).unwrap();
    let path = client.join("client-state-v4.json");
    let original = b"{not a valid client document";
    std::fs::write(&path, original).unwrap();
    let socket = temporary.path().join("daemon.sock");
    let (_daemon, _control) = daemon(&socket, &temporary.path().join("daemon-data"));
    let resources = RemoteStartup::connect_to(socket, client.clone(), None).resolve(10);
    assert!(resources.backend_error.is_some());
    assert!(resources.owner.is_none());
    assert!(resources.writer.legacy.is_none());
    assert!(resources.writer.activated.is_none());
    assert_eq!(std::fs::read(path).unwrap(), original);
    let offline =
        RemoteStartup::connect_to(temporary.path().join("missing.sock"), client, None).resolve(11);
    assert!(offline.backend_error.is_some());
    assert!(offline.writer.activated.is_none());
}
