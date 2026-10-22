//! Dialog incarnation authority; request details and deadlines stay in domain.
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::time::Instant;

use minipi_api::commands::ExtensionAnswer;
use minipi_api::identity::{ExtensionRequestVersion, RuntimeLease};
use minipi_api::{BackendError, CommandResult, ErrorCode};

use crate::domain::{ConversationPhase, RuntimeState, SessionId};
use crate::pi::protocol::{ExtensionMethod, ExtensionUiResponse, ExtensionUiResponsePayload};
use crate::sessions::service::RuntimeAdapter;

use super::LocalBackendWorker;

#[derive(Default)]
pub(super) struct ExtensionState {
    pub(super) next_version: u64,
    pub(super) pending: HashMap<SessionId, ExtensionOwner>,
}

pub(super) struct ExtensionOwner {
    version: ExtensionRequestVersion,
    generation: u64,
}

impl ExtensionState {
    pub(super) fn arrived(&mut self, id: SessionId, generation: u64) {
        // Invalidate first: exhaustion cannot leave a replacement's old token live.
        self.pending.remove(&id);
        let Some(next) = self.next_version.checked_add(1) else {
            return;
        };
        self.next_version = next;
        self.pending.insert(
            id,
            ExtensionOwner {
                version: ExtensionRequestVersion::new(
                    NonZeroU64::new(next).expect("positive counter"),
                ),
                generation,
            },
        );
    }
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(super) fn extension_version(&self, id: &SessionId) -> Option<ExtensionRequestVersion> {
        let owner = self.state.extensions.pending.get(id)?;
        let resource = self.state.sessions.get(id)?;
        (resource.runtime_generation() == Some(owner.generation)
            && self.state.runtime.generation(id) == Some(owner.generation)
            && self.state.runtime.extension_lifecycle_open(id)
            && resource.conversation().pending_extension_request.is_some())
        .then_some(owner.version)
    }

    pub(super) fn reconcile_extensions(&mut self) {
        let retired: Vec<_> = self
            .state
            .extensions
            .pending
            .keys()
            .filter(|id| self.extension_version(id).is_none())
            .cloned()
            .collect();
        for id in retired {
            self.state.extensions.pending.remove(&id);
        }
    }

    fn expire_matched_extension(&mut self, id: &SessionId) -> Result<(), BackendError> {
        let resource = self
            .state
            .sessions
            .get_mut(id)
            .expect("matched retained dialog");
        if resource
            .conversation_mut()
            .expire_extension_request(Instant::now())
        {
            resource.set_runtime_state(RuntimeState::Running);
            self.state.extensions.pending.remove(id);
            self.publish_session(id)?;
        }
        Ok(())
    }

    pub(super) fn answer_extension(
        &mut self,
        lease: RuntimeLease,
        request: String,
        version: ExtensionRequestVersion,
        answer: ExtensionAnswer,
    ) -> Result<CommandResult, BackendError> {
        self.validate_lease(&lease)?;
        let id = &lease.session.session;
        let resource = self
            .state
            .sessions
            .get(id)
            .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
        let pending = resource
            .conversation()
            .pending_extension_request
            .as_ref()
            .ok_or_else(|| {
                BackendError::new(ErrorCode::Rejected, "no extension request is pending")
            })?;
        if pending.id != request {
            return Err(BackendError::new(
                ErrorCode::Rejected,
                "extension request identity changed",
            ));
        }
        if !self
            .state
            .extensions
            .pending
            .get(id)
            .is_some_and(|owner| owner.version == version && owner.generation == lease.generation)
        {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "extension request version changed",
            ));
        }
        if self
            .state
            .session_closes
            .values()
            .any(|p| p.session == lease.session)
            || self.opening_workspace_prepared(&lease.session.workspace)
        {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "close or workspace release is prepared",
            ));
        }
        let payload = match (pending.method.clone(), answer) {
            (_, ExtensionAnswer::Cancel) => {
                ExtensionUiResponsePayload::Cancelled { cancelled: true }
            }
            (ExtensionMethod::Confirm, ExtensionAnswer::Confirm(confirmed)) => {
                ExtensionUiResponsePayload::Confirm { confirmed }
            }
            (
                ExtensionMethod::Select | ExtensionMethod::Input | ExtensionMethod::Editor,
                ExtensionAnswer::Text(value),
            ) => ExtensionUiResponsePayload::Value { value },
            _ => {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "answer does not match the extension method",
                ));
            }
        };
        let deadline = resource.conversation().pending_extension_deadline;
        let result = self.state.runtime.deliver_extension_response(
            &lease,
            ExtensionUiResponse::new(request, payload),
            deadline,
        );
        if let Err(error) = result {
            // Only the service's post-validation deadline branch authorizes expiry.
            // Lifecycle, queue, lock and actual generation refusals retain the dialog.
            if error.code == ErrorCode::DeadlineExceeded {
                self.expire_matched_extension(id)?;
            }
            return Err(error);
        }
        // The worker owns the version and conversation throughout admission.
        let resource = self
            .state
            .sessions
            .get_mut(id)
            .expect("admitted retained dialog");
        let conversation = resource.conversation_mut();
        conversation.pending_extension_request = None;
        conversation.pending_extension_deadline = None;
        conversation.phase = ConversationPhase::Streaming;
        resource.set_runtime_state(RuntimeState::Running);
        self.state.extensions.pending.remove(id);
        self.publish_session(id)?;
        Ok(CommandResult::Applied { revision: 0 })
    }
}
