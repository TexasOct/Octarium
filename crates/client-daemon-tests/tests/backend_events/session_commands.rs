//! The high-level discovery and atomic creation commands cross the real wire.
use super::*;

#[test]
fn atomic_agent_creation_and_dormant_command_discovery_cross_the_authenticated_socket() {
    let temp = tempfile::tempdir().unwrap();
    let fixture = open_fixture(temp.path(), "session-commands");
    let backend = fixture.remote.backend();
    let created = wait(
        backend
            .command(ApiCommand::CreateSessionWithProjectAgent {
                workspace: fixture.remote.key().clone(),
                agent: "fixture".into(),
            })
            .unwrap(),
    )
    .unwrap();
    let CommandResult::SessionCreated(session) = created else {
        panic!("expected the original atomic creation result, got {created:?}")
    };
    assert_eq!(session.workspace, *fixture.remote.key());
    assert_ne!(session, fixture.session);
    let QueryResult::Session(snapshot) = wait(
        backend
            .query(Query::Session {
                session: session.clone(),
            })
            .unwrap(),
    )
    .unwrap() else {
        panic!("expected the created session snapshot")
    };
    assert!(
        snapshot.generation.is_none(),
        "creation must leave the new session dormant"
    );
    assert_eq!(snapshot.settings.agent.as_deref(), Some("fixture"));
    assert_eq!(snapshot.settings.project_agent.as_deref(), Some("fixture"));

    // No EnsureSessionRuntime precedes this command. Its one original handle
    // owns attachment and discovery, and returns the full attached identity.
    let discovery = backend
        .command(ApiCommand::DiscoverSessionCommands {
            session: session.clone(),
        })
        .unwrap();
    let request = discovery.id().clone();
    let result = wait(discovery).unwrap();
    let CommandResult::SessionCommandsDiscovered { lease, commands } = result else {
        panic!("expected SessionCommandsDiscovered, got {result:?}")
    };
    assert_eq!(lease.service, request.service);
    assert_eq!(lease.session, session);
    assert_ne!(lease.generation, 0);
    assert!(
        commands.is_empty(),
        "the fixture advertises an empty command inventory"
    );
    let QueryResult::Session(snapshot) = wait(
        backend
            .query(Query::Session {
                session: session.clone(),
            })
            .unwrap(),
    )
    .unwrap() else {
        panic!("expected the now-attached session")
    };
    assert_eq!(snapshot.generation, Some(lease.generation));

    // Refusal must not change the preference or publish a provisional session.
    let before = wait(backend.query(Query::Registry).unwrap()).unwrap();
    let error = wait(
        backend
            .command(ApiCommand::CreateSessionWithProjectAgent {
                workspace: fixture.remote.key().clone(),
                agent: "not-registered".into(),
            })
            .unwrap(),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Unsupported);
    let after = wait(backend.query(Query::Registry).unwrap()).unwrap();
    let (QueryResult::Registry(before), QueryResult::Registry(after)) = (before, after) else {
        panic!("expected registry snapshots")
    };
    assert_eq!(before.projects, after.projects);
    assert_eq!(before.workspaces, after.workspaces);
    let QueryResult::Session(snapshot) =
        wait(backend.query(Query::Session { session }).unwrap()).unwrap()
    else {
        panic!("expected the original session")
    };
    assert_eq!(snapshot.settings.project_agent.as_deref(), Some("fixture"));
}
