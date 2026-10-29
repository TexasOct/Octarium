//! Captured runtime boundaries for each genuinely composed Host service.

use std::{path::Path, sync::Arc, time::Duration};

use minipi_api::{BackendError, ErrorCode};

use super::execution::{ExecutionReservations as ScopedExecutionReservations, ReservedRuntime};
use crate::{
    app::execution_reservations::{ExecutionClaim, ExecutionReservations, ReservationOwner},
    domain::SessionId,
    pi::{
        history::saved::RecordedSelection,
        offline::OfflineReader,
        protocol::ExtensionUiResponse,
        runtime::{
            EventReadyWake, RuntimeCommandError, RuntimeEvent, RuntimeStatus, RuntimeStopOutcome,
            RuntimeSupervisor,
        },
    },
    sessions::RuntimeAdapter,
};

/// Lazy runtime construction policy retained across Host lifetimes.
#[derive(Clone)]
pub struct RuntimeDependencies {
    logger: Option<minipi_logging::Logger>,
    runtime_factory: Arc<dyn Fn() -> Box<dyn RuntimeAdapter> + Send + Sync>,
    offline_reader: OfflineReader,
    execution_reservations: ExecutionReservations,
    reservations: Option<ScopedExecutionReservations>,
    opening_executor: Option<crate::sessions::WorkerSpawner>,
    discovery_executor: Option<crate::sessions::WorkerSpawner>,
    history_preview_policy: crate::sessions::service::HistoryPreviewPolicy,
}

impl RuntimeDependencies {
    pub fn new<F>(runtime_factory: F, offline_reader: OfflineReader) -> Self
    where
        F: Fn() -> Box<dyn RuntimeAdapter> + Send + Sync + 'static,
    {
        Self {
            logger: None,
            runtime_factory: Arc::new(runtime_factory),
            offline_reader,
            execution_reservations: ExecutionReservations::default(),
            reservations: None,
            opening_executor: None,
            discovery_executor: None,
            history_preview_policy: Default::default(),
        }
    }

    pub fn with_logger(mut self, logger: minipi_logging::Logger) -> Self {
        self.logger = Some(logger);
        self
    }
    pub fn logger(&self) -> Option<&minipi_logging::Logger> {
        self.logger.as_ref()
    }
    fn make_runtime(&self) -> Box<dyn RuntimeAdapter> {
        let mut runtime = (self.runtime_factory)();
        runtime.set_logger(self.logger.clone());
        runtime
    }

    /// Shared admission authority captured by clones and resident composition.
    /// RuntimeService's historical start/send paths do not yet use this seam.
    pub fn execution_reservations(&self) -> ExecutionReservations {
        self.execution_reservations.clone()
    }

    /// Lazy policy shared by normal initial, candidate and recovery hosts.
    pub fn with_history_preview_policy(
        mut self,
        policy: crate::sessions::service::HistoryPreviewPolicy,
    ) -> Self {
        self.history_preview_policy = policy;
        self
    }

    pub(super) fn history_preview_policy(&self) -> crate::sessions::service::HistoryPreviewPolicy {
        self.history_preview_policy.clone()
    }

    /// Selects opening job execution for subsequently composed hosts.
    pub fn with_opening_executor(mut self, executor: crate::sessions::WorkerSpawner) -> Self {
        self.opening_executor = Some(executor);
        self
    }

    pub(super) fn opening_executor(&self) -> Option<crate::sessions::WorkerSpawner> {
        self.opening_executor.clone()
    }

    /// Selects discovery execution independently from history and catalog work.
    pub fn with_discovery_executor(mut self, executor: crate::sessions::WorkerSpawner) -> Self {
        self.discovery_executor = Some(executor);
        self
    }

    pub(super) fn discovery_executor(&self) -> Option<crate::sessions::WorkerSpawner> {
        self.discovery_executor.clone()
    }

    /// Execute one reserved startup after preflight and ownership revalidation.
    /// The caller must retain both the claim and returned adapter through cleanup.
    /// Errors retain the claim but do not return adapter/cleanup ownership. The
    /// production lifetime integration must handle that ownership before activation.
    pub fn start_reserved(
        &self,
        claim: &ExecutionClaim,
        owner: &ReservationOwner,
        selection: &RecordedSelection,
    ) -> Result<(Box<dyn RuntimeAdapter>, u64), BackendError> {
        let mut started = None;
        let generation =
            self.execution_reservations
                .with_start(claim, owner, |project, root, file| {
                    std::fs::create_dir_all(root).map_err(|error| {
                        BackendError::new(ErrorCode::WriteFailed, error.to_string())
                    })?;
                    let actual_root = root.canonicalize().map_err(|error| {
                        BackendError::new(ErrorCode::ReadFailed, error.to_string())
                    })?;
                    if actual_root != root {
                        return Err(BackendError::new(
                            ErrorCode::ChangedDuringOperation,
                            "session root changed after creation",
                        ));
                    }
                    let mut runtime = self.make_runtime();
                    let generation = runtime
                        .start_selected(owner.session().clone(), project, root, file, selection)
                        .map_err(|error| {
                            BackendError::new(ErrorCode::WorkerFailed, error.to_string())
                        })?;
                    started = Some(runtime);
                    Ok(generation)
                })?;
        Ok((
            started.expect("successful reserved startup returned its adapter"),
            generation,
        ))
    }

    /// Start on the caller's retained adapter without constructing a replacement.
    /// Error, zero generation and callback unwind leave that adapter accessible
    /// for original cleanup. A Running status after error is not startup success.
    /// Factory panic before ownership publication remains a compatibility-helper
    /// limit; this borrowed seam never invokes the factory.
    pub fn start_reserved_on<A: RuntimeAdapter + ?Sized>(
        &self,
        claim: &ExecutionClaim,
        owner: &ReservationOwner,
        runtime: &mut A,
        selection: &RecordedSelection,
    ) -> Result<u64, BackendError> {
        self.execution_reservations
            .with_start(claim, owner, |project, root, file| {
                std::fs::create_dir_all(root).map_err(|error| {
                    BackendError::new(ErrorCode::WriteFailed, error.to_string())
                })?;
                let actual_root = root
                    .canonicalize()
                    .map_err(|error| BackendError::new(ErrorCode::ReadFailed, error.to_string()))?;
                if actual_root != root {
                    return Err(BackendError::new(
                        ErrorCode::ChangedDuringOperation,
                        "session root changed after creation",
                    ));
                }
                runtime
                    .start_selected(owner.session().clone(), project, root, file, selection)
                    .map_err(|error| BackendError::new(ErrorCode::WorkerFailed, error.to_string()))
            })
    }

    pub(super) fn runtime(&self) -> BoxedRuntimeAdapter {
        BoxedRuntimeAdapter(self.make_runtime())
    }

    pub(super) fn with_reservations(mut self, reservations: ScopedExecutionReservations) -> Self {
        self.reservations = Some(reservations);
        self
    }

    pub(super) fn scoped_runtime(&self, service: minipi_api::ServiceId) -> BoxedRuntimeAdapter {
        match &self.reservations {
            Some(reservations) => BoxedRuntimeAdapter(Box::new(ReservedRuntime::new(
                self.make_runtime(),
                reservations.clone(),
                service,
            ))),
            None => self.runtime(),
        }
    }

    pub(super) fn offline_reader(&self) -> OfflineReader {
        Arc::clone(&self.offline_reader)
    }
}

impl Default for RuntimeDependencies {
    fn default() -> Self {
        Self::new(
            || Box::new(RuntimeSupervisor::with_shared_runtime()),
            Arc::new(crate::pi::offline::read_settings),
        )
    }
}

pub(super) struct BoxedRuntimeAdapter(Box<dyn RuntimeAdapter>);

#[cfg(test)]
mod tests;

impl RuntimeAdapter for BoxedRuntimeAdapter {
    fn set_logger(&mut self, logger: Option<minipi_logging::Logger>) {
        self.0.set_logger(logger);
    }
    fn bind_session_identity(&mut self, id: &SessionId, context: minipi_logging::LogContext) {
        self.0.bind_session_identity(id, context);
    }
    fn reserve_queue_response_custody(&mut self, id: &SessionId, generation: u64) -> bool {
        self.0.reserve_queue_response_custody(id, generation)
    }

    fn queue_responses_drained(&self, id: &SessionId, generation: u64) -> bool {
        self.0.queue_responses_drained(id, generation)
    }

    fn release_queue_response_custody(&mut self, id: &SessionId, generation: u64) {
        self.0.release_queue_response_custody(id, generation);
    }

    fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        self.0.set_event_ready_wake(wake);
    }

    fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        self.0.status(session_id)
    }

    fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        selection: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        self.0
            .start_selected(session_id, workspace, session_root, session_file, selection)
    }

    fn send_command(
        &mut self,
        session_id: &SessionId,
        command: serde_json::Value,
    ) -> Result<String, RuntimeCommandError> {
        self.0.send_command(session_id, command)
    }

    fn extension_response_typed(
        &mut self,
        session_id: &SessionId,
        response: ExtensionUiResponse,
    ) -> Result<(), RuntimeCommandError> {
        self.0.extension_response_typed(session_id, response)
    }

    fn stop(&mut self, session_id: &SessionId, timeout: Duration) -> RuntimeStopOutcome {
        self.0.stop(session_id, timeout)
    }

    fn poll(&mut self) -> Vec<RuntimeEvent> {
        self.0.poll()
    }
}
