use super::{super::files, *};

/// In-memory connection/actor seam: no connector, store or daemon is started.
#[cfg(test)]
pub(in crate::nsh) struct FilesFixture {
    worker: Worker,
    pub(in crate::nsh) connection: Option<Connection>,
}
#[cfg(test)]
impl FilesFixture {
    pub(in crate::nsh) fn new() -> Self {
        Self::with_list(|path| {
            Ok(if *path == octarium_ui_files::FilesTreePath::Root {
                vec![octarium_ui_files::WorkspaceNode {
                    name: "src".into(),
                    relative_path: "src".into(),
                    is_directory: true,
                    is_symlink: false,
                    size: None,
                    modified: None,
                }]
            } else {
                vec![octarium_ui_files::WorkspaceNode {
                    name: "child".into(),
                    relative_path: "src/child".into(),
                    is_directory: false,
                    is_symlink: false,
                    size: Some(4),
                    modified: None,
                }]
            })
        })
    }
    pub(in crate::nsh) fn with_list(
        list: impl Fn(
            &octarium_ui_files::FilesTreePath,
        ) -> Result<
            Vec<octarium_ui_files::WorkspaceNode>,
            octarium_ui_files::WorkspaceError,
        > + Send
        + 'static,
    ) -> Self {
        let (mut worker, business) = support::worker();
        let scope = files::FilesScope {
            workspace: WorkspaceKey {
                backend: octarium_api::BackendId::parse("mounted-files").unwrap(),
                workspace: octarium_domain::workspace::WorkspaceId::parse("files-fixture").unwrap(),
            },
            request: 3,
            incarnation: 1,
        };
        worker.model.selected = Some(scope.workspace.clone());
        worker.model.files.scope = Some(scope.clone());
        worker.files = Some(
            files::FileBrowser::spawn(scope, "Fixture root".into(), worker.request.clone(), list)
                .unwrap(),
        );
        let connection = Connection {
            editors: worker.editors.clone(),
            files_view: worker.files_view.clone(),
            actions: worker.actions.clone(),
            latest: worker.latest.clone(),
            request: worker.request.clone(),
            stop: worker.stop.clone(),
            edits: worker.edits.clone(),
            applied_edits: worker.applied_edits.clone(),
            edit_sequence: AtomicU64::new(0),
            created_sessions: worker.created_sessions.clone(),
            composing: worker.composing.clone(),
            business,
        };
        Self {
            worker,
            connection: Some(connection),
        }
    }
    pub(in crate::nsh) fn turn(&mut self) -> Model {
        self.worker.commands();
        self.worker.project_files();
        self.worker.model.clone()
    }
}

#[cfg(test)]
#[test]
fn files_pending_directory_read_does_not_stall_connection_commands_or_withdrawal() {
    let (mut worker, business) = support::worker();
    let scope = files::FilesScope {
        workspace: WorkspaceKey {
            backend: octarium_api::BackendId::parse("files-stream").unwrap(),
            workspace: octarium_domain::workspace::WorkspaceId::new(),
        },
        request: 3,
        incarnation: 1,
    };
    let (entered, reading) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    worker.files = Some(
        files::FileBrowser::spawn(
            scope.clone(),
            "root".into(),
            worker.request.clone(),
            move |_| {
                entered.send(()).unwrap();
                gate.recv().unwrap();
                Ok(vec![])
            },
        )
        .unwrap(),
    );
    reading.recv_timeout(Duration::from_secs(1)).unwrap();
    business
        .try_send(Business::Files(files::FilesIntent {
            scope,
            key: octarium_ui_files::TreeProjectionKey::Node(octarium_ui_files::FilesTreePath::Root),
            action: files::FilesAction::Refresh,
        }))
        .unwrap_or_else(|_| panic!("business mailbox"));
    assert!(
        worker.commands(),
        "connection keeps draining business while List is blocked"
    );
    assert!(
        !worker.events().unwrap(),
        "event turn remains available without waiting for Files"
    );
    worker.fail("scripted observation failure".into());
    assert!(worker.files.is_none());
    assert!(worker.model.files.scope.is_none());
    release.send(()).unwrap();
}

#[cfg(test)]
#[test]
fn files_actor_admission_error_survives_unconsumed_projection_and_read_completion_until_scope_withdrawal()
 {
    use files::{FilesAction, FilesIntent};
    use octarium_ui_files::{FilesTreePath, TreeProjectionKey, WorkspaceNode};
    let (entered, reading) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let mut fixture = FilesFixture::with_list(move |_| {
        entered.send(()).unwrap();
        gate.recv().unwrap();
        Ok(vec![WorkspaceNode {
            name: "listed".into(),
            relative_path: "listed".into(),
            is_directory: false,
            is_symlink: false,
            size: None,
            modified: None,
        }])
    });
    reading.recv_timeout(Duration::from_secs(1)).unwrap();
    let scope = fixture.worker.model.files.scope.clone().unwrap();
    let intent = |action| FilesIntent {
        scope: scope.clone(),
        key: TreeProjectionKey::Node(FilesTreePath::Root),
        action,
    };
    // Actor is blocked inside its first List, with its loading projection unconsumed.
    for _ in 0..16 {
        fixture
            .worker
            .files
            .as_ref()
            .unwrap()
            .submit(intent(FilesAction::Expand))
            .unwrap();
    }
    let connection = fixture.connection.take().unwrap();
    connection.files(intent(FilesAction::Refresh)).unwrap();
    fixture.turn();
    fixture.worker.publish();
    let first = connection.take().unwrap();
    assert!(
        connection.take_files() == Some(first.files.clone()),
        "passive UI mirror must retain the same admission diagnostic"
    );
    assert!(
        first.files.loading.is_some(),
        "same turn consumed the earlier loading projection"
    );
    let refusal = first
        .files
        .error
        .expect("actor admission refusal must survive the same turn's projection");
    assert!(refusal.contains("not admitted"));
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        fixture.turn();
        fixture.worker.publish();
        let model = connection.take().unwrap();
        assert!(
            connection.take_files() == Some(model.files.clone()),
            "passive mirror cannot race actor projection or erase refusal"
        );
        assert_eq!(
            model.files.error.as_ref(),
            Some(&refusal),
            "read progress is not admission acknowledgment"
        );
        if model.files.tree.as_ref().is_some_and(|root| {
            root.children
                .first()
                .is_some_and(|row| row.name == "listed")
        }) && model.files.loading.is_none()
        {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    assert!(
        fixture.worker.files_admission_error.is_some(),
        "refusal still retained at withdrawal"
    );
    // Withdrawal plus a new incarnation of the same workspace cannot inherit it.
    fixture.worker.withdraw_files();
    let replacement = files::FilesScope {
        incarnation: scope.incarnation + 1,
        ..scope.clone()
    };
    fixture.worker.model.files.scope = Some(replacement.clone());
    fixture.worker.files = Some(
        files::FileBrowser::spawn(
            replacement.clone(),
            "replacement".into(),
            fixture.worker.request.clone(),
            |_| Ok(vec![]),
        )
        .unwrap(),
    );
    connection.files(intent(FilesAction::Refresh)).unwrap(); // old incarnation, same request/path
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let model = fixture.turn();
        assert!(
            model.files.error.is_none(),
            "old-scope refusal must not contaminate replacement"
        );
        if model.files.tree.is_some() {
            assert_eq!(model.files.scope, Some(replacement));
            break;
        }
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
}

#[cfg(test)]
#[test]
fn files_admission_error_clears_only_on_explicit_current_scope_interaction() {
    use files::{FilesAction, FilesIntent};
    use octarium_ui_files::{FilesTreePath, TreeProjectionKey};
    let mut fixture = FilesFixture::new();
    let scope = fixture.worker.model.files.scope.clone().unwrap();
    let connection = fixture.connection.take().unwrap();
    fixture.worker.files_admission_error = Some((scope.clone(), "previous refusal".into()));
    fixture.worker.project_files();
    assert_eq!(
        fixture.worker.model.files.error.as_deref(),
        Some("previous refusal")
    );
    connection
        .files(FilesIntent {
            scope: files::FilesScope {
                incarnation: scope.incarnation + 1,
                ..scope.clone()
            },
            key: TreeProjectionKey::Node(FilesTreePath::Root),
            action: FilesAction::Expand,
        })
        .unwrap();
    assert_eq!(
        fixture.turn().files.error.as_deref(),
        Some("previous refusal"),
        "foreign interaction cannot acknowledge it"
    );
    connection
        .files(FilesIntent {
            scope,
            key: TreeProjectionKey::Node(FilesTreePath::Root),
            action: FilesAction::Expand,
        })
        .unwrap();
    assert!(fixture.turn().files.error.is_none());
    assert!(fixture.worker.files_admission_error.is_none());
}

#[test]
fn files_passive_mirror_is_nonblocking_and_fenced_on_reconnect_and_stop() {
    let mut fixture = FilesFixture::new();
    let connection = fixture.connection.take().unwrap();
    fixture.worker.publish();
    let expected = fixture.worker.model.files.clone();
    let guard = connection.files_view.lock().unwrap();
    assert!(
        connection.take_files().is_none(),
        "UI never waits on a mirror lock"
    );
    drop(guard);
    assert!(connection.take_files() == Some(expected));
    fixture.worker.publish();
    connection.reconnect().unwrap();
    assert!(
        connection.take_files().is_none(),
        "old request is not current"
    );
    // Even an old worker publish cannot refill the mirror after replacement.
    fixture.worker.publish();
    assert!(connection.take_files().is_none());
    connection.stop.store(true, Ordering::Release);
    assert!(connection.take_files().is_none());
}
