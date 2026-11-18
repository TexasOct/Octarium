use super::*;

struct Catalog(octarium_agents::test_support::Fake);
impl octarium_agent_protocol::AgentCatalog for Catalog {
    fn validate_history_identity(
        &self,
        _: &octarium_agent_protocol::NativeSessionIdentity,
    ) -> Result<(), octarium_agent_protocol::AgentCatalogError> {
        Ok(())
    }
    fn read_captured(
        &self,
        _: &Path,
        _: &SessionId,
        _: &octarium_agent_protocol::NativeSessionRef,
        _: &[u8],
    ) -> Result<octarium_agent_protocol::CapturedHistory, octarium_agent_protocol::AgentCatalogError>
    {
        Err(octarium_agent_protocol::AgentCatalogError::Unsupported)
    }
    fn storage_root(
        &self,
        workspace: &Path,
    ) -> Result<PathBuf, octarium_agent_protocol::AgentCatalogError> {
        self.0.storage_root(workspace)
    }
    fn saved_sessions(
        &self,
        workspace: &Path,
        storage: &Path,
    ) -> Result<
        Vec<octarium_agent_protocol::SavedSession>,
        octarium_agent_protocol::AgentCatalogError,
    > {
        self.0.saved_sessions(workspace, storage)
    }
    fn model_catalog(
        &self,
        workspace: &Path,
    ) -> Result<octarium_agent_protocol::ModelCatalog, octarium_agent_protocol::AgentCatalogError>
    {
        self.0.model_catalog(workspace)
    }
    fn open_saved(
        &self,
        workspace: &Path,
        expected: &SessionId,
        native: &octarium_agent_protocol::NativeSessionRef,
    ) -> Result<octarium_agent_protocol::SavedOpening, octarium_agent_protocol::AgentCatalogError>
    {
        self.0.open_saved(workspace, expected, native)
    }
    fn confirmed_identity(
        &self,
        local: &SessionId,
    ) -> Option<octarium_agent_protocol::NativeSessionIdentity> {
        Some(octarium_agent_protocol::NativeSessionIdentity::new(
            local.clone(),
            octarium_agent_protocol::NativeSessionRef::opaque("generic", &local.0),
        ))
    }
    fn open_history_pages(
        &self,
        workspace: &Path,
        identity: &octarium_agent_protocol::NativeSessionIdentity,
        limits: octarium_agent_protocol::HistoryOpenLimits,
    ) -> Result<
        Box<dyn octarium_agent_protocol::HistoryPageSource>,
        octarium_agent_protocol::HistoryPageError,
    > {
        self.0.open_history_pages(workspace, identity, limits)
    }
}
fn opened() -> Harness {
    let trace = Arc::new(octarium_agents::test_support::Trace::default());
    let catalog = Arc::new(Catalog(octarium_agents::test_support::Fake {
        key: "generic",
        saved: vec![SessionId::new("saved")],
        trace,
    }));
    let mut h = harness_with_catalog_policy(None, None, None, Some(catalog));
    let open = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("saved"),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    h
}
fn run_jobs(h: &mut Harness) {
    for job in std::mem::take(&mut *h.jobs.lock().unwrap()) {
        job();
    }
    h.worker.inner.pump();
}
#[test]
fn native_page_is_async_and_does_not_attach_runtime() {
    let mut h = opened();
    let key = h.session_key("saved");
    let read = h
        .backend
        .query(Query::SessionHistoryPage {
            session: key.clone(),
            before: None,
            anchor: None,
        })
        .unwrap();
    h.worker.inner.run_once();
    let pending = read.try_poll().unwrap();
    assert!(matches!(pending, RequestPoll::Pending), "{pending:?}");
    run_jobs(&mut h);
    let RequestPoll::Ready(Ok(QueryResult::SessionHistoryPage(page))) = read.try_poll().unwrap()
    else {
        panic!("page did not complete");
    };
    assert_eq!(page.session, key);
    assert!(page.entries.is_empty() && page.next_older.is_none());
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
}
#[test]
fn completed_but_unclaimed_pages_still_hold_admission_capacity() {
    let mut h = opened();
    for _ in 0..4 {
        let request = h
            .backend
            .query(Query::SessionHistoryPage {
                session: h.session_key("saved"),
                before: None,
                anchor: None,
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(request.try_poll().unwrap(), RequestPoll::Pending));
        // Complete IO but deliberately do not pump/adopt the result channel.
        for job in std::mem::take(&mut *h.jobs.lock().unwrap()) {
            job();
        }
    }
    let fifth = h
        .backend
        .query(Query::SessionHistoryPage {
            session: h.session_key("saved"),
            before: None,
            anchor: None,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(fifth.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::QueueFull)
    );
    run_jobs(&mut h);
    let next = h
        .backend
        .query(Query::SessionHistoryPage {
            session: h.session_key("saved"),
            before: None,
            anchor: None,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(next.try_poll().unwrap(), RequestPoll::Pending));
    run_jobs(&mut h);
    assert!(matches!(
        next.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::SessionHistoryPage(_)))
    ));
}
#[test]
fn pi_saved_pages_preserve_all_records_without_attaching_or_modifying_source() {
    use octarium_agent_protocol::{
        AgentKey, AgentRegistry, NativeSessionIdentity, NativeSessionRef,
    };
    use octarium_agents::AgentDirectory;
    use octarium_store::persistence::SessionBinding;

    let h = harness();
    let key = h.session_key("pi-paged");
    let (path, _) = h.saved_fixture(&key.session.0);
    let records: Vec<_> = (0usize..1068)
        .map(|index| {
            serde_json::json!({
                "type": "message", "id": format!("entry-{index}"),
                "parentId": index.checked_sub(1usize).map(|previous| format!("entry-{previous}")),
                "message": {"role": "user", "content": format!("saved 雪 {index}")}
            })
        })
        .collect();
    let header = serde_json::json!({"type":"session", "version":3, "id":key.session.0, "cwd":h.project_root});
    let bytes = std::iter::once(&header)
        .chain(records.iter())
        .map(|value| format!("{value}\n"))
        .collect::<String>()
        .into_bytes();
    fs::write(&path, &bytes).unwrap();
    let registry = h.worker.state.services.registry.clone();
    let mut agents = AgentRegistry::new();
    let mut pi = octarium_pi::test_support::registration();
    pi.catalog = Some(Arc::new(
        octarium_pi::agent::catalog::PiCatalog::with_model_reader(Arc::new(|_| {
            Ok(local_catalog("a"))
        })),
    ));
    agents.register(pi).unwrap();
    let directory = AgentDirectory::new(agents, AgentKey::new("pi"))
        .unwrap()
        .scoped(registry.clone(), h.workspace.clone());
    directory.bind(&key.session).unwrap();
    registry
        .confirm_session_binding(SessionBinding::new(
            key.session.clone(),
            h.workspace.workspace.clone(),
            AgentKey::new("pi"),
            NativeSessionIdentity::new(key.session.clone(), NativeSessionRef::file(&path)),
        ))
        .unwrap();
    let catalog = directory.composite_catalog();
    let runtime = RuntimeService::with_catalog_runtime(
        super::super::allocate_service_id(h.workspace.backend.clone()),
        FakeRuntime {
            trace: h.trace.clone(),
            ..Default::default()
        },
        WorkerSpawner::queued(h.jobs.clone()),
        h._dir.path().join("sessions"),
        catalog,
    )
    .with_agent_directory(Some(Arc::new(directory)))
    .with_opening_executor(WorkerSpawner::queued(h.jobs.clone()));
    let files = FileServiceAdapter::new(
        WorkspaceService::for_workspace(&h.project_root, h.workspace.workspace.clone()).unwrap(),
        h.workspace.clone(),
    );
    let config = LocalBackendConfig {
        backend_id: h.workspace.backend.clone(),
        workspace: h.workspace.clone(),
        capabilities: h.backend.capabilities(),
        offline_reader: Arc::new(|_| Ok(read_test_offline_settings())),
    };
    let (backend, inner) = LocalBackend::new(config, runtime, files, registry);
    let mut worker = FixtureWorker {
        inner,
        jobs: h.jobs.clone(),
    };
    let open = backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    worker.run_once();
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let mut before = None;
    let mut all = Vec::new();
    let mut view = None;
    let mut pages = 0;
    let mut page_lengths = Vec::new();
    loop {
        let read = backend
            .query(Query::SessionHistoryPage {
                session: key.clone(),
                before,
                anchor: None,
            })
            .unwrap();
        worker.inner.run_once();
        assert!(matches!(read.try_poll().unwrap(), RequestPoll::Pending));
        for job in std::mem::take(&mut *h.jobs.lock().unwrap()) {
            job();
        }
        worker.inner.pump();
        let actual = read.try_poll().unwrap();
        let RequestPoll::Ready(Ok(QueryResult::SessionHistoryPage(page))) = actual else {
            panic!("page failed: {actual:?}");
        };
        assert_eq!(page.session, key);
        assert_eq!(page.service, backend.identity());
        assert!(page.incarnation > 0);
        assert!(
            page.entries.len() <= 512
                && page.source_bytes <= 512 * 1024
                && page.scanned_bytes <= 2 * 1024 * 1024
        );
        if let Some(expected) = &view {
            assert_eq!(&page.view, expected);
        } else {
            view = Some(page.view.clone());
        }
        all.splice(
            0..0,
            page.entries.iter().map(|entry| entry.meta.raw.clone()),
        );
        page_lengths.push(page.entries.len());
        pages += 1;
        before = page.next_older.clone();
        if before.is_none() {
            break;
        }
    }
    assert_eq!(pages, 3);
    assert_eq!(page_lengths, [512, 512, 44]);
    assert_eq!(all, records);
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(h.trace.lock().unwrap().start_calls, 0);
    assert!(h.trace.lock().unwrap().commands.is_empty());
    backend.begin_retirement().unwrap();
    worker.inner.begin_retirement();
    assert!(
        !worker.inner.finish_retirement().unwrap(),
        "reader cleanup must be accounted before retirement finishes"
    );
    assert!(!h.jobs.lock().unwrap().is_empty());
    for job in std::mem::take(&mut *h.jobs.lock().unwrap()) {
        job();
    }
    worker.inner.pump();
    assert!(worker.inner.finish_retirement().unwrap());
}

#[test]
fn late_page_cannot_cross_incarnation_and_retirement() {
    for retiring in [false, true] {
        let mut h = opened();
        let key = h.session_key("saved");
        let read = h
            .backend
            .query(Query::SessionHistoryPage {
                session: key.clone(),
                before: None,
                anchor: None,
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(read.try_poll().unwrap(), RequestPoll::Pending));
        if retiring {
            h.worker.inner.begin_retirement();
        } else {
            *h.worker
                .state
                .sessions
                .opening
                .open_epochs
                .get_mut(&key.session)
                .unwrap() += 1;
        }
        run_jobs(&mut h);
        assert!(matches!(
            read.try_poll().unwrap(),
            RequestPoll::Ready(Err(_))
        ));
    }
}
