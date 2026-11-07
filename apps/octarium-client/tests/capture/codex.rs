//! Cold desktop resources use the persisted owner, not the new project default.
use octarium_api::{Command, CommandResult, Query, QueryResult, RequestPoll};
use octarium_domain::{TimelineItem, workspace::WorkspacePanelPayload};
use octarium_host::RuntimeDependencies;
use octarium_store::workspaces::dock::encode_panel_snapshot;
use octarium_ui_app::client::{SessionCapture, SessionRegistration};
use serde_json::json;

use super::*;
#[path = "codex/registration.rs"]
mod registration;

fn dependencies(executable: &std::path::Path) -> RuntimeDependencies {
    let mut registry = octarium_agent_protocol::AgentRegistry::new();
    registry
        .register(octarium_pi::test_support::registration())
        .unwrap();
    registry
        .register(registration::registration(
            octarium_codex::CodexConfig::new(executable),
        ))
        .unwrap();
    RuntimeDependencies::from_registry(registry, octarium_agent_protocol::AgentKey::new("pi"))
        .unwrap()
}

fn retry<T>(mut operation: impl FnMut() -> Result<T, octarium_api::BackendError>) -> T {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match operation() {
            Ok(value) => return value,
            Err(error) if error.code == octarium_api::ErrorCode::Busy => {
                assert!(
                    std::time::Instant::now() < deadline,
                    "admission remained busy"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(error) => panic!("admission failed: {error}"),
        }
    }
}

fn stop(mut resources: octarium_client::startup::LocalStartupResources) {
    if let Some(owner) = resources.owner.as_mut() {
        owner
            .0
            .begin_shutdown_until(std::time::Instant::now() + Duration::from_secs(5))
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match owner.0.poll_shutdown().unwrap() {
                octarium_client::OwnerShutdownPoll::Complete => break,
                octarium_client::OwnerShutdownPoll::Pending => {
                    assert!(std::time::Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(2));
                }
                octarium_client::OwnerShutdownPoll::Failed(error) => {
                    panic!("shutdown failed: {error}")
                }
            }
        }
    }
    resources
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(5))
        .unwrap();
    resources
        .writer
        .legacy
        .as_mut()
        .expect("local fixture writer")
        .0
        .shutdown(Duration::from_secs(5))
        .unwrap();
}

#[test]
fn cold_start_restores_bound_pathless_codex_history_when_discovery_fails_after_default_changes() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    use std::os::unix::fs::PermissionsExt;
    let executable = root.join("codex-fixture");
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/codex/tests/support/app-server.mjs")
        .canonicalize()
        .unwrap();
    std::fs::write(
        &executable,
        format!("#!/bin/sh\nexec node '{}' normal\n", script.display()),
    )
    .unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
    let history = root.join("native-fixture-history.json");
    let bytes = serde_json::to_vec(&json!({"turnCount":1,"history":[
        {"turnId":"turn-1","item":{"id":"user","type":"userMessage","content":[{"type":"text","text":"Saved question"}]}},
        {"turnId":"turn-1","completedAtMs":1,"item":{"id":"answer","type":"agentMessage","text":"Saved Codex answer"}}
    ]})).unwrap();
    std::fs::write(&history, &bytes).unwrap();
    let path = root.join("metadata.json");
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let workspace = WorkspaceId::parse("codex-restart").unwrap();
    let mut state = UiStateV3::default();
    state.project_order.push(project.clone());
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Restart".into(),
            description: None,
        },
    );
    state.workspace_order.push(workspace.clone());
    state.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project.clone(),
            name: "Restart".into(),
            session_ids: vec![],
        },
    );
    state.active_workspace = Some(workspace.clone());
    state.snapshots.insert(
        workspace.clone(),
        WorkspaceSnapshot::for_workspace(workspace.clone(), &root),
    );
    UiMetadataStore::new(path.clone()).save(&state).unwrap();
    let resolve = || {
        LocalStartup(AppServices::from_config(
            StartupConfig {
                metadata_path: path.clone(),
                session_root_override: None,
            },
            dependencies(&executable),
        ))
        .resolve(1)
    };
    let resources = resolve();
    let key = resources.selected.as_ref().unwrap().workspace.clone();
    let handle = retry(|| resources.owner.as_ref().unwrap().0.workspace_handle(&key));
    let mut native = octarium_client::startup::NativeStartupResources::new(resources);
    let discovery = retry(|| {
        handle.query(Query::DiscoverSessions {
            workspace: key.clone(),
        })
    });
    let RequestPoll::Ready(Ok(QueryResult::Sessions(candidates))) =
        discovery.wait_timeout(Duration::from_secs(5)).unwrap()
    else {
        panic!("native discovery did not complete");
    };
    assert_eq!(candidates.len(), 1);
    let session = candidates[0].key.clone();
    let summary = candidates[0].summary.clone();
    assert!(summary.session_file.is_none());
    let open = retry(|| {
        handle.command(Command::OpenSession {
            session: session.clone(),
        })
    });
    assert!(matches!(
        open.wait_timeout(Duration::from_secs(5)).unwrap(),
        RequestPoll::Ready(Ok(CommandResult::SessionOpened(_)))
    ));
    native.adopt_registered_session(&key, &summary).unwrap();
    let mut resources = native.into_resources();
    let mut snapshot = WorkspaceSnapshot::for_workspace(workspace.clone(), &root);
    snapshot
        .dock
        .center
        .children
        .push(octarium_store::workspaces::dock::PanelSnapshot {
            panel_name: octarium_store::workspaces::dock::TAB_PANEL_NAME.into(),
            children: vec![encode_panel_snapshot(&WorkspacePanelPayload::Session(
                session.session.clone(),
            ))],
            info: octarium_store::workspaces::dock::PanelSnapshotInfo::Tabs { active_index: 0 },
        });
    if let octarium_store::workspaces::dock::PanelSnapshotInfo::Stack { sizes, .. } =
        &mut snapshot.dock.center.info
    {
        *sizes = vec![600.];
    }
    resources
        .writer
        .schedule_workspace_capture(WorkspaceCapture {
            layout: WorkspaceLayoutCapture {
                workspace: workspace.clone(),
                dock: serde_json::from_value(serde_json::to_value(&snapshot.dock).unwrap())
                    .unwrap(),
                expanded_paths: vec![],
                session_width: 300.,
                session_visible: true,
                files_width: 300.,
                files_visible: false,
            },
            sessions: vec![SessionCapture {
                id: session.session.clone(),
                summary,
                prompt: "Unsubmitted draft".into(),
                displayed: None,
            }],
        })
        .unwrap();
    resources
        .writer
        .activated
        .as_ref()
        .unwrap()
        .flush(Duration::from_secs(5))
        .unwrap();
    resources
        .owner
        .as_ref()
        .unwrap()
        .0
        .local()
        .expect("local fixture owner")
        .registry()
        .set_project_agent(&project, "pi".into(), "pi")
        .unwrap();
    resources
        .owner
        .as_ref()
        .unwrap()
        .0
        .registry()
        .flush()
        .unwrap();
    stop(resources);

    // Cold restore must not depend on successful enumeration. The captured
    // native authority/thread remains readable even with a failing thread/list.
    std::fs::write(root.join("refuse-native-discovery"), b"").unwrap();
    let resources = resolve();
    let restored = resources.metadata.restored_workspace(&workspace).unwrap();
    assert_eq!(restored.sessions.len(), 1);
    let seed = &restored.sessions[0];
    assert_eq!(seed.id, session.session);
    assert!(seed.summary.session_file.is_none());
    assert_eq!(seed.prompt, "Unsubmitted draft");
    let handle = retry(|| resources.owner.as_ref().unwrap().0.workspace_handle(&key));
    let discovery = retry(|| {
        handle.query(Query::DiscoverSessions {
            workspace: key.clone(),
        })
    });
    assert!(matches!(
        discovery.wait_timeout(Duration::from_secs(5)).unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    let native = octarium_client::startup::NativeStartupResources::new(resources);
    let open = retry(|| {
        handle.command(Command::OpenSessionAt {
            session: session.clone(),
            source: octarium_api::commands::SessionOpenSource::Pathless,
            workspace_root: root.clone(),
        })
    });
    assert!(matches!(
        open.wait_timeout(Duration::from_secs(5)).unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let read = retry(|| {
            handle.query(Query::Session {
                session: session.clone(),
            })
        });
        let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) =
            read.wait_timeout(Duration::from_secs(5)).unwrap()
        else {
            panic!("session read failed");
        };
        if snapshot.conversation.timeline.iter().any(|row| matches!(row, TimelineItem::HistoryMessage(message) if message.plain_text()=="Saved Codex answer")) {
            assert_eq!(snapshot.settings.agent.as_deref(), Some("codex"));
            assert_eq!(snapshot.settings.project_agent.as_deref(), Some("pi"));
            assert!(snapshot.generation.is_none());
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "saved Codex history was not restored: {:?}",
            snapshot.opening
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(std::fs::read(&history).unwrap(), bytes);
    assert!(!root.join("native-startup-requests.jsonl").exists());
    stop(native.into_resources());
}
