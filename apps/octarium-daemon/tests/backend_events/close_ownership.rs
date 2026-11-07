//! Production socket ownership/EOF tests; no live provider or native UI claim.
use octarium_transport::Transport;

use super::*;

fn close_origin(fixture: &Fixture, socket: &Path) -> (RemoteWorkspace, Box<dyn Transport>) {
    let transport = connect_unix(socket).unwrap();
    let disconnect = transport.try_clone().unwrap();
    let remote = RemoteWorkspace::open_transport(
        transport,
        raw_hello(socket),
        fixture.remote.workspace_root(),
    )
    .unwrap();
    assert_eq!(remote.key(), fixture.remote.key());
    (remote, disconnect)
}

fn prepare_close(
    backend: &octarium_api::BackendHandle,
    session: &SessionKey,
) -> octarium_api::identity::PreparationToken {
    match wait(
        backend
            .command(ApiCommand::PrepareSessionClose {
                session: session.clone(),
            })
            .expect("prepare admission"),
    )
    .expect("prepare result")
    {
        CommandResult::SessionClosePrepared { token, .. } => token,
        other => panic!("expected preparation, got {other:?}"),
    }
}

fn prepared(backend: &octarium_api::BackendHandle, session: &SessionKey) -> bool {
    match wait(
        backend
            .query(Query::Session {
                session: session.clone(),
            })
            .expect("session query"),
    )
    .expect("retained session")
    {
        QueryResult::Session(snapshot) => snapshot.transition_prepared,
        other => panic!("expected session, got {other:?}"),
    }
}

#[test]
fn close_eof_revokes_only_its_preparation_and_reconnect_cannot_finish_old_tokens() {
    let directory = tempfile::tempdir().unwrap();
    let mut fixture = open_fixture(directory.path(), "ws-close-eof");
    let socket = directory.path().join("daemon.sock");
    let (origin, mut disconnect) = close_origin(&fixture, &socket);
    let backend = origin.backend();
    let other = fixture.remote.backend();
    let session = fixture.session.clone();
    let service = backend.identity();
    let token = prepare_close(&backend, &session);
    assert!(prepared(&other, &session));
    for command in [
        ApiCommand::CancelSessionClose {
            token: token.clone(),
        },
        ApiCommand::CommitSessionClose {
            token: token.clone(),
        },
    ] {
        let error = wait(other.command(command).unwrap()).unwrap_err();
        assert_eq!(error.code, ErrorCode::Rejected);
    }
    assert!(prepared(&other, &session));
    let second = match wait(
        other
            .command(ApiCommand::CreateSessionInitialized {
                workspace: fixture.remote.key().clone(),
                initial: SessionInitialState {
                    agent: Some("fixture".into()),
                    ..Default::default()
                },
            })
            .unwrap(),
    )
    .unwrap()
    {
        CommandResult::SessionCreated(session) => session,
        other => panic!("expected session, got {other:?}"),
    };
    let second_token = prepare_close(&other, &second);
    // Shut down the actual shared socket, not workspace observation interest.
    disconnect.shutdown().unwrap();
    wait_until(
        || !prepared(&other, &session),
        "EOF removal of only the departed connection's fence",
    );
    assert!(prepared(&other, &second));
    assert_eq!(other.identity(), service);
    let replacement =
        RemoteWorkspace::open_key(&socket, fixture.remote.key().clone(), identity()).unwrap();
    let replacement_backend = replacement.backend();
    let fresh = prepare_close(&replacement_backend, &session);
    assert_ne!(fresh, token);
    assert!(
        wait(
            replacement_backend
                .command(ApiCommand::CancelSessionClose { token })
                .unwrap()
        )
        .is_err()
    );
    assert!(prepared(&replacement_backend, &session));
    wait(
        replacement_backend
            .command(ApiCommand::CancelSessionClose { token: fresh })
            .unwrap(),
    )
    .unwrap();
    wait(
        other
            .command(ApiCommand::CancelSessionClose {
                token: second_token,
            })
            .unwrap(),
    )
    .unwrap();
    // Original exact lease still works: EOF did not stop/recompose this runtime.
    wait(
        other
            .command(ApiCommand::ReleaseSession {
                lease: fixture.lease.clone(),
            })
            .unwrap(),
    )
    .unwrap();
    replacement.shutdown().unwrap();
    fixture.remote.retire().unwrap();
    let _ = fixture.daemon.kill();
    let _ = fixture.daemon.wait();
}

#[test]
fn close_commit_already_stopping_survives_the_origin_socket_eof() {
    let directory = tempfile::tempdir().unwrap();
    let mut fixture = open_fixture(directory.path(), "ws-close-commit-eof");
    let socket = directory.path().join("daemon.sock");
    let (origin, mut disconnect) = close_origin(&fixture, &socket);
    let backend = origin.backend();
    let session = fixture.session.clone();
    let marker = directory.path().join("stop-entered");
    let release = directory.path().join("stop-release");
    fixture_prompt(
        &backend,
        &session,
        &format!(
            "fixture-stop-hold:{}|{}",
            marker.display(),
            release.display()
        ),
    );
    wait_session(
        &backend,
        &mut fixture.subscription,
        &session,
        |conversation, _| timeline_has_text(conversation, "fixture response"),
    );
    let other = fixture.remote.backend();
    let token = prepare_close(&backend, &session);
    let commit = backend
        .command(ApiCommand::CommitSessionClose { token })
        .unwrap();
    wait_until(
        || marker.exists(),
        "physical stop entered by the admitted original commit",
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), session.session.0);
    disconnect.shutdown().unwrap();
    drop(commit); // Do not observe/replay an unknown receipt after reconnect.
    std::fs::write(&release, "continue original close").unwrap();
    wait_until(
        || matches!(other.query(Query::Session { session: session.clone() }).and_then(wait), Err(error) if error.code == ErrorCode::NotOpen),
        "committed exact close finishes after EOF",
    );
    fixture.remote.retire().unwrap();
    let _ = fixture.daemon.kill();
    let _ = fixture.daemon.wait();
}
