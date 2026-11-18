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
            key: SessionKey {
                workspace: WorkspaceKey {
                    backend,
                    workspace: WorkspaceId::parse("workspace").unwrap(),
                },
                session: SessionId("local".into()),
            },
            incarnation: 1,
            authority: None,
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
        .admit(service.clone(), fence.clone(), None, None, Instant::now())
        .unwrap()
        .read(open)
        .unwrap();
    let token = page.next_older.unwrap();
    let older = readers
        .admit(
            service.clone(),
            fence.clone(),
            Some(&token),
            None,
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
            .admit(service.clone(), foreign, Some(&token), None, Instant::now())
            .is_err()
    );
    let mut foreign = service.clone();
    foreign.epoch += 1;
    assert!(
        readers
            .admit(foreign, fence.clone(), Some(&token), None, Instant::now())
            .is_err()
    );
    drop(readers.take_cleanup(Instant::now() + TTL, false));
    assert!(
        readers
            .admit(service, fence, Some(&token), None, Instant::now())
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
                .admit(service.clone(), fence.clone(), None, None, Instant::now())
                .unwrap()
        })
        .collect();
    assert_eq!(
        readers
            .admit(service.clone(), fence.clone(), None, None, Instant::now())
            .err()
            .unwrap()
            .code,
        ErrorCode::QueueFull
    );
    drop(jobs);
    assert!(
        readers
            .admit(service, fence, None, None, Instant::now())
            .is_ok()
    );
}
#[test]
fn view_and_cursor_retention_are_count_bounded() {
    let readers = PageReaders::default();
    let (service, fence) = setup();
    for _ in 0..VIEWS + 2 {
        readers
            .admit(service.clone(), fence.clone(), None, None, Instant::now())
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
        .admit(service.clone(), fence.clone(), None, None, Instant::now())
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
                None,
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
            .admit(service, fence, Some(&first_token), None, Instant::now())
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
        .admit(service.clone(), fence.clone(), None, None, Instant::now())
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
        .admit(service, fence, Some(&token), None, before)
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
        .admit(service, fence, None, None, Instant::now())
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
        .admit(service, fence, None, None, Instant::now())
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
        .admit(service, fence, None, anchor, Instant::now())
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
    let calls = calls.lock().unwrap().clone();
    calls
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
fn oversized_or_empty_anchor_is_ignored_as_a_hint() {
    let long = "x".repeat(ANCHOR_LIMIT + 1);
    assert_eq!(anchored_tail(Anchor::Resolves, Some(&long)), ["read:false"]);
    assert_eq!(anchored_tail(Anchor::Resolves, Some("")), ["read:false"]);
    assert_eq!(anchored_tail(Anchor::Resolves, None), ["read:false"]);
}
