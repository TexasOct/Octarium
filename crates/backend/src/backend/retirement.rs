//! Atomic admission fence and bounded terminal outcome handoff.
use minipi_api::requests::RequestPhase;

use super::*;

pub(super) fn closed() -> BackendError {
    BackendError::new(ErrorCode::Closed, "backend admission is retired")
}
pub(super) fn lock_error<T>(error: std::sync::TryLockError<T>) -> BackendError {
    match error {
        std::sync::TryLockError::WouldBlock => {
            BackendError::new(ErrorCode::Busy, "backend admission is busy")
        }
        std::sync::TryLockError::Poisoned(_) => {
            BackendError::new(ErrorCode::WorkerFailed, "backend admission is poisoned")
        }
    }
}
pub(super) struct Admission {
    pub(super) retiring: bool,
    pub(super) retired: bool,
    outcomes: HashMap<RequestId, RetainedOutcome>,
    order: VecDeque<RequestId>,
    immediate: RequestQueue<Query, QueryResult>,
    receiver: RequestReceiver<Query, QueryResult>,
}
impl Admission {
    pub(super) fn new(sequence: RequestSequence) -> Self {
        let (immediate, receiver) =
            RequestQueue::bounded_with_sequence(sequence, NonZeroUsize::MIN);
        Self {
            retiring: false,
            retired: false,
            outcomes: HashMap::new(),
            order: VecDeque::new(),
            immediate,
            receiver,
        }
    }
    pub(super) fn require_active(&self) -> Result<(), BackendError> {
        if self.retiring { Err(closed()) } else { Ok(()) }
    }
    pub(super) fn query(
        &mut self,
        query: Query,
        service: &ServiceId,
    ) -> Result<QueryRequest, BackendError> {
        let Query::RequestOutcome { request } = &query else {
            return Err(closed());
        };
        service.validate_request(request)?;
        let outcome = self
            .outcomes
            .get(request)
            .cloned()
            .unwrap_or(RetainedOutcome::Expired);
        let (handle, _) = self.immediate.admit(query)?;
        let admitted = self.receiver.try_recv().map_err(|_| {
            BackendError::new(
                ErrorCode::WorkerFailed,
                "retired outcome queue lost admission",
            )
        })?;
        admitted.completion.begin_execution()?;
        let result = QueryResult::RequestOutcome(outcome);
        admitted.completion.complete(Ok(result.clone()))?;
        self.outcomes.insert(
            handle.id().clone(),
            RetainedOutcome::Query(Ok(Box::new(result))),
        );
        self.order.push_back(handle.id().clone());
        while self.order.len() > OUTCOME_CAPACITY {
            if let Some(id) = self.order.pop_front() {
                self.outcomes.remove(&id);
            }
        }
        Ok(handle)
    }
}
impl LocalBackend {
    pub(crate) fn begin_retirement(&self) -> Result<(), BackendError> {
        self.inner
            .admission
            .try_lock()
            .map_err(lock_error)?
            .retiring = true;
        Ok(())
    }
}
impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(crate) fn begin_retirement(&mut self) {
        self.state.runtime.begin_retirement();
        self.retire_inspections();
        self.retire_runtime_intents();
        self.retire_native_commands();
        self.retire_permission_decisions();
        for pending in std::mem::take(&mut self.state.command_discoveries) {
            pending.retire();
        }
        self.retire_history_previews();
    }
    /// The fence and all original completion phases are checked together.
    /// Pending semantic work keeps the worker alive under the host deadline.
    pub(crate) fn finish_retirement(&mut self) -> Result<bool, BackendError> {
        let inner = Arc::clone(&self.inner);
        let mut admission = inner.admission.try_lock().map_err(lock_error)?;
        if !admission.retiring {
            return Ok(false);
        }
        if admission.retired {
            return Ok(true);
        }
        // Close the last admission/drain race, including an already-cancelled
        // request still physically in a receiver queue.
        self.retire_history_previews();
        self.run_once();
        self.retire_inspections();
        self.retire_history_previews();
        self.retire_runtime_intents();
        self.retire_native_commands();
        self.retire_permission_decisions();
        for pending in std::mem::take(&mut self.state.command_discoveries) {
            pending.retire();
        }
        let opening_running = self.state.opening.retirement_producers_running();
        let runtime_running = self.state.runtime.retirement_producers_running();
        if matches!(opening_running, Ok(true)) || matches!(runtime_running, Ok(true)) {
            return Ok(false);
        }
        for observed in [&opening_running, &runtime_running] {
            if let Err(error) = observed
                && error.code == ErrorCode::Busy
            {
                return Err(error.clone());
            }
        }
        opening_running?;
        runtime_running?;
        let opening_ready = self.state.opening.retirement_ready();
        if self.state.queue_reconciliation.has_retained_work() {
            return Ok(false);
        }
        let runtime_ready = self.state.runtime.retirement_ready();
        let opening_ready = opening_ready?;
        let runtime_ready = runtime_ready?;
        if !opening_ready || !runtime_ready {
            return Ok(false);
        }
        let mut commands = self
            .inner
            .command_completions
            .try_lock()
            .map_err(lock_error)?;
        let mut queries = self
            .inner
            .query_completions
            .try_lock()
            .map_err(lock_error)?;
        for completion in commands.values() {
            if completion.phase()? != RequestPhase::Completed {
                return Ok(false);
            }
        }
        for completion in queries.values() {
            if completion.phase()? != RequestPhase::Completed {
                return Ok(false);
            }
        }
        for (id, resource) in &self.state.sessions {
            if resource.settings.operation.is_some() || self.state.runtime.is_starting(id) {
                return Ok(false);
            }
        }
        // The original bounded outcome order is the sole terminal retention
        // policy. Do not retain the unbounded historical Expired markers.
        for id in &self.state.order {
            if let Some(outcome) = self.state.outcomes.get(id) {
                admission.outcomes.insert(id.clone(), outcome.clone());
                admission.order.push_back(id.clone());
            }
        }
        // Cancelled-before-execution remains available through the original
        // handle, matching the existing Expired lookup behavior.
        commands.retain(|id, _| admission.outcomes.contains_key(id));
        queries.retain(|id, _| admission.outcomes.contains_key(id));
        admission.retired = true;
        drop(admission);
        self.inner.hub.close()?;
        Ok(true)
    }
}
pub(super) fn allocate_epoch(
    counter: &AtomicU64,
    prefix: u64,
    backend: BackendId,
) -> Result<ServiceId, BackendError> {
    let mut current = counter.load(Ordering::SeqCst);
    loop {
        let next = current.checked_add(1).ok_or_else(|| {
            BackendError::new(ErrorCode::Closed, "service epoch sequence exhausted")
        })?;
        match counter.compare_exchange(current, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => {
                return Ok(ServiceId {
                    backend,
                    epoch: (u128::from(prefix) << 64) | u128::from(next),
                });
            }
            Err(actual) => current = actual,
        }
    }
}
