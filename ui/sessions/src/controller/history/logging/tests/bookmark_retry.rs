use octarium_api::{MessageKey, snapshots::ViewportSource};
use octarium_ui_message::transcripts::{CapturedViewport, ProseLocation};

use super::*;

struct Fixture {
    pager: HistoryPager,
    backend: Arc<TestBackend>,
    ticks: Arc<AtomicU64>,
    detail: SessionSnapshot,
    stamp: ViewportSource,
    capture: Arc<CapturedViewport>,
}

impl Fixture {
    fn new() -> Self {
        let (service, key) = identity();
        let mut detail = paging_snapshot(&key);
        let latest = entry("last", Some("gap"));
        let SessionEntryKind::Message(message) = latest.kind else {
            unreachable!()
        };
        detail.conversation.timeline = vec![octarium_domain::TimelineItem::HistoryMessage(message)];
        detail.conversation.history_entries = vec![latest.meta];
        detail.conversation.leaf_id = Some("last".into());
        let target = MessageKey {
            session: key.clone(),
            native_session: SessionId("native".into()),
            source_epoch: 1,
            entry_id: "older".into(),
        };
        detail.read_state.latest = Some(MessageKey {
            entry_id: "last".into(),
            ..target.clone()
        });
        let capture = Arc::new(CapturedViewport {
            rows: vec![],
            bookmark: Some(target),
            following: Some(false),
            anchor: ProseLocation {
                entry_id: "older".into(),
                block_index: 0,
            },
            intra: 5.0,
        });
        let mut pager = HistoryPager::default();
        let ticks = install_clock(&mut pager);
        pager.project(&key, &service, &detail).unwrap();
        Self {
            pager,
            ticks,
            detail,
            capture,
            backend: TestBackend::start(&service),
            stamp: ViewportSource {
                service,
                publication: std::num::NonZeroU64::MIN,
            },
        }
    }
    fn poll(&mut self, ms: u64) -> bool {
        self.ticks.store(ms, Ordering::SeqCst);
        let handle: BackendHandle = self.backend.clone();
        self.pager.resume_around(
            &self.detail.key,
            &self.capture,
            &self.detail,
            &self.stamp,
            &handle,
        )
    }
    fn busy(&self) {
        self.backend
            .answer(Err(BackendError::new(ErrorCode::Busy, "contended")));
    }
    fn success(&self) {
        let mut old = entry("older", None);
        old.meta.canonical_kind = octarium_domain::session::history::CanonicalEntryKind::Message;
        self.backend
            .answer(Ok(QueryResult::SessionHistoryPage(Arc::new(page(
                &self.detail.key,
                &self.stamp.service,
                self.detail.opening.as_ref().unwrap().incarnation,
                "view",
                vec![old],
                None,
            )))));
    }
    fn no_request(&self) {
        assert!(self.backend.receiver.lock().unwrap().try_recv().is_err());
    }
}

#[test]
fn two_busy_receipts_then_success_restore_the_exact_paused_position() {
    let mut f = Fixture::new();
    assert!(f.poll(0));
    f.busy();
    assert!(f.poll(0));
    assert!(f.poll(149));
    f.no_request();
    assert!(f.poll(150));
    f.busy();
    assert!(f.poll(150));
    assert!(f.poll(449));
    f.no_request();
    assert!(f.poll(450));
    f.success();
    assert!(!f.poll(451));
    let nav = f.pager.navigation(&f.detail.key).unwrap();
    assert!(!nav.following);
    assert_eq!(nav.anchor.unwrap().intra, 5.0);
    assert!(!f.pager.bookmark_failed(&f.detail.key));
}

#[test]
fn busy_admission_and_inflight_read_share_one_deadline() {
    let mut f = Fixture::new();
    f.backend.refuse_with(ErrorCode::Busy);
    assert!(f.poll(0));
    assert!(f.poll(150));
    assert!(f.poll(450));
    f.backend.refuse(false);
    assert!(f.poll(1050));
    assert!(f.poll(1999));
    assert!(!f.poll(2000));
    assert!(f.pager.bookmark_failed(&f.detail.key));
    assert!(!f.poll(5000));
    assert_eq!(
        f.pager.bookmark_failure(&f.detail.key),
        Some(octarium_ui_message::navigation::BookmarkFailure::TimedOut)
    );
    assert!(f.pager.navigation(&f.detail.key).unwrap().following);
}

#[test]
fn changed_source_during_backoff_never_resubmits() {
    let mut f = Fixture::new();
    assert!(f.poll(0));
    f.busy();
    assert!(f.poll(0));
    f.detail.read_state.latest.as_mut().unwrap().source_epoch += 1;
    assert!(!f.poll(1));
    assert_eq!(
        f.pager.bookmark_failure(&f.detail.key),
        Some(octarium_ui_message::navigation::BookmarkFailure::Unresolved)
    );
    f.no_request();
}

#[test]
fn definitive_refusal_does_not_retry() {
    let mut f = Fixture::new();
    assert!(f.poll(0));
    f.backend.answer(Err(BackendError::new(
        ErrorCode::NotFound,
        "bookmark removed",
    )));
    assert!(!f.poll(1));
    assert!(!f.poll(151));
    f.no_request();
    assert_eq!(
        f.pager.bookmark_failure(&f.detail.key),
        Some(octarium_ui_message::navigation::BookmarkFailure::Unresolved)
    );
}

#[test]
fn leaving_the_reading_discards_its_inflight_receipt() {
    let mut f = Fixture::new();
    assert!(f.poll(0));
    f.busy();
    assert!(f.poll(1));
    assert!(f.poll(151));
    f.pager.park(&f.detail.key);
    // The old backend can still finish executing the accepted read.
    f.success();
    assert!(f.poll(152), "a new visit must obtain its own receipt");
    assert!(f.pager.navigation(&f.detail.key).unwrap().anchor.is_none());
    f.success();
    assert!(!f.poll(153));
    assert_eq!(
        f.pager
            .navigation(&f.detail.key)
            .unwrap()
            .anchor
            .unwrap()
            .intra,
        5.0
    );
}

#[test]
fn absent_read_state_expires_within_short_grace_window() {
    let mut f = Fixture::new();
    f.detail.read_state.latest = None;
    assert!(f.poll(0));
    f.no_request();
    assert!(f.poll(149));
    f.no_request();
    assert!(!f.poll(150));
    f.no_request();
    assert_eq!(
        f.pager.bookmark_failure(&f.detail.key),
        Some(octarium_ui_message::navigation::BookmarkFailure::Unresolved)
    );
}

#[test]
fn around_query_completion_notifies_pager_wake() {
    let mut f = Fixture::new();
    let woken = Arc::new(AtomicU64::new(0));
    let wake_count = woken.clone();
    f.pager = std::mem::take(&mut f.pager).with_wake(Some(Arc::new(move || {
        wake_count.fetch_add(1, Ordering::SeqCst);
    })));
    let ticks = install_clock(&mut f.pager);
    f.pager
        .project(&f.detail.key, &f.stamp.service, &f.detail)
        .unwrap();
    f.ticks = ticks;

    assert!(f.poll(0));
    assert_eq!(woken.load(Ordering::SeqCst), 0);
    f.success();
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    assert!(!f.poll(1));
}

#[test]
fn parking_preserves_resume_around_eligibility_after_prior_navigation() {
    let mut f = Fixture::new();
    let namespace = f.pager.sessions[&f.detail.key].namespace;
    assert!(
        f.pager
            .navigate(
                &f.detail.key,
                NavigationIntent {
                    namespace,
                    sequence: 3,
                    action: Navigation::Follow(false),
                },
            )
            .unwrap()
    );
    f.pager.park(&f.detail.key);
    f.pager.refresh_detail_source(&f.detail.key);

    assert!(f.poll(0));
    f.success();
    assert!(!f.poll(1));
    let nav = f.pager.navigation(&f.detail.key).unwrap();
    assert!(!nav.following);
    assert_eq!(nav.anchor.unwrap().intra, 5.0);
}
