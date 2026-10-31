#![cfg(unix)]
//! Actual public Backend composition using only the Codex registration seam.
use std::{
    os::unix::fs::PermissionsExt as _,
    time::{Duration, Instant},
};

use minipi_api::{
    Command, CommandResult, Query, QueryResult, RequestPoll, WorkspaceKey, commands::PromptMode,
};
use minipi_backend::{
    app::{LocalBackendHost, RuntimeDependencies, activate_for_desktop},
    persistence::{DraftStore, UiMetadataStore, UiStateV3},
};
use minipi_codex::CodexConfig;
use minipi_domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};

#[test]
fn actual_backend_accepts_codex_registration_and_normalized_reply_without_pi() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("workspace");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let workspace = WorkspaceId::parse("codex-fixture").unwrap();
    let mut state = UiStateV3::default();
    state.project_order.push(project.clone());
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Codex fixture".into(),
            description: None,
        },
    );
    state.workspace_order.push(workspace.clone());
    state.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            name: "Codex".into(),
            session_ids: vec![],
        },
    );
    state.snapshots.insert(
        workspace.clone(),
        minipi_backend::workspaces::dock::WorkspaceSnapshot::for_workspace(
            workspace.clone(),
            &root,
        ),
    );
    let store = UiMetadataStore::new(directory.path().join("metadata.json"));
    store.save(&state).unwrap();
    let rollback = std::fs::read(store.path()).unwrap();
    let drafts = DraftStore::for_metadata_path(store.path());
    let adopted = activate_for_desktop(&store, &drafts).unwrap();
    let workspace = WorkspaceKey {
        backend: adopted.backend_id,
        workspace,
    };
    let launcher = directory.path().join("codex");
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/app-server.mjs");
    std::fs::write(
        &launcher,
        format!("#!/bin/sh\nexec node '{}' normal\n", script.display()),
    )
    .unwrap();
    std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o700)).unwrap();
    let dependencies = RuntimeDependencies::from_registration(minipi_codex::registration(
        CodexConfig::new(launcher),
    ))
    .unwrap();
    assert_eq!(
        dependencies.profile().unwrap().identity().key.as_str(),
        "codex"
    );
    let mut host = LocalBackendHost::open_with_runtime_dependencies(
        &store,
        &drafts,
        Some(workspace.clone()),
        None,
        dependencies,
    )
    .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let handle = host.handle().unwrap();
        let create = retry(|| {
            handle.command(Command::CreateSession {
                workspace: workspace.clone(),
            })
        });
        let RequestPoll::Ready(Ok(CommandResult::SessionCreated(session))) =
            create.wait_timeout(Duration::from_secs(3)).unwrap()
        else {
            panic!("create did not complete")
        };
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            let query = retry(|| {
                handle.query(Query::Settings {
                    session: session.clone(),
                })
            });
            if let RequestPoll::Ready(Ok(QueryResult::Settings(settings))) =
                query.wait_timeout(Duration::from_secs(2)).unwrap()
                && settings.catalog_loaded
            {
                break;
            }
            assert!(Instant::now() < until, "offline catalog did not settle");
            std::thread::sleep(Duration::from_millis(2));
        }
        let request = retry(|| {
            handle.command(Command::Prompt {
                session: session.clone(),
                text: "hello Codex".into(),
                mode: PromptMode::Prompt,
            })
        });
        let outcome = request.wait_timeout(Duration::from_secs(3)).unwrap();
        assert!(
            matches!(outcome, RequestPoll::Ready(Ok(CommandResult::Delivered(_)))),
            "prompt outcome: {outcome:?}"
        );
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            let query = retry(|| {
                handle.query(Query::Session {
                    session: session.clone(),
                })
            });
            let snapshot = query.wait_timeout(Duration::from_secs(2)).unwrap();
            if let RequestPoll::Ready(Ok(QueryResult::Session(ref snapshot))) = snapshot
                && snapshot.conversation.timeline.iter().any(|row| matches!(row,
                    minipi_domain::TimelineItem::HistoryMessage(message) if message.blocks.iter().any(|block| matches!(block, minipi_domain::session::message::ContentBlock::Text(text) if text=="Codex fixture reply"))))
            { break; }
            assert!(
                Instant::now() < until,
                "normalized reply not projected: {snapshot:?}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        // Parent settlement while settings/history still drain is not authority
        // for automatic disposal. Confirm readiness, then explicitly release the
        // physical generation before proving native continuation.
        let until = Instant::now() + Duration::from_secs(3);
        let (lease, native) = loop {
            let query = retry(|| {
                handle.query(Query::Session {
                    session: session.clone(),
                })
            });
            let snapshot = query.wait_timeout(Duration::from_secs(2)).unwrap();
            if let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) = &snapshot
                && snapshot.settings.operation.is_none()
                && snapshot.conversation.phase == minipi_domain::ConversationPhase::Settled
                && let Some(lease) = snapshot.settings.confirmed_lease.clone()
                && let Some(native) = snapshot.summary.session_file.clone()
            {
                break (lease, native);
            }
            assert!(
                Instant::now() < until,
                "Codex did not finish attached synchronization: {snapshot:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        let release = retry(|| {
            handle.command(Command::ReleaseSession {
                lease: lease.clone(),
            })
        });
        let released = release.wait_timeout(Duration::from_secs(3)).unwrap();
        assert!(
            matches!(released, RequestPoll::Ready(Ok(CommandResult::Released { lease: ref actual })) if actual == &lease),
            "explicit release: {released:?}"
        );
        let query = retry(|| {
            handle.query(Query::Session {
                session: session.clone(),
            })
        });
        let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) =
            query.wait_timeout(Duration::from_secs(2)).unwrap()
        else {
            panic!("released snapshot unavailable")
        };
        assert_eq!(snapshot.generation, None);
        assert_eq!(snapshot.summary.session_file.as_ref(), Some(&native));
        let request = retry(|| {
            handle.command(Command::Prompt {
                session: session.clone(),
                text: "second turn".into(),
                mode: PromptMode::Prompt,
            })
        });
        let outcome = request.wait_timeout(Duration::from_secs(3)).unwrap();
        assert!(
            matches!(outcome, RequestPoll::Ready(Ok(CommandResult::Delivered(_)))),
            "resumed prompt: {outcome:?}"
        );
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            let query = retry(|| {
                handle.query(Query::Session {
                    session: session.clone(),
                })
            });
            let snapshot = query.wait_timeout(Duration::from_secs(2)).unwrap();
            if let RequestPoll::Ready(Ok(QueryResult::Session(snapshot)))=&snapshot
                && snapshot.conversation.timeline.iter().filter(|row|matches!(row,minipi_domain::TimelineItem::HistoryMessage(message) if message.plain_text()=="Codex fixture reply")).count()==2 {
                    assert!(snapshot.generation.is_some_and(|generation| generation > lease.generation));
                    assert_eq!(snapshot.summary.session_file.as_ref(), Some(&native));
                    break;
                }
            assert!(
                Instant::now() < until,
                "resumed history not projected: {snapshot:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            std::fs::read(store.path()).unwrap(),
            rollback,
            "legacy metadata remains read-only"
        );
    }));
    host.shutdown(Duration::from_secs(3)).unwrap();
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

fn retry<T>(mut operation: impl FnMut() -> Result<T, minipi_api::BackendError>) -> T {
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        match operation() {
            Ok(value) => return value,
            Err(error) if error.code == minipi_api::ErrorCode::Busy => {
                assert!(Instant::now() < until);
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(error) => panic!("admission failed: {error:?}"),
        }
    }
}
