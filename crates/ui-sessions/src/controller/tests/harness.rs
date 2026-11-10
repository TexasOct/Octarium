//! Neutral controller probe: a real Backend owner plus the arena host, no renderer.

use std::{
    cell::RefCell,
    path::Path,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use octarium_api::{BackendHandle, WorkspaceKey};
use octarium_domain::SessionId;
use tempfile::TempDir;

use super::{driver::TestController, owner::FixtureOwner, runtime::FakeRuntime};
use crate::{
    controller::{DrainResult, OpenResult},
    test_host::{TestHost, TestResource},
};

/// One controller under test with its real Backend composition.
pub(crate) struct Probe {
    /// The host seam the controller talks to (arena-backed, `Copy` handles).
    pub(crate) host: TestHost,
    pub(crate) controller: Rc<RefCell<TestController>>,
    pub(crate) owner: FixtureOwner,
    /// Keeps the session root alive for the whole test.
    pub(crate) _session_root: TempDir,
}

impl Probe {
    /// Owner-backed probe: the fixture's own worker and runtime drive the Backend.
    pub(crate) fn new() -> Self {
        Self::with_owner(FixtureOwner::new)
    }

    /// Caller-supplied Backend probe: no fixture worker/runtime is pumped, so the
    /// test completes the receipts itself.
    pub(crate) fn with_backend(handle: BackendHandle, workspace: WorkspaceKey) -> Self {
        Self::with_owner_binding(FixtureOwner::new, Some((handle, workspace)))
    }

    pub(crate) fn with_owner(make_owner: impl FnOnce(&Path) -> FixtureOwner) -> Self {
        Self::with_owner_binding(make_owner, None)
    }

    fn with_owner_binding(
        make_owner: impl FnOnce(&Path) -> FixtureOwner,
        binding: Option<(BackendHandle, WorkspaceKey)>,
    ) -> Self {
        crate::test_host::reset();
        let session_root = tempfile::tempdir().expect("session root");
        let owner = make_owner(session_root.path());
        let controller = match binding {
            Some((handle, workspace)) => TestController::with_backend(&owner, handle, workspace),
            None => TestController::with_owner(&owner),
        };
        Self {
            host: TestHost::new(),
            controller: Rc::new(RefCell::new(controller)),
            owner,
            _session_root: session_root,
        }
    }

    /// The runtime the fixture owns, for event routing and assertions.
    pub(crate) fn runtime(&self) -> Arc<std::sync::Mutex<FakeRuntime>> {
        self.controller
            .borrow()
            .runtime
            .clone()
            .expect("this fixture owns a runtime producer")
    }
}

/// One summary seeded into the fixture's session root.
pub(crate) use octarium_test_support::pi::session_summary as summary;

impl Probe {
    /// Open (or focus) a session by fixture name.
    pub(crate) fn open(&self, id: &str) -> OpenResult {
        let mut summary = summary(id);
        summary.workspace_root = self._session_root.path().to_path_buf();
        self.controller.borrow_mut().open_or_focus(summary)
    }
}

/// Open (or focus) a session by fixture name.
pub(crate) fn open(probe: &Probe, id: &str) -> OpenResult {
    probe.open(id)
}

/// Advance the real Backend once; this is deliberately not a queued-worker shim.
pub(crate) fn pump_backend(probe: &Probe) -> usize {
    probe.controller.borrow_mut().step()
}

/// Advance the Backend and adopt everything it produced, with a generous budget so
/// tests never depend on wall-clock speed.
pub(crate) fn drain_all(probe: &Probe) -> DrainResult {
    pump_backend(probe);
    probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::from_secs(10), Instant::now)
}

/// A poll job completes after the pump that scheduled it, so settle a few rounds.
pub(crate) fn settle_backend(probe: &Probe) -> DrainResult {
    let mut total = DrainResult::default();
    for _ in 0..4 {
        pump_backend(probe);
        let next = probe
            .controller
            .borrow_mut()
            .drain_with_budget(Duration::from_secs(10), Instant::now);
        total.processed += next.processed;
        total.deferred = next.deferred;
        total.needs_frame |= next.needs_frame;
        total.next_retry = next.next_retry;
        if next.deferred == 0 && next.next_retry.is_none() {
            break;
        }
    }
    total
}

/// The retained resource handle for an open session.
pub(crate) fn resource_entity(probe: &Probe, id: &SessionId) -> TestResource {
    *probe
        .controller
        .borrow()
        .resource(id)
        .expect("the session is open")
}
