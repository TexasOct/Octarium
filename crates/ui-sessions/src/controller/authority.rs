//! Backend execution authority with retained GPUI presentation entities.
use std::collections::{HashMap, VecDeque};

use octarium_api::{
    BackendError, BackendHandle, Command, CommandResult, ErrorCode, RequestId, SessionKey, Wake,
    WorkspaceKey, commands::ExtensionAnswer,
};

use super::{
    AppContext, ClosePhase, CommandFeedback, DrainResult, EVENT_QUOTA, Instant, SessionController,
    SessionId, typed_client::ClientObservation,
};

mod close;
pub use close::{CloseDecisionStatus, CloseIntentKey};

#[derive(Default)]
pub(super) struct BackendAuthority {
    requests: HashMap<RequestId, Pending>,
    unadmitted_openings: VecDeque<SessionId>,
    leases: HashMap<SessionId, octarium_api::identity::RuntimeLease>,
    // Bootstrap can precede dock resource creation. Retain the original cursor
    // with each immutable observation; never synthesize presentation settings.
    snapshots: HashMap<
        SessionId,
        (
            octarium_api::identity::EventCursor,
            std::sync::Arc<octarium_api::snapshots::SessionSnapshot>,
        ),
    >,
    closes: close::CloseIntents,
    withdrawals: VecDeque<(SessionId, octarium_api::identity::RuntimeLease, String)>,
    child_controls: HashMap<String, (SessionId, super::inspection::InspectionDispatchState)>,
    item_operations: Vec<(RequestId, octarium_api::identity::RuntimeLease)>,
    recovered: Vec<(RequestId, octarium_api::identity::RuntimeLease)>,
    // Snapshots only discover transfers. Only correlated claims carry payload
    // authority; ACK retries retain that original token. Draft-owner receipts
    // live with SessionResource, not this replaceable controller authority.
    late_claimed: Vec<(octarium_api::commands::QueueRecoverySnapshot, RequestId)>,
    late_acknowledged: Vec<octarium_api::commands::QueueRecoveryKey>,
    recovery_acks: Vec<(octarium_api::commands::QueueRecoveryKey, RequestId)>,
    late_pending: Vec<octarium_api::commands::QueueRecoverySnapshot>,
    claim_retries: RecoveryRetries,
    ack_retries: RecoveryRetries,
    refused_acks: Vec<octarium_api::commands::QueueRecoveryKey>,
}

#[derive(Default)]
struct RecoveryRetries(Vec<(octarium_api::commands::QueueRecoveryKey, u32, Instant)>);

impl RecoveryRetries {
    fn ready(&self, key: &octarium_api::commands::QueueRecoveryKey, now: Instant) -> bool {
        self.0
            .iter()
            .find(|(actual, _, _)| actual == key)
            .is_none_or(|(_, _, due)| *due <= now)
    }

    fn failed(
        &mut self,
        key: &octarium_api::commands::QueueRecoveryKey,
        now: Instant,
        immediate_first: bool,
    ) {
        let attempts = self
            .0
            .iter()
            .find(|(actual, _, _)| actual == key)
            .map_or(0, |(_, attempts, _)| *attempts);
        let delay = if immediate_first && attempts == 0 {
            0
        } else {
            100_u64 << attempts.min(5)
        };
        self.clear(key);
        self.0.push((
            key.clone(),
            attempts.saturating_add(1),
            now + super::Duration::from_millis(delay),
        ));
    }

    fn clear(&mut self, key: &octarium_api::commands::QueueRecoveryKey) {
        self.0.retain(|(actual, _, _)| actual != key);
    }
}

impl BackendAuthority {
    pub(super) fn forget_session(&mut self, id: &SessionId) {
        self.snapshots.remove(id);
        self.leases.remove(id);
    }
}

struct Pending {
    session: SessionId,
    incarnation: u64,
    purpose: Purpose,
    prompt_superseded: bool,
}

enum Purpose {
    RecoveryClaim(octarium_api::commands::QueueRecoveryKey),
    RecoveryAck(octarium_api::commands::QueueRecoveryKey, RequestId),
    Open,
    Prompt {
        text: String,
        images: Vec<crate::domain::session::PromptImage>,
        slot: crate::domain::session::DraftMode,
    },
    Mutation,
    ObservationRefresh {
        lease: octarium_api::identity::RuntimeLease,
        outcome: std::rc::Rc<std::cell::RefCell<Option<Result<(), BackendError>>>>,
    },
    QueueItem,
    Queue {
        stop: bool,
    },
    Extension,
    Inspection(octarium_domain::session::subagents::SubagentInspectionRequest),
    Steering(octarium_domain::session::subagents::observation::ObservationSteerRequest),
    Close {
        key: CloseIntentKey,
        step: close::CloseStep,
    },
}

impl SessionController {
    #[cfg(test)]
    pub(super) fn inspection_backend_request_id(
        &self,
        id: &SessionId,
        request_id: &str,
    ) -> Option<RequestId> {
        self.backend_authority.as_ref()?.requests.iter().find_map(|(id_request, pending)| {
            (pending.session == *id
                && matches!(&pending.purpose, Purpose::Inspection(request) if request.request_id() == request_id))
                .then(|| id_request.clone())
        })
    }

    pub(super) fn backend_queue_item(
        &mut self,
        id: &SessionId,
        target: super::QueueTarget,
        action: super::QueueAction,
    ) -> Result<(), CommandFeedback> {
        use octarium_api::commands::QueueItemAction;
        let item = target.item.ok_or(CommandFeedback::InvalidCommand)?;
        let lease = item.lease().clone();
        if lease.session != self.backend_key(id)? {
            return Err(CommandFeedback::InvalidCommand);
        }
        let action = match action {
            super::QueueAction::Edit => QueueItemAction::Edit,
            super::QueueAction::Delete => QueueItemAction::Delete,
            super::QueueAction::Priority => QueueItemAction::Priority,
            super::QueueAction::Resume => QueueItemAction::Resume,
        };
        let request = self.retain_backend_command(
            id,
            Command::ChangeQueueItem {
                lease: lease.clone(),
                item,
                action,
            },
            Purpose::QueueItem,
        )?;
        self.backend_authority
            .as_mut()
            .unwrap()
            .item_operations
            .push((request, lease));
        Ok(())
    }
    pub(crate) fn child_control_available(&self, id: &SessionId) -> bool {
        self.sessions.contains_key(id)
            && self
                .backend_authority
                .as_ref()
                .is_some_and(|authority| authority.leases.contains_key(id))
    }
    pub(crate) fn begin_child_steering(
        &mut self,
        id: &SessionId,
        target: octarium_domain::session::subagents::observation::ObservationTarget,
        text: String,
    ) -> Result<
        octarium_domain::session::subagents::observation::ObservationSteerRequest,
        CommandFeedback,
    > {
        let request = self
            .typed_backend_handle()
            .ok_or(CommandFeedback::Disconnected)?
            .new_subagent_steering_for(&self.backend_key(id)?, target, text)
            .map_err(|_| CommandFeedback::InvalidCommand)?;
        self.dispatch_child_control(id, request.clone())?;
        Ok(request)
    }

    pub(crate) fn refresh_child_control_receipt(
        &mut self,
        id: &SessionId,
        request: &octarium_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<(), CommandFeedback> {
        let mut request = request.clone();
        request.receipt_only = true;
        self.dispatch_child_control(id, request)
    }

    pub(crate) fn child_control_dispatch(
        &self,
        id: &SessionId,
        request_id: &str,
    ) -> Option<&super::inspection::InspectionDispatchState> {
        self.backend_authority
            .as_ref()?
            .child_controls
            .get(request_id)
            .filter(|(owner, _)| owner == id)
            .map(|(_, state)| state)
    }

    fn dispatch_child_control(
        &mut self,
        id: &SessionId,
        request: octarium_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<(), CommandFeedback> {
        let authority = self
            .backend_authority
            .as_ref()
            .ok_or(CommandFeedback::NotRunning)?;
        if !authority.withdrawals.is_empty() {
            return Err(CommandFeedback::Busy);
        }
        if authority.child_controls.len() >= 128
            && !authority.child_controls.contains_key(&request.request_id)
        {
            return Err(CommandFeedback::Backpressure);
        }
        if authority.requests.values().any(|pending| matches!(&pending.purpose, Purpose::Steering(existing) if existing.request_id == request.request_id)) {
            return Err(CommandFeedback::Busy);
        }
        let lease = authority
            .leases
            .get(id)
            .cloned()
            .ok_or(CommandFeedback::NotRunning)?;
        let command = Command::SteerSubagentObservation {
            lease,
            request: request.clone(),
        };
        self.retain_backend_command(id, command, Purpose::Steering(request.clone()))?;
        self.backend_authority
            .as_mut()
            .unwrap()
            .child_controls
            .insert(
                request.request_id,
                (
                    id.clone(),
                    super::inspection::InspectionDispatchState::Discovering,
                ),
            );
        Ok(())
    }

    pub(super) fn cancel_backend_inspection(
        &mut self,
        id: &SessionId,
        generation: u64,
        request_id: String,
    ) {
        if let Some(mut lease) = self
            .backend_authority
            .as_ref()
            .and_then(|authority| authority.leases.get(id))
            .cloned()
        {
            lease.generation = generation;
            self.backend_authority
                .as_mut()
                .unwrap()
                .withdrawals
                .push_back((id.clone(), lease, request_id));
            self.drive_inspection_withdrawals();
        }
    }

    pub(crate) fn refresh_subagent_observation(
        &mut self,
        id: &SessionId,
    ) -> Result<crate::ObservationRefreshReceipt, CommandFeedback> {
        let lease = self
            .backend_authority
            .as_ref()
            .and_then(|a| a.leases.get(id))
            .cloned()
            .ok_or(CommandFeedback::NotRunning)?;
        if self
            .backend_authority
            .as_ref()
            .unwrap()
            .requests
            .values()
            .any(|pending| {
                pending.session == *id
                    && matches!(pending.purpose, Purpose::ObservationRefresh { .. })
            })
        {
            return Err(CommandFeedback::Busy);
        }
        let outcome = std::rc::Rc::new(std::cell::RefCell::new(None));
        let request = self.retain_backend_command(
            id,
            Command::RefreshSubagentObservation {
                lease: lease.clone(),
            },
            Purpose::ObservationRefresh {
                lease: lease.clone(),
                outcome: outcome.clone(),
            },
        )?;
        Ok(crate::ObservationRefreshReceipt {
            request,
            lease,
            outcome,
        })
    }

    fn drive_inspection_withdrawals(&mut self) {
        for _ in 0..super::LIFECYCLE_QUOTA {
            let Some((id, lease, request_id)) = self
                .backend_authority
                .as_mut()
                .unwrap()
                .withdrawals
                .pop_front()
            else {
                break;
            };
            let result = self.retain_backend_command(
                &id,
                Command::CancelSubagentInspection {
                    lease: lease.clone(),
                    request_id: request_id.clone(),
                },
                Purpose::Mutation,
            );
            if matches!(
                result,
                Err(CommandFeedback::Busy | CommandFeedback::Backpressure)
            ) {
                self.backend_authority
                    .as_mut()
                    .unwrap()
                    .withdrawals
                    .push_back((id, lease, request_id));
                break;
            }
        }
    }

    pub(super) fn dispatch_backend_inspection(
        &mut self,
        id: &SessionId,
        request: octarium_domain::session::subagents::SubagentInspectionRequest,
    ) -> Result<String, CommandFeedback> {
        if !self
            .backend_authority
            .as_ref()
            .unwrap()
            .withdrawals
            .is_empty()
        {
            return Err(CommandFeedback::Busy);
        }
        let lease = self
            .backend_authority
            .as_ref()
            .and_then(|authority| authority.leases.get(id))
            .cloned()
            .ok_or(CommandFeedback::NotRunning)?;
        let command = match &request {
            octarium_domain::session::subagents::SubagentInspectionRequest::Observation(
                request,
            ) => Command::InspectSubagentObservation {
                lease,
                request: request.clone(),
            },
        };
        let receipt = self.retain_backend_command(id, command, Purpose::Inspection(request))?;
        Ok(format!("backend-{}", receipt.sequence))
    }

    /// Bind before opening any presentation resource. Legacy runtime jobs are
    /// excluded from this controller's command and drain paths after adoption.
    pub(crate) fn bind_backend_authority(
        &mut self,
        backend: BackendHandle,
        workspace: WorkspaceKey,
        wake: Option<Wake>,
    ) -> Result<(), BackendError> {
        if !self.sessions.is_empty() {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "session presentation is already retained",
            ));
        }
        if self.backend_authority.is_some() {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "Backend authority is already bound",
            ));
        }
        let mut client = super::typed_client::TypedSessionClient::new(backend, workspace, wake)?;
        match client.bootstrap() {
            Ok(snapshot) => client.retain_observation(ClientObservation::Snapshot(snapshot)),
            Err(error) if error.code == ErrorCode::Busy => {}
            Err(error) => return Err(error),
        }
        self.typed_client = Some(client);
        self.backend_authority = Some(BackendAuthority::default());
        Ok(())
    }

    pub(crate) fn backend_key(&self, id: &SessionId) -> Result<SessionKey, CommandFeedback> {
        if !self.sessions.contains_key(id) {
            return Err(CommandFeedback::NotOpen);
        }
        let client = self
            .typed_client
            .as_ref()
            .ok_or(CommandFeedback::Disconnected)?;
        Ok(SessionKey {
            workspace: client.workspace().clone(),
            session: id.clone(),
        })
    }

    fn retain_backend_command(
        &mut self,
        id: &SessionId,
        command: Command,
        purpose: Purpose,
    ) -> Result<RequestId, CommandFeedback> {
        let incarnation = self
            .sessions
            .get(id)
            .ok_or(CommandFeedback::NotOpen)?
            .open_token;
        let request = self
            .typed_client
            .as_mut()
            .ok_or(CommandFeedback::Disconnected)?
            .command(command)
            .map_err(feedback)?;
        self.backend_authority
            .as_mut()
            .expect("authority required")
            .requests
            .insert(
                request.clone(),
                Pending {
                    session: id.clone(),
                    incarnation,
                    purpose,
                    prompt_superseded: false,
                },
            );
        Ok(request)
    }

    pub(super) fn open_backend_session<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) {
        let retained = self
            .backend_authority
            .as_ref()
            .and_then(|authority| authority.snapshots.get(id))
            .cloned();
        if let Some((cursor, snapshot)) = retained {
            self.adopt_backend_session(cursor, snapshot, cx);
        }
        self.typed_client
            .as_mut()
            .expect("authority required")
            .refresh_observations();
        let result = self.backend_key(id).and_then(|session| {
            let owned = &self.sessions[id];
            let source = owned.opening_source.clone().map_err(feedback)?;
            let workspace_root = owned.opening_workspace_root.clone();
            let command = match self.sessions[id].initial_state.clone() {
                Some(initial) => Command::OpenSessionInitialized {
                    session,
                    source,
                    workspace_root,
                    initial,
                },
                None => Command::OpenSessionAt {
                    session,
                    source,
                    workspace_root,
                },
            };
            let scope = self.sessions[id].open_log_scope.clone();
            if let Some(scope) = scope {
                scope.run(|| self.retain_backend_command(id, command, Purpose::Open))
            } else {
                self.retain_backend_command(id, command, Purpose::Open)
            }
        });
        match result {
            Ok(_) => {
                self.sessions
                    .get_mut(id)
                    .expect("retained opening")
                    .history_loading = true;
            }
            Err(CommandFeedback::Busy | CommandFeedback::Backpressure) => {
                let authority = self.backend_authority.as_mut().expect("authority required");
                if !authority.unadmitted_openings.contains(id) {
                    authority.unadmitted_openings.push_back(id.clone());
                }
                self.sessions
                    .get_mut(id)
                    .expect("retained opening")
                    .history_loading = true;
            }
            Err(error) => {
                if let Some(owned) = self.sessions.get_mut(id) {
                    let token = owned.open_token;
                    owned.open_log_scope = None;
                    self.observe_restore_open(
                        id,
                        token,
                        super::restoration::RestoreOutcome::Failed,
                    );
                }
                self.backend_failure(id, &error, true, cx);
            }
        }
    }

    pub(super) fn submit_backend_prompt<C: AppContext>(
        &mut self,
        id: &SessionId,
        text: &str,
        images: Vec<crate::domain::session::PromptImage>,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        use crate::domain::session::DraftMode;
        if text.trim().is_empty() && images.is_empty() {
            return Err(CommandFeedback::InvalidCommand);
        }
        let resource = self.resource(id).cloned().ok_or(CommandFeedback::NotOpen)?;
        if !resource.read_with(cx, |resource, _| resource.drafts_ready()) {
            return Err(CommandFeedback::Busy);
        }
        // Open must precede Prompt in the command queue. Once admitted, the
        // Backend retains the payload while its own opening reads settle.
        if self
            .backend_authority
            .as_ref()
            .expect("authority required")
            .unadmitted_openings
            .contains(id)
        {
            return Err(CommandFeedback::Busy);
        }
        if !resource.read_with(cx, |resource, _| {
            matches!(resource.close_phase(), ClosePhase::Open)
        }) {
            return Err(CommandFeedback::Stopping);
        }
        resource
            .read_with(cx, |resource, _| resource.validate_input(text, &images))
            .map_err(|_| CommandFeedback::InvalidCommand)?;
        let delivery = resource.read_with(cx, |resource, _| resource.delivery());
        let slot = delivery.slot;
        let mode = delivery.mode.ok_or(CommandFeedback::Busy)?;
        if self
            .backend_authority
            .as_ref()
            .unwrap()
            .requests
            .values()
            .any(|pending| {
                pending.session == *id
                    && matches!(pending.purpose, Purpose::Prompt { slot: original, .. }
                            if slot != DraftMode::Prompt || original != DraftMode::Prompt)
            })
        {
            return Err(CommandFeedback::Busy);
        }
        let session = self.backend_key(id)?;
        let request = self.retain_backend_command(
            id,
            Command::PromptWithImages {
                session,
                text: text.into(),
                images: images.clone(),
                mode,
            },
            Purpose::Prompt {
                text: text.into(),
                images,
                slot,
            },
        )?;
        // Backend owns unsent version replacement and identical observers.
        // Only the latest admitted UI observer owns draft recovery/feedback;
        // cancelled predecessors must not restore superseded payloads.
        for (other, pending) in &mut self.backend_authority.as_mut().unwrap().requests {
            if *other != request
                && pending.session == *id
                && matches!(pending.purpose, Purpose::Prompt { .. })
            {
                pending.prompt_superseded = true;
            }
        }
        // Backend admission precedes downstream acceptance. The original payload
        // remains owned until the matching receipt clears or restores its slot.
        Err(CommandFeedback::Deferred)
    }

    pub(super) fn backend_settings<C: AppContext>(
        &mut self,
        id: &SessionId,
        intent: octarium_api::commands::SettingsIntent,
        cx: &mut C,
    ) {
        let result = self.backend_key(id).and_then(|session| {
            self.retain_backend_command(
                id,
                Command::Settings { session, intent },
                Purpose::Mutation,
            )
        });
        if let Err(error) = result {
            self.backend_failure(id, &error, false, cx);
        }
    }

    pub(crate) fn rename_session(
        &mut self,
        id: &SessionId,
        name: String,
        saved: bool,
    ) -> Result<(), CommandFeedback> {
        if saved
            || self
                .backend_authority
                .as_ref()
                .is_some_and(|authority| authority.leases.contains_key(id))
        {
            let session = self.backend_key(id)?;
            self.retain_backend_command(
                id,
                Command::RenameSession { session, name },
                Purpose::Mutation,
            )?;
            Ok(())
        } else {
            self.set_session_title(id, Some(name))
        }
    }

    pub(crate) fn set_session_title(
        &mut self,
        id: &SessionId,
        name: Option<String>,
    ) -> Result<(), CommandFeedback> {
        let session = self.backend_key(id)?;
        self.retain_backend_command(
            id,
            Command::SetSessionTitle { session, name },
            Purpose::Mutation,
        )?;
        Ok(())
    }

    pub(crate) fn ensure_session_runtime(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        let session = self.backend_key(id)?;
        self.retain_backend_command(
            id,
            Command::EnsureSessionRuntime { session },
            Purpose::Mutation,
        )?;
        Ok(())
    }

    pub(super) fn backend_stop_work(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        self.backend_queue_command(id, true).map(|_| ())
    }

    pub(super) fn respond_backend_extension<C: AppContext>(
        &mut self,
        id: &SessionId,
        answer: ExtensionAnswer,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        if self
            .backend_authority
            .as_ref()
            .ok_or(CommandFeedback::Disconnected)?
            .requests
            .values()
            .any(|pending| pending.session == *id && matches!(pending.purpose, Purpose::Extension))
        {
            return Err(CommandFeedback::Busy);
        }
        let resource = self.resource(id).cloned().ok_or(CommandFeedback::NotOpen)?;
        let (lease, version, request) = resource.read_with(cx, |resource, _| {
            let observation = resource
                .typed_observation()
                .ok_or(CommandFeedback::NotRunning)?;
            let lease = observation
                .lease
                .clone()
                .ok_or(CommandFeedback::NotRunning)?;
            let version = observation
                .extension_version
                .ok_or(CommandFeedback::NoExtensionRequest)?;
            let request = resource
                .conversation()
                .ok_or(CommandFeedback::NoExtensionRequest)?
                .pending_extension_request
                .as_ref()
                .ok_or(CommandFeedback::NoExtensionRequest)?
                .id
                .clone();
            Ok::<_, CommandFeedback>((lease, version, request))
        })?;
        self.retain_backend_command(
            id,
            Command::RespondToExtension {
                lease,
                request,
                version,
                answer,
            },
            Purpose::Extension,
        )?;
        Ok(())
    }

    pub(super) fn backend_queue_command(
        &mut self,
        id: &SessionId,
        stop: bool,
    ) -> Result<String, CommandFeedback> {
        let authority = self
            .backend_authority
            .as_ref()
            .ok_or(CommandFeedback::Disconnected)?;
        if let Some((request, pending)) = authority.requests.iter().find(|(_, pending)| {
            pending.session == *id && matches!(pending.purpose, Purpose::Queue { .. })
        }) {
            return if matches!(pending.purpose, Purpose::Queue { stop: original } if original == stop)
            {
                Ok(format!("backend-{}", request.sequence))
            } else {
                Err(CommandFeedback::Busy)
            };
        }
        let lease = authority
            .leases
            .get(id)
            .cloned()
            .ok_or(CommandFeedback::NotRunning)?;
        let command = if stop {
            Command::StopWork { lease }
        } else {
            Command::ClearQueue { lease }
        };
        let request = self.retain_backend_command(id, command, Purpose::Queue { stop })?;
        Ok(format!("backend-{}", request.sequence))
    }

    fn backend_failure<C: AppContext>(
        &mut self,
        id: &SessionId,
        error: &CommandFeedback,
        opening: bool,
        cx: &mut C,
    ) {
        let Some(owned) = self.sessions.get_mut(id) else {
            return;
        };
        owned.feedback = Some(error.clone());
        if opening {
            owned.history_loading = false;
            owned.history_loaded = true;
        }
        self.diagnostic(id, format!("{error:?}"), cx);
    }

    fn adopt_backend_observation<C: AppContext>(
        &mut self,
        observation: ClientObservation,
        cx: &mut C,
    ) -> bool {
        match observation {
            ClientObservation::Snapshot(snapshot) => {
                let authority = self.backend_authority.as_mut().unwrap();
                authority.snapshots.clear();
                authority.late_pending = snapshot
                    .queue_recoveries
                    .into_iter()
                    .filter(|r| r.key.lease.service == snapshot.cursor.service)
                    .collect();
                for session in snapshot.sessions {
                    self.adopt_backend_session(snapshot.cursor.clone(), session, cx);
                }
                true
            }
            ClientObservation::Event(event) => {
                match event.value {
                    octarium_api::events::BackendEvent::SessionChanged(session) => {
                        self.adopt_backend_session(event.cursor, session, cx)
                    }
                    octarium_api::events::BackendEvent::QueueRecoveriesChanged => {
                        self.typed_client.as_mut().unwrap().refresh_observations()
                    }
                    octarium_api::events::BackendEvent::SessionReleased(lease) => {
                        let authority = self.backend_authority.as_mut().unwrap();
                        if authority.snapshots.get(&lease.session.session).is_some_and(
                            |(cursor, snapshot)| {
                                cursor.service == lease.service
                                    && snapshot.key == lease.session
                                    && snapshot.generation == Some(lease.generation)
                            },
                        ) {
                            authority.snapshots.remove(&lease.session.session);
                        }
                        if authority.leases.get(&lease.session.session) == Some(&lease) {
                            authority.leases.remove(&lease.session.session);
                        }
                    }
                    octarium_api::events::BackendEvent::WorkspaceReleased(_) => {
                        let authority = self.backend_authority.as_mut().unwrap();
                        authority.snapshots.clear();
                        authority.leases.clear();
                    }
                    _ => {}
                }
                true
            }
            ClientObservation::Closed => {
                let authority = self.backend_authority.as_mut().unwrap();
                authority.snapshots.clear();
                authority.leases.clear();
                true
            }
            ClientObservation::Empty | ClientObservation::Ignored => false,
        }
    }

    fn adopt_backend_session<C: AppContext>(
        &mut self,
        cursor: octarium_api::identity::EventCursor,
        snapshot: std::sync::Arc<octarium_api::snapshots::SessionSnapshot>,
        cx: &mut C,
    ) {
        let id = snapshot.key.session.clone();
        if self.typed_client.as_ref().is_none_or(|client| {
            client.workspace() != &snapshot.key.workspace || client.service() != &cursor.service
        }) || cursor
            .service
            .validate_workspace(&snapshot.key.workspace)
            .is_err()
        {
            return;
        }
        let authority = self.backend_authority.as_mut().expect("authority required");
        if authority.snapshots.get(&id).is_some_and(|(previous, _)| {
            previous.service == cursor.service && previous.revision > cursor.revision
        }) {
            return;
        }
        authority
            .snapshots
            .insert(id.clone(), (cursor.clone(), snapshot.clone()));
        let generation = snapshot.generation;
        let lease = snapshot
            .generation
            .map(|generation| octarium_api::identity::RuntimeLease {
                service: cursor.service.clone(),
                session: snapshot.key.clone(),
                generation,
            });
        let Some(owned) = self.sessions.get_mut(&id) else {
            return;
        };
        let queue = snapshot.queue.clone();
        let mut adopted = false;
        let result = owned.resource.update(cx, |resource, cx| {
            let changed = resource.adopt_typed_observation(cursor, snapshot)?;
            adopted = changed;
            if changed {
                cx.notify();
            }
            Ok::<_, BackendError>(
                resource
                    .typed_observation()
                    .is_some_and(|observation| observation.initial_ready),
            )
        });
        match result {
            Ok(ready) => {
                if adopted {
                    let cards = queue
                        .into_iter()
                        .map(|card| super::QueueCard {
                            target: super::QueueTarget {
                                generation: card.item.lease().generation,
                                request: String::new(),
                                item: Some(card.item),
                            },
                            text: card.text,
                            images: card.image_count,
                            mutable: card.mutable,
                        })
                        .collect();
                    owned
                        .panel
                        .update(cx, |panel, cx| panel.set_queue_cards(cards, false, cx));
                }
                owned.history_loading = !ready;
                owned.history_loaded = ready;
                let leases = &mut self
                    .backend_authority
                    .as_mut()
                    .expect("authority required")
                    .leases;
                if let Some(lease) = lease {
                    leases.insert(id.clone(), lease);
                } else {
                    leases.remove(&id);
                }
                if adopted {
                    self.retain_inspection_generation(&id, generation);
                }
            }
            Err(error) => owned.feedback = Some(feedback(error)),
        }
    }

    pub(super) fn synchronize_recovery_custody(&mut self) {
        if self
            .typed_client
            .as_mut()
            .is_some_and(|client| client.take_recovery_withdrawn())
        {
            let authority = self.backend_authority.as_mut().unwrap();
            authority.requests.retain(|_, pending| {
                !matches!(
                    &pending.purpose,
                    Purpose::RecoveryClaim(_) | Purpose::RecoveryAck(..)
                )
            });
            authority.late_claimed.clear();
            authority.recovery_acks.clear();
            authority.refused_acks.clear();
            authority.claim_retries = RecoveryRetries::default();
            authority.ack_retries = RecoveryRetries::default();
        }
    }

    fn drive_recovery_claims(&mut self, now: Instant) {
        if !self
            .typed_client
            .as_ref()
            .is_some_and(|client| client.recovery_ready())
        {
            return;
        }
        let pending = self
            .backend_authority
            .as_ref()
            .unwrap()
            .late_pending
            .clone();
        for recovery in pending {
            let key = recovery.key;
            let id = key.lease.session.session.clone();
            if self.backend_key(&id).ok().as_ref() != Some(&key.lease.session)
                || self.backend_close_key(&id).is_some()
            {
                continue;
            }
            let authority = self.backend_authority.as_ref().unwrap();
            if authority.late_acknowledged.contains(&key)
                || !authority.claim_retries.ready(&key, now)
                || authority.late_claimed.iter().any(|(r, _)| r.key == key)
                || authority.requests.values().any(|pending| matches!(&pending.purpose, Purpose::RecoveryClaim(actual) if actual == &key))
            {
                continue;
            }
            if self
                .retain_backend_command(
                    &id,
                    Command::ClaimQueueRecovery { key: key.clone() },
                    Purpose::RecoveryClaim(key.clone()),
                )
                .is_err()
            {
                self.backend_authority
                    .as_mut()
                    .unwrap()
                    .claim_retries
                    .failed(&key, now, false);
            }
        }
    }

    fn adopt_late_recoveries<C: AppContext>(&mut self, cx: &mut C) {
        if !self
            .typed_client
            .as_ref()
            .is_some_and(|client| client.recovery_ready())
        {
            return;
        }
        let recoveries = self
            .backend_authority
            .as_ref()
            .unwrap()
            .late_claimed
            .clone();
        for (recovery, claim) in recoveries {
            let id = recovery.key.lease.session.session.clone();
            if self.backend_key(&id).ok().as_ref() != Some(&recovery.key.lease.session) {
                continue;
            }
            let resource = self.resource(&id).expect("owned recovery session");
            if !resource.read_with(cx, |resource, _| resource.drafts_ready()) {
                continue;
            }
            if !resource.read_with(cx, |resource, _| {
                resource.has_adopted_queue_recovery(&recovery.key)
            }) {
                // A close intent fences new imports. Already imported work can
                // still commit and ACK, but unimported custody is not discarded.
                if self.backend_close_key(&id).is_some() {
                    continue;
                }
                // Flush the visible editor before appending independently
                // returned text and every image occurrence.
                self.sessions[&id]
                    .panel
                    .update(cx, |panel, cx| panel.prepare_queue_restoration(cx));
                self.resource(&id).unwrap().update(cx, |resource, cx| {
                    use octarium_api::commands::PromptMode;

                    use crate::domain::session::DraftMode;
                    let idle = !resource.uses_queue_drafts();
                    for (mode, slot) in [
                        (PromptMode::Prompt, DraftMode::Prompt),
                        (PromptMode::Steer, DraftMode::Steer),
                        (PromptMode::FollowUp, DraftMode::FollowUp),
                    ] {
                        let payloads: Vec<_> = recovery
                            .payloads
                            .iter()
                            .filter(|payload| {
                                if idle {
                                    slot == DraftMode::Prompt
                                } else {
                                    payload.mode == mode
                                }
                            })
                            .collect();
                        if payloads.is_empty() {
                            continue;
                        }
                        let returned = payloads
                            .iter()
                            .map(|p| p.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        let drafts = resource.drafts_mut();
                        let current = drafts.draft(slot);
                        let text = if current.is_empty() {
                            returned
                        } else {
                            // A nonempty batch owns a caption occurrence even
                            // when its joined text is empty.
                            format!("{current}\n\n{returned}")
                        };
                        let mut images = drafts.draft_images(slot).to_vec();
                        images.extend(payloads.iter().flat_map(|p| p.images.clone()));
                        drafts.set_draft(slot, text);
                        drafts.set_draft_images(slot, images);
                    }
                    resource.record_adopted_queue_recovery(recovery.key.clone());
                    cx.notify();
                });
                self.stage_draft_import(&id, cx);
            }
            if !self.draft_import_is_durable(&recovery.key) {
                continue;
            }
            let authority = self.backend_authority.as_mut().unwrap();
            if !authority
                .recovery_acks
                .iter()
                .any(|(key, _)| key == &recovery.key)
            {
                authority.recovery_acks.push((recovery.key, claim));
            }
        }
    }

    fn drive_recovery_acks(&mut self, now: Instant) {
        if !self
            .typed_client
            .as_ref()
            .is_some_and(|client| client.recovery_ready())
        {
            return;
        }
        let pending = self
            .backend_authority
            .as_ref()
            .unwrap()
            .recovery_acks
            .clone();
        for (key, claim) in pending {
            let authority = self.backend_authority.as_ref().unwrap();
            if authority.refused_acks.contains(&key) || !authority.ack_retries.ready(&key, now) {
                continue;
            }
            if self
                .backend_authority
                .as_ref()
                .unwrap()
                .requests
                .values()
                .any(|p| matches!(&p.purpose, Purpose::RecoveryAck(actual, _) if actual == &key))
            {
                continue;
            }
            // Admission refusal keeps the original token, with bounded backoff.
            if self
                .retain_backend_command(
                    &key.lease.session.session.clone(),
                    Command::AcknowledgeQueueRecovery {
                        key: key.clone(),
                        claim: claim.clone(),
                    },
                    Purpose::RecoveryAck(key.clone(), claim),
                )
                .is_err()
            {
                self.backend_authority
                    .as_mut()
                    .unwrap()
                    .ack_retries
                    .failed(&key, now, false);
            }
        }
    }

    pub(super) fn drain_backend<C: AppContext>(
        &mut self,
        budget: super::Duration,
        now: impl Fn() -> Instant,
        cx: &mut C,
    ) -> DrainResult {
        let started = now();
        self.drive_inspection_withdrawals();
        let mut changed = self
            .typed_client
            .as_mut()
            .is_some_and(|client| client.poll_catalog_completion());
        changed |= self.drive_backend_closes(cx);
        let retry = self
            .backend_authority
            .as_mut()
            .expect("authority required")
            .unadmitted_openings
            .pop_front();
        if let Some(id) = retry {
            self.open_backend_session(&id, cx);
        }
        if let Some(client) = &mut self.typed_client {
            changed |= client.poll_commands(super::LIFECYCLE_QUOTA);
        }
        for _ in 0..super::LIFECYCLE_QUOTA {
            let Some(outcome) = self
                .typed_client
                .as_mut()
                .and_then(|client| client.take_command())
            else {
                break;
            };
            let Some(pending) = self
                .backend_authority
                .as_mut()
                .expect("authority required")
                .requests
                .remove(&outcome.request)
            else {
                continue;
            };
            if let Purpose::RecoveryClaim(key) = &pending.purpose {
                let authority = self.backend_authority.as_mut().unwrap();
                // Never erase current discovery because an older attempt was
                // Busy or its response was lost. Same-consumer claims are
                // idempotent and bounded retry is independent of publication.
                authority.claim_retries.failed(key, started, false);
                if outcome.correlated
                    && let Ok(CommandResult::QueueRecoveryClaimed {
                        request,
                        key: actual,
                        claim,
                        payloads,
                    }) = outcome.result
                    && request == outcome.request
                    && &actual == key
                {
                    authority.claim_retries.clear(key);
                    authority.late_claimed.push((
                        octarium_api::commands::QueueRecoverySnapshot {
                            key: actual,
                            payloads,
                        },
                        claim,
                    ));
                }
                changed = true;
                continue;
            }
            if let Purpose::RecoveryAck(key, claim) = &pending.purpose {
                if outcome.correlated
                    && matches!(&outcome.result, Ok(CommandResult::QueueRecoveryAcknowledged { request, key: actual, claim: actual_claim }) if request == &outcome.request && actual == key && actual_claim == claim)
                {
                    let authority = self.backend_authority.as_mut().unwrap();
                    authority.ack_retries.clear(key);
                    authority.recovery_acks.retain(|(k, _)| k != key);
                    authority.late_claimed.retain(|(r, _)| &r.key != key);
                    authority.late_acknowledged.push(key.clone());
                } else if outcome.correlated
                    && matches!(&outcome.result, Err(error) if matches!(error.code, ErrorCode::Denied | ErrorCode::NotFound | ErrorCode::InvalidInput | ErrorCode::Closed))
                {
                    // Keep the imported draft and its receipt, but do not spin
                    // forever on a token the authority permanently refused.
                    self.backend_authority
                        .as_mut()
                        .unwrap()
                        .refused_acks
                        .push(key.clone());
                } else {
                    self.backend_authority
                        .as_mut()
                        .unwrap()
                        .ack_retries
                        .failed(key, started, true);
                }
                changed = true;
                continue;
            }
            if let Purpose::Close { key, step } = pending.purpose {
                self.complete_backend_close(key, step, outcome, cx);
                changed = true;
                continue;
            }
            if let Purpose::ObservationRefresh {
                lease,
                outcome: receipt,
            } = &pending.purpose
            {
                let current = self
                    .sessions
                    .get(&pending.session)
                    .is_some_and(|owned| owned.open_token == pending.incarnation)
                    && self
                        .backend_authority
                        .as_ref()
                        .unwrap()
                        .leases
                        .get(&pending.session)
                        == Some(lease);
                let result = if !current {
                    Err(BackendError::new(
                        ErrorCode::StaleGeneration,
                        "Refresh belongs to a retired session runtime",
                    ))
                } else {
                    match outcome.result {
                        Ok(CommandResult::Applied { .. }) if outcome.correlated => Ok(()),
                        Err(error) => Err(error),
                        _ => Err(BackendError::new(
                            ErrorCode::InvalidInput,
                            "Invalid refresh receipt",
                        )),
                    }
                };
                *receipt.borrow_mut() = Some(result);
                // A retired runtime still settles this presentation's original
                // receipt. Notify its current incarnation without projecting an
                // old completion into a replacement session.
                if self
                    .sessions
                    .get(&pending.session)
                    .is_some_and(|owned| owned.open_token == pending.incarnation)
                    && let Some(resource) = self.resource(&pending.session)
                {
                    resource.update(cx, |_, cx| cx.notify());
                }
                changed = true;
                continue;
            }
            if matches!(pending.purpose, Purpose::Open) {
                let result = if !outcome.correlated {
                    super::restoration::RestoreOutcome::Abandoned
                } else if matches!(&outcome.result, Ok(CommandResult::SessionOpened(_))) {
                    super::restoration::RestoreOutcome::Opened
                } else {
                    super::restoration::RestoreOutcome::Failed
                };
                self.observe_restore_open(&pending.session, pending.incarnation, result);
                if let Some(owned) = self.sessions.get_mut(&pending.session)
                    && owned.open_token == pending.incarnation
                {
                    owned.open_log_scope = None;
                }
            }
            if !self
                .sessions
                .get(&pending.session)
                .is_some_and(|owned| owned.open_token == pending.incarnation)
            {
                continue;
            }
            let _owner = outcome.owner;
            if pending.prompt_superseded {
                changed = true;
                continue;
            }
            let Some(resource) = self.resource(&pending.session).cloned() else {
                continue;
            };
            if matches!(pending.purpose, Purpose::QueueItem) {
                self.sessions[&pending.session]
                    .panel
                    .update(cx, |panel, cx| panel.finish_queue_action(cx));
            }
            match (&pending.purpose, &outcome.result) {
                (Purpose::Steering(request), result) => {
                    let state = match result {
                        Ok(CommandResult::ChildSteeringDispatched { .. }) if outcome.correlated => {
                            super::inspection::InspectionDispatchState::Sent
                        }
                        Err(error) => super::inspection::InspectionDispatchState::Unavailable(
                            feedback(error.clone()),
                        ),
                        _ => super::inspection::InspectionDispatchState::Unavailable(
                            CommandFeedback::InvalidCommand,
                        ),
                    };
                    self.backend_authority
                        .as_mut()
                        .unwrap()
                        .child_controls
                        .insert(request.request_id.clone(), (pending.session.clone(), state));
                    resource.update(cx, |_, cx| cx.notify());
                }
                (Purpose::Inspection(request), result) => {
                    if let Some(inspection) = self
                        .inspections
                        .get_mut(&(pending.session.clone(), request.request_id().to_owned()))
                        && inspection.request == *request
                    {
                        inspection.state = match result {
                            Ok(CommandResult::ObservationInspectionDispatched { .. }) => {
                                super::inspection::InspectionDispatchState::Sent
                            }
                            Err(error) => super::inspection::InspectionDispatchState::Unavailable(
                                feedback(error.clone()),
                            ),
                            _ => super::inspection::InspectionDispatchState::Unavailable(
                                CommandFeedback::InvalidCommand,
                            ),
                        };
                    }
                    resource.update(cx, |_, cx| cx.notify());
                }
                (Purpose::Prompt { text, images, slot }, Ok(CommandResult::Delivered(_))) => {
                    resource.update(cx, |resource, cx| {
                        resource.drafts_mut().replace_if_matches(
                            *slot,
                            text,
                            images,
                            String::new(),
                            Vec::new(),
                        );
                        cx.notify();
                    })
                }
                (Purpose::Prompt { text, images, slot }, Err(_)) => {
                    resource.update(cx, |resource, cx| {
                        resource
                            .drafts_mut()
                            .restore_payload(*slot, text.clone(), images.clone());
                        cx.notify();
                    })
                }
                (Purpose::QueueItem, Ok(CommandResult::QueueItemChanged(receipt))) => {
                    let identity = (receipt.operation.clone(), receipt.lease.clone());
                    let authority = self.backend_authority.as_mut().unwrap();
                    if !authority.recovered.contains(&identity) {
                        authority.recovered.push(identity);
                        self.sessions[&pending.session]
                            .panel
                            .update(cx, |panel, cx| panel.prepare_queue_restoration(cx));
                        resource.update(cx, |resource, cx| {
                            use octarium_api::commands::{
                                PromptMode, QueueItemAction, QueueItemDisposition,
                            };

                            use crate::domain::session::DraftMode;
                            let edit_slot = if !resource.uses_queue_drafts() {
                                Some(DraftMode::Prompt)
                            } else {
                                (receipt.action == QueueItemAction::Edit
                                    && receipt.disposition == QueueItemDisposition::Applied)
                                    .then(|| match resource.composer_mode() {
                                        super::ComposerMode::Steer => DraftMode::Steer,
                                        super::ComposerMode::FollowUp => DraftMode::FollowUp,
                                    })
                            };
                            for (mode, slot) in [
                                (PromptMode::Prompt, DraftMode::Prompt),
                                (PromptMode::Steer, DraftMode::Steer),
                                (PromptMode::FollowUp, DraftMode::FollowUp),
                            ] {
                                let payloads: Vec<_> = receipt
                                    .recovery
                                    .iter()
                                    .filter(|p| match edit_slot {
                                        Some(edit_slot) => edit_slot == slot,
                                        None => p.mode == mode,
                                    })
                                    .collect();
                                if !payloads.is_empty() {
                                    let drafts = resource.drafts_mut();
                                    let current = drafts.draft(slot).to_owned();
                                    let returned = payloads
                                        .iter()
                                        .map(|p| p.text.as_str())
                                        .collect::<Vec<_>>()
                                        .join("\n\n");
                                    let text = if current.is_empty() {
                                        returned
                                    } else if returned.is_empty() {
                                        current
                                    } else {
                                        format!("{current}\n\n{returned}")
                                    };
                                    let mut images = drafts.draft_images(slot).to_vec();
                                    images.extend(payloads.iter().flat_map(|p| p.images.clone()));
                                    drafts.set_draft(slot, text);
                                    drafts.set_draft_images(slot, images);
                                }
                            }
                            cx.notify();
                        });
                    }
                }
                (Purpose::Queue { .. }, Ok(CommandResult::QueueControlled(receipt))) => {
                    let identity = (receipt.operation.clone(), receipt.lease.clone());
                    let authority = self.backend_authority.as_mut().unwrap();
                    if !authority.item_operations.contains(&identity)
                        && !authority.recovered.contains(&identity)
                    {
                        authority.recovered.push(identity);
                        if let Ok(returned) = &receipt.clear {
                            self.restore_returned_queue(&pending.session, returned, cx);
                        }
                    }
                }
                _ => {}
            }
            if matches!(&pending.purpose, Purpose::Open) && outcome.result.is_ok() {
                self.sessions
                    .get_mut(&pending.session)
                    .unwrap()
                    .initial_state = None;
            }
            let error = match outcome.result {
                Err(error) => Some(error),
                Ok(CommandResult::QueueItemChanged(receipt)) => receipt.error,
                Ok(CommandResult::StopAfterQueueReconciliation { error, abort, .. }) => {
                    error.or_else(|| abort.and_then(Result::err))
                }
                Ok(CommandResult::QueueControlled(receipt)) => receipt
                    .clear
                    .err()
                    .or_else(|| receipt.abort.and_then(Result::err)),
                Ok(_) => None,
            };
            if let Some(error) = error
                && !matches!(
                    pending.purpose,
                    Purpose::Inspection(_) | Purpose::Steering(_)
                )
            {
                if matches!(pending.purpose, Purpose::Prompt { .. }) {
                    self.sessions.get_mut(&pending.session).unwrap().feedback =
                        Some(feedback(error.clone()));
                    self.diagnostic(&pending.session, error.to_string(), cx);
                } else {
                    self.backend_failure(
                        &pending.session,
                        &feedback(error),
                        matches!(pending.purpose, Purpose::Open),
                        cx,
                    );
                }
            }
        }
        let mut processed = 0;
        while processed < EVENT_QUOTA {
            if processed > 0 && now().saturating_duration_since(started) >= budget {
                break;
            }
            let observation = match self
                .typed_client
                .as_mut()
                .expect("authority requires client")
                .poll_observation()
            {
                Ok(ClientObservation::Empty) | Err(_) => break,
                Ok(observation) => observation,
            };
            processed += 1;
            changed |= self.adopt_backend_observation(observation, cx);
        }
        // One bounded lookahead schedules another frame only for actual work.
        let deferred = match self
            .typed_client
            .as_mut()
            .expect("authority requires client")
            .poll_observation()
        {
            Ok(ClientObservation::Empty) | Err(_) => 0,
            Ok(observation) => {
                self.typed_client
                    .as_mut()
                    .unwrap()
                    .retain_observation(observation);
                1
            }
        };
        self.synchronize_recovery_custody();
        self.drive_recovery_claims(started);
        self.adopt_late_recoveries(cx);
        self.drive_recovery_acks(started);
        let authority = self.backend_authority.as_ref().unwrap();
        let next_retry = authority
            .claim_retries
            .0
            .iter()
            .filter(|(key, _, _)| {
                self.typed_client
                    .as_ref()
                    .is_some_and(|client| client.recovery_ready())
                    && self.backend_key(&key.lease.session.session).ok().as_ref()
                        == Some(&key.lease.session)
                    && authority.late_pending.iter().any(|r| r.key == *key)
                    && !authority.late_claimed.iter().any(|(r, _)| r.key == *key)
                    && !authority.requests.values().any(
                        |p| matches!(&p.purpose, Purpose::RecoveryClaim(actual) if actual == key),
                    )
            })
            .chain(authority.ack_retries.0.iter().filter(|(key, _, _)| {
                self.typed_client
                    .as_ref()
                    .is_some_and(|client| client.recovery_ready())
                    && self.backend_key(&key.lease.session.session).ok().as_ref()
                        == Some(&key.lease.session)
                    && authority
                        .recovery_acks
                        .iter()
                        .any(|(actual, _)| actual == key)
                    && !authority.refused_acks.contains(key)
                    && !authority.requests.values().any(
                        |p| matches!(&p.purpose, Purpose::RecoveryAck(actual, _) if actual == key),
                    )
            }))
            .map(|(_, _, due)| *due)
            .min();
        DrainResult {
            processed,
            deferred,
            poll_scheduled: false,
            next_retry,
            needs_frame: changed
                || deferred > 0
                || self
                    .backend_authority
                    .as_ref()
                    .unwrap()
                    .recovery_acks
                    .iter()
                    .any(|(key, _)| {
                        let authority = self.backend_authority.as_ref().unwrap();
                        self.typed_client.as_ref().is_some_and(|client| client.recovery_ready())
                            && self.sessions.contains_key(&key.lease.session.session)
                            && !authority.refused_acks.contains(key)
                            && authority.ack_retries.ready(key, started)
                            && !authority.requests.values().any(|pending| matches!(&pending.purpose, Purpose::RecoveryAck(actual, _) if actual == key))
                    }),
        }
    }
}

fn feedback(error: BackendError) -> CommandFeedback {
    match error.code {
        ErrorCode::Busy => CommandFeedback::Busy,
        ErrorCode::QueueFull | ErrorCode::Backpressure => CommandFeedback::Backpressure,
        ErrorCode::NotOpen => CommandFeedback::NotOpen,
        ErrorCode::NotRunning => CommandFeedback::NotRunning,
        ErrorCode::Starting => CommandFeedback::Starting,
        ErrorCode::Stopping => CommandFeedback::Stopping,
        ErrorCode::Closed => CommandFeedback::Disconnected,
        ErrorCode::ExpiredExtension => CommandFeedback::ExpiredExtension,
        ErrorCode::InvalidInput | ErrorCode::Unsupported => CommandFeedback::InvalidCommand,
        _ => CommandFeedback::StartFailed(error.to_string()),
    }
}
