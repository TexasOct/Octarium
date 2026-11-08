#[path = "capture/codex.rs"]
mod codex;

use std::time::Duration;

use octarium_domain::workspace::*;
use octarium_store::{persistence::*, workspaces::dock::WorkspaceSnapshot};
use octarium_ui_app::client::{
    SessionDiscovery, StartupView, WorkspaceCapture, WorkspaceCaptureWriter, WorkspaceLayoutCapture,
};

use super::fixture::ClientFixture;

#[test]
fn original_nonempty_scoped_discovery_partitions_catalog_and_restores_prior_history() {
    use octarium_domain::{SessionId, workspace::WorkspacePanelPayload};
    use octarium_store::workspaces::dock::{
        SessionHistoryState, SessionWorkspaceState, encode_panel_snapshot,
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let sessions = root.join("session-files");
    std::fs::create_dir(&sessions).unwrap();
    let workspace = WorkspaceId::parse("selected").unwrap();
    let foreign = WorkspaceId::parse("foreign").unwrap();
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let saved = SessionId::new("saved");
    let discovered = SessionId::new("discovered-unknown");
    let pathless = SessionId::new("pathless");
    let provisional = SessionId::new_provisional();
    let unknown = SessionId::new("unknown");
    let unowned = SessionId::new("unowned");
    let foreign_id = SessionId::new("foreign-owned");
    let mut fixture_bytes = Vec::new();
    for id in [&saved, &discovered, &unowned, &foreign_id] {
        let file = sessions.join(format!("filename-{}.jsonl", id.0));
        let bytes = format!(
            "{}\n{}\n",
            serde_json::json!({"type":"session","version":3,"id":id.0,"cwd":root}),
            serde_json::json!({"type":"session_info","name":format!("actual {}",id.0)})
        );
        std::fs::write(&file, &bytes).unwrap();
        fixture_bytes.push((file, bytes));
    }
    let mut state = UiStateV3::default();
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Fixture".into(),
            description: None,
        },
    );
    state.project_order.push(project.clone());
    let owned = vec![
        saved.clone(),
        discovered.clone(),
        pathless.clone(),
        provisional.clone(),
        unknown.clone(),
    ];
    for (id, members) in [
        (workspace.clone(), owned.clone()),
        (foreign.clone(), vec![foreign_id.clone()]),
    ] {
        state.workspaces.insert(
            id.clone(),
            WorkspaceDefinition {
                id: id.clone(),
                project_id: project.clone(),
                name: id.to_string(),
                session_ids: members,
            },
        );
        state.workspace_order.push(id.clone());
        state
            .snapshots
            .insert(id.clone(), WorkspaceSnapshot::for_workspace(id, &root));
    }
    state.active_workspace = Some(workspace.clone());
    let snapshot = state.snapshots.get_mut(&workspace).unwrap();
    for id in &owned {
        snapshot.sessions.insert(
            id.clone(),
            SessionWorkspaceState {
                history: if id == &saved {
                    SessionHistoryState::Saved(sessions.join("filename-saved.jsonl"))
                } else if id == &pathless {
                    SessionHistoryState::Pathless
                } else {
                    SessionHistoryState::Unknown
                },
                prompt_draft: format!("draft {}", id.0),
                ..Default::default()
            },
        );
        snapshot
            .dock
            .center
            .children
            .push(encode_panel_snapshot(&WorkspacePanelPayload::Session(
                id.clone(),
            )));
    }
    let leaves = std::mem::take(&mut snapshot.dock.center.children);
    snapshot
        .dock
        .center
        .children
        .push(octarium_store::workspaces::dock::PanelSnapshot {
            panel_name: octarium_store::workspaces::dock::TAB_PANEL_NAME.into(),
            children: leaves,
            info: octarium_store::workspaces::dock::PanelSnapshotInfo::Tabs { active_index: 0 },
        });
    if let octarium_store::workspaces::dock::PanelSnapshotInfo::Stack { sizes, .. } =
        &mut snapshot.dock.center.info
    {
        *sizes = vec![600.0];
    }
    let path = root.join("metadata.json");
    UiMetadataStore::new(path.clone()).save(&state).unwrap();
    let fixture = ClientFixture::seeded(
        &state,
        |data| {
            // Production discovery separates local IDs from native provider IDs.
            // Seed durable bindings for the already-owned sessions only.
            let metadata = UiMetadataStore::new(data.join("ui-metadata.json"));
            let adopted = octarium_host::activate_for_desktop(
                &metadata,
                &DraftStore::for_metadata_path(metadata.path()),
            )
            .unwrap();
            let mut backend = adopted.published.backend_state;
            backend
                .mutate(|backend| {
                    for id in [&saved, &discovered, &foreign_id] {
                        backend.session_agents.insert(id.clone(), "pi".into());
                    }
                    Ok(())
                })
                .unwrap();
            for (id, owner) in [
                (&saved, &workspace),
                (&discovered, &workspace),
                (&foreign_id, &foreign),
            ] {
                backend
                    .bind_native(SessionBinding::new(
                        id.clone(),
                        owner.clone(),
                        octarium_agent_protocol::AgentKey::new("pi"),
                        octarium_agent_protocol::NativeSessionIdentity::new(
                            id.clone(),
                            octarium_agent_protocol::NativeSessionRef::file(
                                sessions.join(format!("filename-{}.jsonl", id.0)),
                            ),
                        ),
                    ))
                    .unwrap();
            }
            let paths = paths_for_metadata_store(&metadata);
            write_backend_state_atomic(&paths.backend_state_path(&adopted.generation), &backend)
                .unwrap();
        },
        |command| {
            command
                .env_remove("OCTARIUM_DAEMON_FIXTURE_AGENT")
                .env("OCTARIUM_SESSION_DIR", &sessions);
        },
    );
    let resources = fixture.resources(6);
    let initial = resources.metadata.restored_workspace(&workspace).unwrap();
    assert_eq!(
        initial
            .sessions
            .iter()
            .map(|seed| seed.id.clone())
            .collect::<std::collections::HashSet<_>>(),
        std::collections::HashSet::from([saved.clone(), pathless.clone()])
    );
    let native = octarium_client::startup::NativeStartupResources::new(resources);
    let mut request = native.begin_discovery().unwrap().unwrap();
    let limit = std::time::Instant::now() + Duration::from_secs(3);
    let result = loop {
        if let Some(result) = request.poll(&native).unwrap() {
            break result;
        }
        assert!(std::time::Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(2));
    };
    let ids = |summaries: &[octarium_domain::SessionSummary]| {
        summaries
            .iter()
            .map(|summary| summary.id.clone())
            .collect::<std::collections::HashSet<_>>()
    };
    assert_eq!(
        ids(&result.catalog.owned),
        std::collections::HashSet::from([saved.clone(), discovered.clone()])
    );
    assert_eq!(result.catalog.unowned.len(), 1);
    let candidate = &result.catalog.unowned[0];
    assert_ne!(candidate.id, unowned);
    assert_eq!(candidate.name.as_deref(), Some("actual unowned"));
    assert_eq!(
        candidate.session_file,
        Some(sessions.join("filename-unowned.jsonl"))
    );
    assert!(
        !result
            .catalog
            .owned
            .iter()
            .chain(&result.catalog.unowned)
            .any(|summary| summary.id == foreign_id)
    );
    assert_eq!(
        result
            .eligible
            .iter()
            .map(|seed| seed.id.clone())
            .collect::<std::collections::HashSet<_>>(),
        std::collections::HashSet::from([
            saved.clone(),
            discovered.clone(),
            pathless.clone(),
            provisional.clone()
        ])
    );
    for seed in &result.eligible {
        assert_eq!(seed.prompt, format!("draft {}", seed.id.0));
        if seed.id == saved || seed.id == discovered {
            assert_eq!(seed.summary.name, Some(format!("actual {}", seed.id.0)));
            assert_eq!(
                seed.summary.session_file,
                Some(sessions.join(format!("filename-{}.jsonl", seed.id.0)))
            );
        } else {
            assert!(seed.summary.session_file.is_none());
        }
    }
    assert!(request.poll(&native).unwrap().is_none());
    let preserved = UiMetadataStore::new(path).load().unwrap();
    assert_eq!(
        preserved.snapshots[&workspace].sessions,
        state.snapshots[&workspace].sessions
    );
    for (file, bytes) in fixture_bytes {
        assert_eq!(std::fs::read(file).unwrap(), bytes.as_bytes());
    }
    let descriptor = native.selected_descriptor().unwrap().unwrap();
    let mut resources = native.into_resources();
    let selected = resources.selected.take();
    let no_selection = octarium_client::startup::NativeStartupResources::new(resources);
    assert!(no_selection.begin_discovery().unwrap().is_none());
    assert!(no_selection.selected_descriptor().unwrap().is_none());
    assert!(descriptor.file_factory(&no_selection).is_err());
    let mut resources = no_selection.into_resources();
    resources.selected = selected;
    let _original_owner = resources.owner.take();
    let missing_owner = octarium_client::startup::NativeStartupResources::new(resources);
    assert!(missing_owner.begin_discovery().is_err());
    assert!(missing_owner.selected_descriptor().is_err());
    assert!(descriptor.file_factory(&missing_owner).is_err());
}

#[test]
fn canonical_registered_capture_persists_geometry_to_detached_client_document() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("metadata.json");
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let workspace = WorkspaceId::parse("capture").unwrap();
    let mut state = UiStateV3::default();
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Capture".into(),
            description: None,
        },
    );
    state.project_order.push(project.clone());
    state.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            name: "Capture".into(),
            session_ids: vec![],
        },
    );
    state.workspace_order.push(workspace.clone());
    state.active_workspace = Some(workspace.clone());
    let snapshot = WorkspaceSnapshot::for_workspace(workspace.clone(), &root);
    let dock = serde_json::from_value(serde_json::to_value(&snapshot.dock).unwrap()).unwrap();
    state.snapshots.insert(workspace.clone(), snapshot);
    UiMetadataStore::new(path.clone()).save(&state).unwrap();
    let fixture = ClientFixture::new(&state);
    let resources = fixture.resources(5);
    assert_eq!(
        resources.metadata.workspaces().navigation.workspace_order,
        vec![workspace.clone()]
    );
    assert!(!resources.metadata.preferences().metadata_changed);
    let restored = resources.metadata.restored_workspace(&workspace).unwrap();
    assert_eq!(restored.layout.workspace, workspace);
    assert!(restored.sessions.is_empty());
    let restored_dock = serde_json::to_value(&restored.layout.dock).unwrap();
    let canonical: octarium_store::workspaces::dock::DockSnapshot =
        serde_json::from_value(restored_dock).unwrap();
    assert_eq!(canonical, state.snapshots[&workspace].dock);
    let scope = resources.selected.as_ref().unwrap();
    let token = scope.token.clone();
    let key = scope.workspace.clone();
    let mut occupied = std::collections::HashSet::new();
    occupied.insert(octarium_domain::SessionId::new_provisional());
    let mut native = octarium_client::startup::NativeStartupResources::new(resources);
    assert_eq!(native.workspace_root(), Some(root.as_path()));
    let descriptor = native.selected_descriptor().unwrap().unwrap();
    assert_eq!(descriptor.workspace_root(), root);
    assert_eq!(descriptor.workspace(), &key);
    let mut discovery = native.begin_discovery().unwrap().unwrap();
    let limit = std::time::Instant::now() + Duration::from_secs(3);
    let readback = loop {
        let outcome = match discovery.poll(&native) {
            Err(error) if error.starts_with("Busy:") => None,
            outcome => outcome.unwrap(),
        };
        if let Some(readback) = outcome {
            break readback;
        }
        assert!(std::time::Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(readback.catalog.owned.is_empty());
    assert!(readback.catalog.unowned.is_empty());
    assert!(discovery.poll(&native).unwrap().is_none());
    let mut cancelled = native.begin_discovery().unwrap().unwrap();
    cancelled.cancel().unwrap();
    loop {
        match cancelled.poll(&native) {
            Err(_) => break,
            Ok(None) => {
                assert!(std::time::Instant::now() < limit);
                std::thread::sleep(Duration::from_millis(2));
            }
            Ok(Some(_)) => panic!("cancelled request adopted"),
        }
    }
    let mut foreign = key.clone();
    foreign.workspace = WorkspaceId::parse("foreign").unwrap();
    use octarium_ui_files::client::{EditorEffect, EditorStatus, FileIntent, FilePolicyFactory};
    assert!(native.file_factory(&foreign).is_err());
    let source = "native λ\r\nsecond\r\n";
    std::fs::write(root.join("native-source.txt"), source).unwrap();
    let files = descriptor.file_factory(&native).unwrap();
    assert_eq!(files.service.root(), root);
    assert_eq!(files.service.workspace_id().unwrap(), workspace);
    let file = WorkspaceFileId::new("native-source.txt").unwrap();
    let resolve = files.resolve(&workspace, &file).unwrap();
    let canonical = std::thread::spawn(move || resolve.run())
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(canonical, file);
    let mut policy = files.bind(&workspace, &canonical).unwrap();
    policy
        .command(FileIntent::Load, &mut || panic!("load is lazy"))
        .unwrap();
    for job in policy.take_jobs() {
        std::thread::spawn(move || job.run()).join().unwrap();
    }
    let effects = policy.poll_one(false).unwrap();
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::ReplaceText(text) if text == source))
    );
    assert_eq!(policy.read().status, EditorStatus::Clean);
    assert_eq!(policy.read().baseline.unwrap().as_str(), source);
    policy.observe_dirty(true, 1);
    assert_eq!(policy.read().status, EditorStatus::Dirty);
    policy.observe_dirty(false, 2);
    assert_eq!(policy.read().status, EditorStatus::Clean);
    assert_eq!(
        std::fs::read(root.join("native-source.txt")).unwrap(),
        source.as_bytes()
    );
    use octarium_ui_terminal::runtime::{TerminalFactory, TerminalRuntime};
    let terminal = WorkspaceTerminalId::parse("scoped-pty").unwrap();
    assert!(native.terminal_factory(&foreign, terminal.clone()).is_err());
    assert!(
        native
            .terminal_factory(&key, terminal.clone())
            .unwrap()
            .spawn(&root.join("foreign-root"))
            .is_err()
    );
    let factory = descriptor.terminal_factory(&native, &terminal).unwrap();
    assert_eq!(factory.workspace(), &key);
    assert_eq!(factory.terminal(), &terminal);
    // Same background spawn path as TerminalPanel; no PTY work on the UI owner.
    let spawn_root = root.clone();
    let runtime = std::thread::spawn(move || factory.spawn(&spawn_root))
        .join()
        .unwrap()
        .unwrap();
    runtime
        .write(
            "printf 'scope_%s\\n' \"$(pwd)\"; printf 'unicode_%s\\n' 'λ'\r"
                .as_bytes()
                .to_vec(),
        )
        .unwrap();
    let limit = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let visible = runtime.with_term(|term| {
            term.renderable_content()
                .display_iter
                .map(|cell| cell.cell.c)
                .collect::<String>()
        });
        if visible.contains(&format!("scope_{}", root.display())) && visible.contains("unicode_λ")
        {
            break;
        }
        assert!(
            std::time::Instant::now() < limit,
            "PTY output={visible:?}; error={:?}",
            runtime.error()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(runtime.take_changed());
    runtime
        .shutdown_until(std::time::Instant::now() + Duration::from_secs(5))
        .unwrap();
    assert!(runtime.exited());
    assert!(runtime.cleanup_finished());
    assert!(runtime.write(b"late".to_vec()).is_err());
    assert!(native.register_new_session(&foreign, &[]).is_err());
    let summary = native
        .register_new_session(&key, &occupied.iter().cloned().collect::<Vec<_>>())
        .unwrap();
    let mut resources = native.into_resources();
    assert!(!occupied.contains(&summary.id));
    assert!(summary.session_file.is_none());
    assert_eq!(summary.workspace_root, root);
    let registered = fixture.control.registry_authority().unwrap();
    assert_eq!(
        registered.workspaces[&workspace].session_ids,
        vec![summary.id.clone()]
    );
    let revision = resources
        .writer
        .schedule_workspace_capture(WorkspaceCapture {
            layout: WorkspaceLayoutCapture {
                workspace: workspace.clone(),
                dock,
                expanded_paths: vec![],
                session_width: 330.0,
                session_visible: false,
                files_width: 290.0,
                files_visible: true,
            },
            sessions: vec![],
        })
        .unwrap();
    assert_eq!(
        resources
            .writer
            .activated
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(2))
            .unwrap(),
        revision
    );
    let document = fixture.client_store().load_document().unwrap();
    let backend = fixture.control.registry_authority().unwrap().backend_id;
    let view = document
        .backends
        .iter()
        .find(|state| state.backend_id == backend)
        .unwrap();
    let saved = &view.snapshots[&workspace];
    assert_eq!(saved.navigator_width, 330.0);
    assert!(!saved.navigator_visible);
    assert_eq!(saved.files_panel_width, 290.0);
    assert!(saved.files_panel_visible);
    let native = octarium_client::startup::NativeStartupResources::new(resources);
    let mut stale = native.begin_discovery().unwrap().unwrap();
    let mut resources = native.into_resources();
    resources
        .owner
        .as_mut()
        .unwrap()
        .0
        .begin_workspace_retirement(&token, std::time::Instant::now() + Duration::from_secs(2))
        .unwrap();
    assert!(
        resources
            .writer
            .register_new_session(resources.owner.as_ref().unwrap(), &token, &occupied)
            .is_err()
    );
    assert_eq!(
        fixture.control.registry_authority().unwrap().workspaces[&workspace].session_ids,
        vec![summary.id]
    );
    let native = octarium_client::startup::NativeStartupResources::new(resources);
    assert!(native.begin_discovery().is_err());
    assert!(native.file_factory(&key).is_err());
    assert!(descriptor.file_factory(&native).is_err());
    assert!(descriptor.directory_service(&native).is_err());
    assert!(descriptor.terminal_factory(&native, &terminal).is_err());
    assert!(native.terminal_factory(&key, terminal).is_err());
    let limit = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        match stale.poll(&native) {
            Err(_) => break,
            Ok(None) => {
                assert!(std::time::Instant::now() < limit);
                std::thread::sleep(Duration::from_millis(2));
            }
            Ok(Some(_)) => panic!("retired scope adopted"),
        }
    }
}
