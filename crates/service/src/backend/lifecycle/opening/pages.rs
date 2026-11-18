//! Bounded native history jobs share original query completion/retirement custody.
use std::sync::Arc;

use octarium_api::{BackendError, ErrorCode, QueryResult, SessionKey, requests::RequestPhase};

use super::{OpeningResult, Outcome, PreviewPending};
use crate::{
    backend::{LocalBackendWorker, QueryCompletion, RetainedOutcome, history::pages::Fence},
    sessions::service::RuntimeAdapter,
};

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    fn page_fence(&self, key: &SessionKey) -> Result<Fence, BackendError> {
        self.validate_session(key)?;
        if !self.state.sessions.sessions.contains_key(&key.session) {
            return Err(BackendError::new(
                ErrorCode::NotFound,
                "history session is not retained",
            ));
        }
        let incarnation = self
            .state
            .sessions
            .opening
            .open_epochs
            .get(&key.session)
            .copied()
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::ReadFailed,
                    "history session has no opening identity",
                )
            })?;
        let authority = self
            .state
            .services
            .runtime
            .session_catalog(&key.session)
            .map_err(|_| {
                BackendError::new(ErrorCode::Unsupported, "history catalog is unavailable")
            })?;
        let native = authority.confirmed_identity(&key.session).ok_or_else(|| {
            BackendError::new(
                ErrorCode::ReadFailed,
                "history native identity is unavailable",
            )
        })?;
        authority
            .validate_history_identity(&native)
            .map_err(|_| BackendError::new(ErrorCode::ReadFailed, "history ownership changed"))?;
        Ok(Fence {
            key: key.clone(),
            incarnation,
            native,
            authority: Some(authority),
        })
    }
    pub(super) fn validate_page_fence(&self, fence: Option<&Fence>) -> Result<(), BackendError> {
        if let Some(fence) = fence {
            fence.validate()?;
            if self.page_fence(&fence.key)? != *fence {
                return Err(BackendError::new(
                    ErrorCode::ReadFailed,
                    "history session changed; load a fresh tail",
                ));
            }
        }
        Ok(())
    }
    pub(super) fn admit_history_page(
        &mut self,
        key: SessionKey,
        before: Option<&str>,
        anchor: Option<&str>,
        completion: QueryCompletion,
    ) -> Result<(), BackendError> {
        if self.state.sessions.opening.preview_retired
            || self.state.services.runtime.retirement_started()
            || self
                .inner
                .admission
                .try_lock()
                .map_err(crate::backend::lifecycle::retirement::lock_error)?
                .retiring
        {
            return Err(crate::backend::lifecycle::retirement::closed());
        }
        // Count completed-but-unclaimed/temporarily unsettled pages too, not
        // just adapter calls currently running. Every retained page is bounded.
        let pages = self
            .state
            .sessions
            .opening
            .previews
            .values()
            .chain(self.state.sessions.opening.preview_finished.iter())
            .filter(|pending| pending.page_fence.is_some())
            .count();
        if pages >= 4 || self.state.sessions.opening.previews.len() >= crate::REQUEST_CAPACITY {
            return Err(BackendError::new(
                ErrorCode::QueueFull,
                "history completion capacity exhausted",
            ));
        }
        let logger = self.state.services.runtime.logger().cloned();
        let log_refusal = |cause, error: BackendError| {
            if let Some(logger) = &logger {
                logger.emit(
                    &octarium_telemetry::HISTORY_PAGE_READ,
                    &octarium_logging::LogContext::new(),
                    |fields| {
                        fields
                            .label("stage", "admit")
                            .label("cause", cause)
                            .boolean("older", before.is_some());
                    },
                );
            }
            error
        };
        let fence = self
            .page_fence(&key)
            .map_err(|error| log_refusal("scope_changed", error))?;
        let root = self.workspace_root(&key.workspace)?;
        let catalog = fence.authority.clone().expect("admitted page authority");
        let job = self
            .state
            .history
            .pages
            .admit(
                self.inner.identity.service.clone(),
                fence.clone(),
                before,
                anchor,
                std::time::Instant::now(),
            )
            .map_err(|error| {
                let cause = match error.code {
                    ErrorCode::QueueFull | ErrorCode::Backpressure => "backpressure",
                    ErrorCode::Busy => "busy",
                    _ => "view_changed",
                };
                log_refusal(cause, error)
            })?;
        let fence = job.fence();
        let mut producer = self.state.sessions.opening.producer()?;
        let token = producer.id;
        producer.preview_failure = Some(self.state.sessions.opening.tx.clone());
        self.state.retain(
            completion.id().clone(),
            RetainedOutcome::Pending(RequestPhase::Executing),
        );
        self.state.sessions.opening.previews.insert(
            token,
            PreviewPending {
                key,
                page_fence: Some(fence.clone()),
                completion,
                result: None,
            },
        );
        let tx = self.state.sessions.opening.tx.clone();
        self.state
            .services
            .runtime
            .opening_workers()
            .spawn(Box::new(move || {
                let result = job
                    .read_logged(
                        |limits| catalog.open_history_pages(&root, &fence.native, limits),
                        logger.as_ref(),
                    )
                    .map(|page| QueryResult::SessionHistoryPage(Arc::new(page)));
                producer.submitted = tx
                    .send(OpeningResult {
                        id: producer.id,
                        outcome: Outcome::Preview(token, result),
                    })
                    .is_ok();
                drop(producer);
            }));
        Ok(())
    }
    pub(in crate::backend) fn prune_history_pages(&mut self, all: bool) {
        let now = std::time::Instant::now();
        if !self.state.history.pages.needs_cleanup(now, all) {
            return;
        }
        let Ok(mut producer) = self.state.sessions.opening.producer() else {
            return;
        };
        let Some(cleanup) = self.state.history.pages.take_cleanup(now, all) else {
            self.state.sessions.opening.claim_producer(producer.id);
            producer.submitted = true;
            return;
        };
        let tx = self.state.sessions.opening.tx.clone();
        self.state
            .services
            .runtime
            .opening_workers()
            .spawn(Box::new(move || {
                drop(cleanup);
                producer.submitted = tx
                    .send(OpeningResult {
                        id: producer.id,
                        outcome: Outcome::PageCleanup,
                    })
                    .is_ok();
                drop(producer);
            }));
    }
}
