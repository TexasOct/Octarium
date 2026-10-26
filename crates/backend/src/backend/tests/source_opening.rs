use minipi_api::{
    Backend, Command, CommandResult, ErrorCode, Query, QueryResult, commands::SessionOpenSource,
    requests::RequestPoll,
};

use super::{fs, harness};

#[test]
fn explicit_saved_source_is_read_outside_the_creation_directory() {
    let mut h = harness();
    let key = h.session_key("explicit-old-source");
    let (original, bytes) = h.saved_fixture(&key.session.0);
    let path = h
        ._dir
        .path()
        .join("previous-history")
        .join("original.jsonl");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::rename(original, &path).unwrap();
    let open = h
        .backend
        .command(Command::OpenSessionAt {
            session: key.clone(),
            source: SessionOpenSource::SavedFile(path.clone()),
            workspace_root: h.project_root.canonicalize().unwrap(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(open.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::SessionOpened(ref opened))) if opened == &key)
    );
    let history = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: None,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(QueryResult::History(batch))) = history.try_poll().unwrap() else {
        panic!("exact saved history");
    };
    assert_eq!(batch.entries.len(), 8);
    assert_eq!(batch.leaf_id.as_deref(), Some("tail"));
    assert_eq!(
        batch.entries[6].meta.raw["payload"],
        serde_json::json!([1,{"unknown":true}])
    );
    let retained = &h.worker.state.sessions[&key.session];
    assert_eq!(retained.summary().session_file.as_ref(), Some(&path));
    assert_eq!(
        retained.summary().name.as_deref(),
        Some("Exact saved title")
    );
    assert_eq!(
        retained.summary().workspace_root,
        h.project_root.canonicalize().unwrap()
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());

    let repeat = h
        .backend
        .command(Command::OpenSessionAt {
            session: key.clone(),
            source: SessionOpenSource::Pathless,
            workspace_root: h.project_root.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(repeat.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::SessionOpened(ref opened))) if opened == &key)
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .summary()
            .session_file
            .as_ref(),
        Some(&path)
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .last_entry_id
            .as_deref(),
        Some("tail")
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn missing_saved_source_stays_saved_and_settles_as_a_scoped_read_failure() {
    let mut h = harness();
    let key = h.session_key("missing-explicit-source");
    let path = h._dir.path().join("previous-history").join("missing.jsonl");
    let open = h
        .backend
        .command(Command::OpenSessionAt {
            session: key.clone(),
            source: SessionOpenSource::SavedFile(path.clone()),
            workspace_root: h.project_root.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(open.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::SessionOpened(ref opened))) if opened == &key)
    );
    let history = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: None,
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(history.try_poll().unwrap(), RequestPoll::Ready(Err(ref error)) if error.code == ErrorCode::ReadFailed)
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .summary()
            .session_file
            .as_ref(),
        Some(&path)
    );
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(!path.exists());
    assert!(!h.worker.has_opening_work());
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .summary()
            .workspace_root,
        h.project_root
    );
}

#[test]
fn explicit_pathless_source_is_not_replaced_by_a_discovered_saved_file() {
    let mut h = harness();
    let key = h.session_key("explicit-pathless");
    let (path, bytes) = h.saved_fixture(&key.session.0);
    let discover = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(discover.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::Sessions(ref records))) if records.iter().any(|record| record.key == key && record.summary.session_file.as_ref() == Some(&path)))
    );
    let open = h
        .backend
        .command(Command::OpenSessionAt {
            session: key.clone(),
            source: SessionOpenSource::Pathless,
            workspace_root: h.project_root.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(open.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::SessionOpened(ref opened))) if opened == &key)
    );
    assert!(
        h.worker.state.sessions[&key.session]
            .summary()
            .session_file
            .is_none()
    );
    let history = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: None,
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(history.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::History(ref batch))) if batch.entries.is_empty() && batch.leaf_id.is_none())
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
}

#[test]
fn foreign_scope_and_relative_saved_source_refuse_before_retention() {
    for foreign in [true, false] {
        let mut h = harness();
        let mut key = h.session_key("refused-explicit-source");
        if foreign {
            key.workspace.workspace =
                crate::domain::workspace::WorkspaceId::parse("other").unwrap();
        }
        let command = h
            .backend
            .command(Command::OpenSessionAt {
                session: key.clone(),
                source: SessionOpenSource::SavedFile("relative.jsonl".into()),
                workspace_root: h.project_root.clone(),
            })
            .unwrap();
        h.worker.run_once();
        let expected = if foreign {
            ErrorCode::WrongBackend
        } else {
            ErrorCode::InvalidInput
        };
        assert!(
            matches!(command.try_poll().unwrap(), RequestPoll::Ready(Err(ref error)) if error.code == expected)
        );
        assert!(!h.worker.state.sessions.contains_key(&key.session));
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    }
}

#[test]
fn changed_or_relative_workspace_roots_refuse_before_retention() {
    for relative in [true, false] {
        let mut h = harness();
        let key = h.session_key("refused-root");
        let root = if relative {
            std::path::PathBuf::from(".")
        } else {
            let root = h._dir.path().join("other-project");
            fs::create_dir_all(&root).unwrap();
            root
        };
        let command = h
            .backend
            .command(Command::OpenSessionAt {
                session: key.clone(),
                source: SessionOpenSource::Pathless,
                workspace_root: root,
            })
            .unwrap();
        h.worker.run_once();
        let expected = if relative {
            ErrorCode::InvalidInput
        } else {
            ErrorCode::WrongBackend
        };
        assert!(
            matches!(command.try_poll().unwrap(), RequestPoll::Ready(Err(ref error)) if error.code == expected)
        );
        assert!(!h.worker.state.sessions.contains_key(&key.session));
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    }
}

#[test]
fn close_preparation_refuses_reopened_identity_and_foreign_runtime_before_effects() {
    let mut h = harness();
    let key = h.session_key("observed-close");
    let open = h
        .backend
        .command(Command::OpenSessionAt {
            session: key.clone(),
            source: SessionOpenSource::Pathless,
            workspace_root: h.project_root.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::SessionOpened(_)))
    ));
    let incarnation = h.worker.state.opening.open_epochs[&key.session];
    let preparation = h
        .backend
        .command(Command::PrepareSessionCloseAt {
            session: key.clone(),
            incarnation,
            lease: None,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(CommandResult::SessionClosePrepared {
        token,
        session,
        lease,
    })) = preparation.try_poll().unwrap()
    else {
        panic!("exact preparation");
    };
    assert_eq!(session, key);
    assert!(lease.is_none());
    let commit = h
        .backend
        .command(Command::CommitSessionClose { token })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        commit.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    let reopen = h
        .backend
        .command(Command::OpenSessionAt {
            session: key.clone(),
            source: SessionOpenSource::Pathless,
            workspace_root: h.project_root.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        reopen.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::SessionOpened(_)))
    ));
    let replacement = h.worker.state.opening.open_epochs[&key.session];
    assert!(replacement > incarnation);
    let stale = h
        .backend
        .command(Command::PrepareSessionCloseAt {
            session: key.clone(),
            incarnation,
            lease: None,
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(stale.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleRevision)
    );
    let mut foreign = key.clone();
    foreign.session = crate::domain::SessionId::new("other");
    let bad_lease = minipi_api::identity::RuntimeLease {
        service: h.backend.identity(),
        session: foreign,
        generation: 41,
    };
    let refuse = h
        .backend
        .command(Command::PrepareSessionCloseAt {
            session: key.clone(),
            incarnation: replacement,
            lease: Some(bad_lease),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(refuse.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleGeneration)
    );
    assert!(h.worker.state.session_closes.is_empty());
    assert!(h.worker.state.sessions.contains_key(&key.session));
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
}
