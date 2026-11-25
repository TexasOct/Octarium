use octarium_agent_protocol::{HistoryCursorScope, HistoryPage, NativeSessionRef};
use octarium_api::identity::{BackendId, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};

use super::*;

struct Source(HistoryCursorScope);
impl HistoryPageSource for Source {
    fn read(
        &mut self,
        before: Option<&HistoryContinuation>,
        _: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError> {
        if let Some(cursor) = before {
            self.0.resolve(cursor)?;
        }
        Ok(HistoryPage::new(
            Vec::new(),
            if before.is_none() {
                Some(self.0.continuation(b"older")?)
            } else {
                None
            },
            0,
            0,
        ))
    }
}
fn setup() -> (ServiceId, Fence) {
    let backend = BackendId::parse("pages".to_owned()).unwrap();
    (
        ServiceId {
            backend: backend.clone(),
            epoch: 1,
        },
        Fence {
            bookmark: None,
            key: SessionKey {
                workspace: WorkspaceKey {
                    backend,
                    workspace: WorkspaceId::parse("workspace").unwrap(),
                },
                session: SessionId("local".into()),
            },
            incarnation: 1,
            authority: None,
            connection: None,
            native: NativeSessionIdentity::new(
                SessionId("native".into()),
                NativeSessionRef::file("unused"),
            ),
        },
    )
}
fn open(_: HistoryOpenLimits) -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
    Ok(Box::new(Source(HistoryCursorScope::new())))
}
#[test]
fn opaque_continuation_is_scoped_and_expires_without_caching_payloads() {
    let readers = PageReaders::default();
    let (service, fence) = setup();
    let page = readers
        .admit(
            service.clone(),
            fence.clone(),
            None,
            PageAnchor::Hint(None),
            Instant::now(),
        )
        .unwrap()
        .read(open)
        .unwrap();
    let token = page.next_older.unwrap();
    let older = readers
        .admit(
            service.clone(),
            fence.clone(),
            Some(&token),
            PageAnchor::Hint(None),
            Instant::now(),
        )
        .unwrap()
        .read(|_| panic!("reuse reader"))
        .unwrap();
    assert!(older.next_older.is_none());
    let mut foreign = fence.clone();
    foreign.incarnation += 1;
    assert!(
        readers
            .admit(
                service.clone(),
                foreign,
                Some(&token),
                PageAnchor::Hint(None),
                Instant::now()
            )
            .is_err()
    );
    let mut foreign = service.clone();
    foreign.epoch += 1;
    assert!(
        readers
            .admit(
                foreign,
                fence.clone(),
                Some(&token),
                PageAnchor::Hint(None),
                Instant::now()
            )
            .is_err()
    );
    drop(readers.take_cleanup(Instant::now() + TTL, false));
    assert!(
        readers
            .admit(
                service,
                fence,
                Some(&token),
                PageAnchor::Hint(None),
                Instant::now()
            )
            .is_err()
    );
}
#[test]
fn job_reservations_are_bounded_and_returned_on_drop() {
    let readers = PageReaders::default();
    let (service, fence) = setup();
    let jobs: Vec<_> = (0..JOBS)
        .map(|_| {
            readers
                .admit(
                    service.clone(),
                    fence.clone(),
                    None,
                    PageAnchor::Hint(None),
                    Instant::now(),
                )
                .unwrap()
        })
        .collect();
    assert_eq!(
        readers
            .admit(
                service.clone(),
                fence.clone(),
                None,
                PageAnchor::Hint(None),
                Instant::now()
            )
            .err()
            .unwrap()
            .error
            .code,
        ErrorCode::QueueFull
    );
    drop(jobs);
    assert!(
        readers
            .admit(service, fence, None, PageAnchor::Hint(None), Instant::now())
            .is_ok()
    );
}
#[test]
fn view_and_cursor_retention_are_count_bounded() {
    let readers = PageReaders::default();
    let (service, fence) = setup();
    for _ in 0..VIEWS + 2 {
        readers
            .admit(
                service.clone(),
                fence.clone(),
                None,
                PageAnchor::Hint(None),
                Instant::now(),
            )
            .unwrap()
            .read(open)
            .unwrap();
    }
    assert_eq!(readers.0.lock().unwrap().views.len(), VIEWS);
    struct Repeating(HistoryCursorScope);
    impl HistoryPageSource for Repeating {
        fn read(
            &mut self,
            _: Option<&HistoryContinuation>,
            _: HistoryPageLimits,
        ) -> Result<HistoryPage, HistoryPageError> {
            Ok(HistoryPage::new(
                Vec::new(),
                Some(self.0.continuation(b"next")?),
                0,
                0,
            ))
        }
    }
    let first = readers
        .admit(
            service.clone(),
            fence.clone(),
            None,
            PageAnchor::Hint(None),
            Instant::now(),
        )
        .unwrap()
        .read(|_| Ok(Box::new(Repeating(HistoryCursorScope::new()))))
        .unwrap();
    let first_token = first.next_older.unwrap();
    let mut token = first_token.clone();
    for _ in 0..CURSORS + 2 {
        token = readers
            .admit(
                service.clone(),
                fence.clone(),
                Some(&token),
                PageAnchor::Hint(None),
                Instant::now(),
            )
            .unwrap()
            .read(|_| panic!("existing reader"))
            .unwrap()
            .next_older
            .unwrap();
    }
    assert!(
        readers
            .admit(
                service,
                fence,
                Some(&first_token),
                PageAnchor::Hint(None),
                Instant::now()
            )
            .unwrap()
            .read(|_| panic!("existing reader"))
            .is_err()
    );
    assert!(
        readers.0.lock().unwrap().views.values().all(|slot| slot
            .reader
            .lock()
            .unwrap()
            .cursors
            .len()
            <= CURSORS)
    );
}
#[test]
fn in_use_reader_survives_expiration_and_refreshes_after_io() {
    let readers = PageReaders::default();
    let (service, fence) = setup();
    let page = readers
        .admit(
            service.clone(),
            fence.clone(),
            None,
            PageAnchor::Hint(None),
            Instant::now(),
        )
        .unwrap()
        .read(open)
        .unwrap();
    let token = page.next_older.unwrap();
    let reader = readers
        .0
        .lock()
        .unwrap()
        .views
        .values()
        .next()
        .unwrap()
        .reader
        .clone();
    let before = Instant::now();
    readers
        .0
        .lock()
        .unwrap()
        .views
        .values_mut()
        .next()
        .unwrap()
        .touched = before - TTL - Duration::from_secs(1);
    // A worker still owns this Arc: no cleanup or count eviction can destroy it.
    assert!(readers.take_cleanup(before, false).is_none());
    readers
        .0
        .lock()
        .unwrap()
        .views
        .values_mut()
        .next()
        .unwrap()
        .touched = before;
    readers
        .admit(service, fence, Some(&token), PageAnchor::Hint(None), before)
        .unwrap()
        .read(|_| panic!("existing reader"))
        .unwrap();
    assert!(
        readers
            .0
            .lock()
            .unwrap()
            .views
            .values()
            .next()
            .unwrap()
            .touched
            >= before
    );
    drop(reader);
}
#[test]
fn retirement_waits_for_registry_drain_and_cleanup_admission() {
    let readers = PageReaders::default();
    let (service, fence) = setup();
    assert!(readers.retirement_ready().unwrap());
    readers
        .admit(service, fence, None, PageAnchor::Hint(None), Instant::now())
        .unwrap()
        .read(open)
        .unwrap();
    assert!(!readers.retirement_ready().unwrap());
    let lock = readers.0.lock().unwrap();
    assert!(readers.take_cleanup(Instant::now(), true).is_none());
    assert_eq!(
        readers.retirement_ready().unwrap_err().code,
        ErrorCode::Busy
    );
    drop(lock);
    // No producer was admitted during contention. Still not ready to drop.
    assert!(!readers.retirement_ready().unwrap());
    let cleanup = readers.take_cleanup(Instant::now(), true).unwrap();
    assert!(!readers.retirement_ready().unwrap());
    std::thread::spawn(move || drop(cleanup)).join().unwrap();
    assert!(readers.retirement_ready().unwrap());
}

#[test]
fn cleanup_detaches_without_running_adapter_drop_under_registry_or_worker() {
    struct CheckDrop(PageReaders, std::sync::mpsc::Sender<std::thread::ThreadId>);
    impl HistoryPageSource for CheckDrop {
        fn read(
            &mut self,
            _: Option<&HistoryContinuation>,
            _: HistoryPageLimits,
        ) -> Result<HistoryPage, HistoryPageError> {
            Ok(HistoryPage::new(Vec::new(), None, 0, 0))
        }
    }
    impl Drop for CheckDrop {
        fn drop(&mut self) {
            assert!(
                self.0.0.try_lock().is_ok(),
                "adapter drop held the registry lock"
            );
            self.1.send(std::thread::current().id()).unwrap();
        }
    }
    let readers = PageReaders::default();
    let (service, fence) = setup();
    let (tx, rx) = std::sync::mpsc::channel();
    readers
        .admit(service, fence, None, PageAnchor::Hint(None), Instant::now())
        .unwrap()
        .read(|_| Ok(Box::new(CheckDrop(readers.clone(), tx))))
        .unwrap();
    let cleanup = readers.take_cleanup(Instant::now() + TTL, false).unwrap();
    assert!(rx.try_recv().is_err());
    let worker = std::thread::current().id();
    std::thread::spawn(move || drop(cleanup)).join().unwrap();
    assert_ne!(rx.recv().unwrap(), worker);
}

#[derive(Clone, Copy)]
enum Anchor {
    Resolves,
    Missing,
    Unsupported,
}
struct Anchored {
    calls: Arc<Mutex<Vec<String>>>,
    anchor: Anchor,
}
impl HistoryPageSource for Anchored {
    fn read(
        &mut self,
        before: Option<&HistoryContinuation>,
        _: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("read:{}", before.is_some()));
        Ok(HistoryPage::new(Vec::new(), None, 0, 0))
    }
    fn read_tail_before(
        &mut self,
        anchor: &str,
        _: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError> {
        self.calls.lock().unwrap().push(format!("anchor:{anchor}"));
        match self.anchor {
            Anchor::Resolves => Ok(HistoryPage::new(Vec::new(), None, 0, 0)),
            Anchor::Missing => Err(HistoryPageError::AnchorNotFound),
            Anchor::Unsupported => Err(HistoryPageError::Catalog(AgentCatalogError::Unsupported)),
        }
    }
}
/// Admits and runs one tail page with `anchor`, returning the adapter's call log.
fn anchored_tail(mode: Anchor, anchor: Option<&str>) -> Vec<String> {
    let (service, fence) = setup();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let readers = PageReaders::default();
    let job = readers
        .admit(
            service,
            fence,
            None,
            PageAnchor::Hint(anchor),
            Instant::now(),
        )
        .unwrap();
    let source_calls = calls.clone();
    assert!(
        job.read(move |_| {
            Ok(Box::new(Anchored {
                calls: source_calls,
                anchor: mode,
            }))
        })
        .is_ok()
    );
    calls.lock().unwrap().clone()
}
#[test]
fn anchor_positions_the_tail_without_reading_from_eof() {
    assert_eq!(anchored_tail(Anchor::Resolves, Some("e6")), ["anchor:e6"]);
}
#[test]
fn unplaceable_anchor_degrades_to_the_eof_tail() {
    for mode in [Anchor::Missing, Anchor::Unsupported] {
        assert_eq!(anchored_tail(mode, Some("e6")), ["anchor:e6", "read:false"]);
    }
}
#[test]
fn unplaceable_strict_anchor_never_reads_from_eof() {
    for (mode, code) in [
        (Anchor::Missing, ErrorCode::NotFound),
        (Anchor::Unsupported, ErrorCode::Unsupported),
    ] {
        let (service, fence) = setup();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let source_calls = calls.clone();
        let job = PageReaders::default()
            .admit(
                service,
                fence,
                None,
                PageAnchor::Required(Some("e6")),
                Instant::now(),
            )
            .unwrap();
        let error = job
            .read(move |_| {
                Ok(Box::new(Anchored {
                    calls: source_calls,
                    anchor: mode,
                }))
            })
            .unwrap_err();
        assert_eq!(error.code, code);
        assert_eq!(*calls.lock().unwrap(), ["anchor:e6"]);
    }
}

#[test]
fn malformed_strict_anchor_is_rejected_before_admission() {
    let readers = PageReaders::default();
    let oversized = "a".repeat(ANCHOR_LIMIT + 1);
    for (before, anchor) in [
        (None, None),
        (None, Some("")),
        (None, Some(oversized.as_str())),
        (Some("cursor"), Some("e6")),
    ] {
        let (service, fence) = setup();
        let error = readers
            .admit(
                service,
                fence,
                before,
                PageAnchor::Required(anchor),
                Instant::now(),
            )
            .err()
            .expect("malformed strict read");
        assert_eq!(error.error.code, ErrorCode::InvalidInput);
    }
}

#[test]
fn history_logs_fallback_and_result_without_native_identifiers() {
    let (service, fence) = setup();
    let directory = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(directory.path())
            .unwrap()
            .with_stderr(false)
            .with_filter("warn,octarium=info")
            .unwrap(),
    )
    .unwrap();
    let logger = guard.logger();
    let private_anchor = "private-native-anchor-canary";
    let readers = PageReaders::default();
    let page = readers
        .admit(
            service,
            fence,
            None,
            PageAnchor::Hint(Some(private_anchor)),
            Instant::now(),
        )
        .unwrap()
        .read_logged(
            |_| {
                Ok(Box::new(Anchored {
                    calls: Arc::default(),
                    anchor: Anchor::Missing,
                }))
            },
            None::<fn(HistoryIndexLimits) -> _>,
            Some(&logger),
            42,
        )
        .unwrap();
    assert!(page.next_older.is_none());
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());

    let fields = std::fs::read_dir(logger.directory().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .map(|path| std::fs::read_to_string(path).unwrap())
        .flat_map(|text| {
            assert!(!text.contains(private_anchor));
            text.lines()
                .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                .filter(|record| record["event"] == "history.page.read")
                .map(|record| record["fields"].clone())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0]["stage"], "anchor_fallback");
    assert_eq!(fields[0]["cause"], "anchor_not_found");
    assert_eq!(fields[0]["backend_sequence"], 42);
    assert_eq!(fields[1]["stage"], "complete");
    assert_eq!(fields[1]["backend_sequence"], 42);
    assert_eq!(fields[1]["has_older"], false);
}

#[test]
fn oversized_or_empty_anchor_is_ignored_as_a_hint() {
    let long = "x".repeat(ANCHOR_LIMIT + 1);
    assert_eq!(anchored_tail(Anchor::Resolves, Some(&long)), ["read:false"]);
    assert_eq!(anchored_tail(Anchor::Resolves, Some("")), ["read:false"]);
    assert_eq!(anchored_tail(Anchor::Resolves, None), ["read:false"]);
}

struct IndexedFixture {
    stale: Arc<std::sync::atomic::AtomicBool>,
    cursors: HistoryCursorScope,
}
impl HistoryPageSource for IndexedFixture {
    fn validate_view(&self) -> Result<(), HistoryPageError> {
        if self.stale.load(std::sync::atomic::Ordering::Relaxed) {
            Err(HistoryPageError::ResetRequired)
        } else {
            Ok(())
        }
    }

    fn read(
        &mut self,
        before: Option<&HistoryContinuation>,
        _: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError> {
        self.validate_view()?;
        if let Some(cursor) = before {
            self.cursors.resolve(cursor)?;
        }
        let entry = octarium_domain::session::history::SessionEntry {
            meta: octarium_domain::session::history::EntryMeta::without_raw(
                Some("target".into()),
                None,
                None,
            ),
            kind: octarium_domain::session::history::SessionEntryKind::Label,
        };
        Ok(HistoryPage::new(
            vec![entry],
            Some(self.cursors.continuation(b"older")?),
            1,
            1,
        ))
    }
}

fn indexed_bookmark_job(readers: &PageReaders, service: &ServiceId, fence: &Fence) -> ReadJob {
    let mut job = readers
        .admit(
            service.clone(),
            fence.clone(),
            None,
            PageAnchor::Hint(None),
            Instant::now(),
        )
        .unwrap();
    job.required_entry = Some("target".into());
    job
}

#[test]
fn fresh_bookmarks_reuse_an_index_but_old_continuations_never_rebuild_it() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let (service, fence) = setup();
    let readers = PageReaders::default();
    let stale = Arc::new(AtomicBool::new(false));
    let make_index = |_| -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
        Ok(Box::new(IndexedFixture {
            stale: stale.clone(),
            cursors: HistoryCursorScope::new(),
        }))
    };
    let first = indexed_bookmark_job(&readers, &service, &fence)
        .read_logged(|_| panic!("not a regular read"), Some(make_index), None, 0)
        .unwrap();
    let again = indexed_bookmark_job(&readers, &service, &fence)
        .read_logged(
            |_| panic!("not a regular read"),
            Some(|_| panic!("reuse the index")),
            None,
            0,
        )
        .unwrap();
    assert_eq!(first.view, again.view);
    let cursor = first.next_older.unwrap();
    stale.store(true, Ordering::Relaxed);
    let older = readers
        .admit(
            service.clone(),
            fence.clone(),
            Some(&cursor),
            PageAnchor::Hint(None),
            Instant::now(),
        )
        .unwrap();
    assert_eq!(
        older
            .read(|_| panic!("a cursor cannot open a new source"))
            .unwrap_err()
            .code,
        ErrorCode::HistoryResetRequired
    );

    let fresh = indexed_bookmark_job(&readers, &service, &fence)
        .read_logged(
            |_| panic!("not a regular read"),
            Some(
                |_| -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
                    Ok(Box::new(IndexedFixture {
                        stale: Arc::default(),
                        cursors: HistoryCursorScope::new(),
                    }))
                },
            ),
            None,
            0,
        )
        .unwrap();
    assert_ne!(fresh.view, first.view);
    assert!(
        readers
            .admit(
                service,
                fence,
                Some(&cursor),
                PageAnchor::Hint(None),
                Instant::now()
            )
            .is_err()
    );
    assert!(!readers.retirement_ready().unwrap());
    let cleanup = readers.take_cleanup(Instant::now() + TTL, false).unwrap();
    assert!(!readers.retirement_ready().unwrap());
    drop(cleanup);
    assert!(readers.retirement_ready().unwrap());
}

#[test]
fn index_retention_evicts_only_an_idle_view_and_never_reuses_its_cursor() {
    let (service, mut fence) = setup();
    let readers = PageReaders::default();
    let make_index = |_| -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
        Ok(Box::new(IndexedFixture {
            stale: Arc::default(),
            cursors: HistoryCursorScope::new(),
        }))
    };
    let around = |fence: &Fence| {
        indexed_bookmark_job(&readers, &service, fence).read_logged(
            |_| panic!("not a regular read"),
            Some(make_index),
            None,
            0,
        )
    };
    let first = around(&fence).unwrap();
    let old_fence = fence.clone();
    let old_cursor = first.next_older.unwrap();
    let old_id = first
        .view
        .rsplit('-')
        .next()
        .unwrap()
        .parse::<u64>()
        .unwrap();
    let held = readers.0.lock().unwrap().views[&old_id].reader.clone();
    fence.key.session = SessionId::new("second");
    let second = around(&fence).unwrap();
    let second_fence = fence.clone();
    fence.key.session = SessionId::new("third");
    assert!(around(&fence).is_ok());
    assert!(
        readers
            .admit(
                service.clone(),
                old_fence,
                Some(&old_cursor),
                PageAnchor::Hint(None),
                Instant::now()
            )
            .is_ok()
    );
    assert_eq!(
        readers
            .admit(
                service,
                second_fence,
                second.next_older.as_deref(),
                PageAnchor::Hint(None),
                Instant::now()
            )
            .err()
            .unwrap()
            .error
            .code,
        ErrorCode::HistoryResetRequired,
    );
    assert_eq!(readers.0.lock().unwrap().views.len(), INDEX_VIEWS);
    drop(held);
}

#[test]
fn index_build_is_single_flight_and_refusal_keeps_strict_lookup() {
    let (service, fence) = setup();
    let readers = PageReaders::default();
    let first = indexed_bookmark_job(&readers, &service, &fence);
    let second = indexed_bookmark_job(&readers, &service, &fence);
    let page = first
        .read_logged(
            |_| -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
                Ok(Box::new(IndexedFixture {
                    stale: Arc::default(),
                    cursors: HistoryCursorScope::new(),
                }))
            },
            Some(|limits: HistoryIndexLimits| {
                assert_eq!(limits.source_bytes(), INDEX_BYTES);
                assert_eq!(limits.records(), INDEX_RECORDS);
                let refused = second
                    .read_logged(
                        |_| panic!("not a regular read"),
                        Some(|_| panic!("a build is already in progress")),
                        None,
                        0,
                    )
                    .unwrap_err();
                assert_eq!(refused.code, ErrorCode::Busy);
                Err(HistoryPageError::ScanLimit)
            }),
            None,
            0,
        )
        .unwrap();
    assert_eq!(page.entries[0].meta.id.as_deref(), Some("target"));
    let state = readers.0.lock().unwrap();
    assert!(state.index_builds.is_empty());
    assert!(state.indexes.is_empty());
}

#[test]
fn cold_pins_do_not_exhaust_bookmark_index_views_or_block_sibling_sessions() {
    struct ColdFixture;
    impl HistoryPageSource for ColdFixture {
        fn validate_view(&self) -> Result<(), HistoryPageError> {
            Ok(())
        }
        fn read(
            &mut self,
            _: Option<&HistoryContinuation>,
            _: HistoryPageLimits,
        ) -> Result<HistoryPage, HistoryPageError> {
            unreachable!()
        }
        fn saved_window(
            &mut self,
            _: HistoryPageLimits,
        ) -> Result<Option<octarium_agent_protocol::SavedHistoryWindow>, HistoryPageError> {
            Ok(Some(octarium_agent_protocol::SavedHistoryWindow {
                entries: vec![],
                leaf_id: "leaf".into(),
                canonical_messages: vec![],
                omitted_entries: 0,
                omitted_timeline_items: 0,
                context_tokens_before: None,
                first_message: None,
                name_update: None,
                selection: Default::default(),
                observation: Default::default(),
            }))
        }
    }

    let (service, mut fence) = setup();
    let readers = PageReaders::default();
    let make_cold =
        |_| -> Result<Box<dyn HistoryPageSource>, HistoryPageError> { Ok(Box::new(ColdFixture)) };
    let make_index = |_| -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
        Ok(Box::new(IndexedFixture {
            stale: Arc::default(),
            cursors: HistoryCursorScope::new(),
        }))
    };

    let mut pins = Vec::new();
    for i in 0..4 {
        fence.key.session = SessionId::new(format!("cold-{i}"));
        let job = readers
            .admit(
                service.clone(),
                fence.clone(),
                None,
                PageAnchor::Hint(None),
                Instant::now(),
            )
            .unwrap();
        let (pin, _) = job.open_cold(make_cold).unwrap().expect("cold window");
        pins.push(pin);
    }

    // Sibling bookmark lookups still keep their own `INDEX_VIEWS` budget.
    for i in 0..3 {
        fence.key.session = SessionId::new(format!("bookmark-{i}"));
        let page = indexed_bookmark_job(&readers, &service, &fence)
            .read_logged(|_| panic!("not a regular read"), Some(make_index), None, 0)
            .unwrap();
        assert_eq!(page.entries[0].meta.id.as_deref(), Some("target"));
    }

    // Two different sessions can build cold indexes concurrently without hitting single-flight.
    fence.key.session = SessionId::new("concurrent-a");
    let first = readers
        .admit(
            service.clone(),
            fence.clone(),
            None,
            PageAnchor::Hint(None),
            Instant::now(),
        )
        .unwrap();
    let mut second_fence = fence.clone();
    second_fence.key.session = SessionId::new("concurrent-b");
    let second = readers
        .admit(
            service,
            second_fence,
            None,
            PageAnchor::Hint(None),
            Instant::now(),
        )
        .unwrap();
    let (pin_a, _) = first
        .open_cold(|limits| {
            let (pin_b, _) = second.open_cold(make_cold).unwrap().expect("sibling cold");
            pins.push(pin_b);
            make_cold(limits)
        })
        .unwrap()
        .expect("outer cold");
    pins.push(pin_a);

    assert_eq!(
        readers
            .0
            .lock()
            .unwrap()
            .indexes
            .iter()
            .filter(|slot| slot.cold)
            .count(),
        6
    );
    drop(pins);
    let cleanup = readers.take_cleanup(Instant::now() + TTL, false).unwrap();
    drop(cleanup);
    assert!(readers.retirement_ready().unwrap());
}

#[test]
fn indexed_bookmark_owners_share_proof_but_not_views_or_idle_expiry() {
    let (service, mut fence) = setup();
    let readers = PageReaders::default();
    let first_owner = HistoryPageOwner::default();
    let second_owner = HistoryPageOwner::default();
    fence.connection = Some(first_owner.clone());
    let first = indexed_bookmark_job(&readers, &service, &fence)
        .read_logged(
            |_| panic!("not a regular read"),
            Some(
                |_| -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
                    Ok(Box::new(IndexedFixture {
                        stale: Arc::default(),
                        cursors: HistoryCursorScope::new(),
                    }))
                },
            ),
            None,
            0,
        )
        .unwrap();
    fence.connection = Some(second_owner.clone());
    let second = indexed_bookmark_job(&readers, &service, &fence)
        .read_logged(
            |_| panic!("not a regular read"),
            Some(|_| panic!("another owner's bookmark should reuse the proof")),
            None,
            0,
        )
        .unwrap();
    assert_ne!(first.view, second.view);
    let expired = Instant::now() - TTL;
    {
        let mut state = readers.0.lock().unwrap();
        assert_eq!(state.indexes.len(), 1);
        let slot = state
            .views
            .values_mut()
            .find(|slot| {
                slot.connection
                    .as_ref()
                    .is_some_and(|owner| owner.same_owner(&first_owner))
            })
            .unwrap();
        slot.touched = expired;
    }
    drop(
        readers
            .take_cleanup(Instant::now(), false)
            .expect("one expired view"),
    );
    fence.connection = Some(first_owner);
    assert_eq!(
        readers
            .admit(
                service.clone(),
                fence.clone(),
                first.next_older.as_deref(),
                PageAnchor::Hint(None),
                Instant::now()
            )
            .err()
            .unwrap()
            .error
            .code,
        ErrorCode::HistoryResetRequired
    );
    fence.connection = Some(second_owner);
    let older = readers
        .admit(
            service,
            fence,
            second.next_older.as_deref(),
            PageAnchor::Hint(None),
            Instant::now(),
        )
        .unwrap()
        .read(|_| panic!("the other bookmark keeps its source"))
        .unwrap();
    assert_eq!(older.view, second.view);
    let state = readers.0.lock().unwrap();
    assert_eq!(state.views.len(), 1);
    assert_eq!(state.indexes.len(), 1);
}
