//! Backend execution authority with retained GPUI presentation entities.
use super::{
    AppContext, ClosePhase, CommandFeedback, DrainResult, EVENT_QUOTA, Instant, SessionController,
    SessionId, SessionRuntime, typed_client::ClientObservation,
};
use minipi_api::{
    BackendError, BackendHandle, Command, CommandResult, ErrorCode, RequestId, SessionKey, Wake,
    WorkspaceKey,
};
use std::collections::{HashMap, VecDeque};

mod close;
pub(in crate::ui) use close::{CloseDecisionStatus, CloseIntentKey};

#[derive(Default)]
pub(super) struct BackendAuthority {
    requests: HashMap<RequestId, Pending>,
    unadmitted_openings: VecDeque<SessionId>,
    leases: HashMap<SessionId, minipi_api::identity::RuntimeLease>,
    closes: close::CloseIntents,
    withdrawals: VecDeque<(SessionId, minipi_api::identity::RuntimeLease, String)>,
    child_controls: HashMap<String, (SessionId, super::inspection::InspectionDispatchState)>,
}

struct Pending {
    session: SessionId,
    incarnation: u64,
    purpose: Purpose,
}

enum Purpose {
    Open,
    Prompt {
        text: String,
        images: Vec<crate::domain::session::PromptImage>,
        slot: crate::domain::session::DraftMode,
    },
    Mutation,
    Queue {
        stop: bool,
    },
    Extension,
    Inspection(minipi_domain::session::subagents::SubagentInspectionRequest),
    Steering(minipi_domain::session::subagents::observation::ObservationSteerRequest),
    Close {
        key: CloseIntentKey,
        step: close::CloseStep,
    },
}

impl<R: SessionRuntime + 'static> SessionController<R> {
    pub(in crate::ui) fn child_control_available(&self, id: &SessionId) -> bool {
        self.sessions.contains_key(id)
            && self
                .backend_authority
                .as_ref()
                .is_some_and(|authority| authority.leases.contains_key(id))
    }
    pub(in crate::ui) fn begin_child_steering(
        &mut self,
        id: &SessionId,
        target: minipi_domain::session::subagents::observation::ObservationTarget,
        text: String,
    ) -> Result<
        minipi_domain::session::subagents::observation::ObservationSteerRequest,
        CommandFeedback,
    > {
        let request = crate::pi::protocol::subagents::observation::new_steer_request(target, text)
            .map_err(|_| CommandFeedback::InvalidCommand)?;
        self.dispatch_child_control(id, request.clone())?;
        Ok(request)
    }

    pub(in crate::ui) fn refresh_child_control_receipt(
        &mut self,
        id: &SessionId,
        request: &minipi_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<(), CommandFeedback> {
        let mut request = request.clone();
        request.receipt_only = true;
        self.dispatch_child_control(id, request)
    }

    pub(in crate::ui) fn child_control_dispatch(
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
        request: minipi_domain::session::subagents::observation::ObservationSteerRequest,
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
        request: minipi_domain::session::subagents::SubagentInspectionRequest,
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
            minipi_domain::session::subagents::SubagentInspectionRequest::Legacy(request) => {
                Command::InspectSubagent {
                    lease,
                    request: request.clone(),
                }
            }
            minipi_domain::session::subagents::SubagentInspectionRequest::Observation(request) => {
                Command::InspectSubagentObservation {
                    lease,
                    request: request.clone(),
                }
            }
        };
        let receipt = self.retain_backend_command(id, command, Purpose::Inspection(request))?;
        Ok(format!("backend-{}", receipt.sequence))
    }

    /// Bind before opening any presentation resource. Legacy runtime jobs are
    /// excluded from this controller's command and drain paths after adoption.
    pub(in crate::ui) fn bind_backend_authority(
        &mut self,
        backend: BackendHandle,
        workspace: WorkspaceKey,
        wake: Option<Wake>,
    ) -> Result<(), BackendError> {
        if !self.sessions.is_empty() || self.poll_in_flight || !self.retiring_starts.is_empty() {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "legacy session ownership is still retained",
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

    fn backend_key(&self, id: &SessionId) -> Result<SessionKey, CommandFeedback> {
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
                },
            );
        Ok(request)
    }

    pub(super) fn open_backend_session<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) {
        self.typed_client
            .as_mut()
            .expect("authority required")
            .refresh_observations();
        let result = self.backend_key(id).and_then(|session| {
            let (source, workspace_root) =
                self.resource(id)
                    .expect("retained opening")
                    .read_with(cx, |resource, _| {
                        let source = resource
                            .summary()
                            .session_file
                            .clone()
                            .map(minipi_api::commands::SessionOpenSource::SavedFile)
                            .unwrap_or(minipi_api::commands::SessionOpenSource::Pathless);
                        (source, resource.summary().workspace_root.clone())
                    });
            self.retain_backend_command(
                id,
                Command::OpenSessionAt {
                    session,
                    source,
                    workspace_root,
                },
                Purpose::Open,
            )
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
            Err(error) => self.backend_failure(id, &error, true, cx),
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
        use minipi_api::commands::PromptMode;
        if text.trim().is_empty() && images.is_empty() {
            return Err(CommandFeedback::InvalidCommand);
        }
        let resource = self.resource(id).cloned().ok_or(CommandFeedback::NotOpen)?;
        if self.sessions[id].history_loading || !self.sessions[id].history_loaded {
            return Err(CommandFeedback::Busy);
        }
        if !resource.read_with(cx, |resource, _| {
            matches!(resource.close_phase(), ClosePhase::Open)
        }) {
            return Err(CommandFeedback::Stopping);
        }
        if self
            .backend_authority
            .as_ref()
            .expect("authority required")
            .requests
            .values()
            .any(|pending| {
                pending.session == *id && matches!(pending.purpose, Purpose::Prompt { .. })
            })
        {
            return Err(CommandFeedback::Busy);
        }
        let (slot, mode) = resource.read_with(cx, |resource, _| {
            if !resource.uses_queue_drafts() {
                return (DraftMode::Prompt, PromptMode::Prompt);
            }
            match resource.composer_mode() {
                super::ComposerMode::Steer => (DraftMode::Steer, PromptMode::Steer),
                super::ComposerMode::FollowUp => (DraftMode::FollowUp, PromptMode::FollowUp),
            }
        });
        let session = self.backend_key(id)?;
        self.retain_backend_command(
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
        // Backend admission precedes downstream acceptance. The original payload
        // remains owned until the matching receipt clears or restores its slot.
        Err(CommandFeedback::Deferred)
    }

    pub(super) fn backend_settings<C: AppContext>(
        &mut self,
        id: &SessionId,
        intent: crate::sessions::SettingsIntent,
        cx: &mut C,
    ) {
        use minipi_api::commands::{ModelChoice, SettingsIntent, ThinkingChoice};
        let intent = match intent {
            crate::sessions::SettingsIntent::Refresh => SettingsIntent::Refresh,
            crate::sessions::SettingsIntent::Retry => SettingsIntent::Retry,
            crate::sessions::SettingsIntent::Model(model) => SettingsIntent::Model(ModelChoice {
                provider: model.provider,
                id: model.id,
            }),
            crate::sessions::SettingsIntent::Thinking(level) => {
                SettingsIntent::Thinking(ThinkingChoice(level.as_str().into()))
            }
        };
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

    pub(super) fn backend_stop_work(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        self.backend_queue_command(id, true).map(|_| ())
    }

    pub(super) fn respond_backend_extension<C: AppContext>(
        &mut self,
        id: &SessionId,
        value: serde_json::Value,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        use minipi_api::commands::ExtensionAnswer;
        if self
            .backend_authority
            .as_ref()
            .expect("authority required")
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
                .pending_extension_request
                .as_ref()
                .ok_or(CommandFeedback::NoExtensionRequest)?
                .id
                .clone();
            Ok::<_, CommandFeedback>((lease, version, request))
        })?;
        let answer = if value.get("cancelled").and_then(serde_json::Value::as_bool) == Some(true) {
            ExtensionAnswer::Cancel
        } else if let Some(confirmed) = value.get("confirmed").and_then(serde_json::Value::as_bool)
        {
            ExtensionAnswer::Confirm(confirmed)
        } else if let Some(text) = value.get("value").and_then(serde_json::Value::as_str) {
            ExtensionAnswer::Text(text.into())
        } else {
            return Err(CommandFeedback::InvalidCommand);
        };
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
        owned.host.last_feedback = Some(error.clone());
        if opening {
            owned.history_loading = false;
            owned.history_loaded = true;
        }
        owned.resource.update(cx, |resource, cx| {
            if opening {
                resource.settings.fail(
                    crate::sessions::SettingsFailureKind::Read,
                    format!("{error:?}"),
                );
            }
            cx.notify();
        });
    }

    fn adopt_backend_observation<C: AppContext>(
        &mut self,
        observation: ClientObservation,
        cx: &mut C,
    ) -> bool {
        match observation {
            ClientObservation::Snapshot(snapshot) => {
                for session in snapshot.sessions {
                    self.adopt_backend_session(snapshot.cursor.clone(), session, cx);
                }
                true
            }
            ClientObservation::Event(event) => {
                if let minipi_api::events::BackendEvent::SessionChanged(session) = event.value {
                    self.adopt_backend_session(event.cursor, *session, cx);
                }
                true
            }
            ClientObservation::Closed => true,
            ClientObservation::Empty | ClientObservation::Ignored => false,
        }
    }

    fn adopt_backend_session<C: AppContext>(
        &mut self,
        cursor: minipi_api::identity::EventCursor,
        snapshot: minipi_api::snapshots::SessionSnapshot,
        cx: &mut C,
    ) {
        let id = snapshot.key.session.clone();
        let lease = snapshot
            .generation
            .map(|generation| minipi_api::identity::RuntimeLease {
                service: cursor.service.clone(),
                session: snapshot.key.clone(),
                generation,
            });
        let Some(owned) = self.sessions.get_mut(&id) else {
            return;
        };
        let result = owned.resource.update(cx, |resource, cx| {
            let changed = resource.adopt_typed_observation(cursor, snapshot)?;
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
                owned.history_loading = !ready;
                owned.history_loaded = ready;
                let leases = &mut self
                    .backend_authority
                    .as_mut()
                    .expect("authority required")
                    .leases;
                if let Some(lease) = lease {
                    leases.insert(id, lease);
                } else {
                    leases.remove(&id);
                }
            }
            Err(error) => owned.host.last_feedback = Some(feedback(error)),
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
            if let Purpose::Close { key, step } = pending.purpose {
                self.complete_backend_close(key, step, outcome, cx);
                changed = true;
                continue;
            }
            if !self
                .sessions
                .get(&pending.session)
                .is_some_and(|owned| owned.open_token == pending.incarnation)
            {
                continue;
            }
            let _owner = outcome.owner;
            let Some(resource) = self.resource(&pending.session).cloned() else {
                continue;
            };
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
                            Ok(
                                CommandResult::InspectionDispatched { .. }
                                | CommandResult::ObservationInspectionDispatched { .. },
                            ) => super::inspection::InspectionDispatchState::Sent,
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
                (Purpose::Queue { .. }, Ok(CommandResult::QueueControlled(receipt))) => resource
                    .update(cx, |resource, cx| {
                        if let Ok(returned) = &receipt.clear {
                            resource.drafts_mut().restore_payload(
                                crate::domain::session::DraftMode::Steer,
                                returned.steering.join("\n\n"),
                                returned.steering_images.clone(),
                            );
                            resource.drafts_mut().restore_payload(
                                crate::domain::session::DraftMode::FollowUp,
                                returned.follow_up.join("\n\n"),
                                returned.follow_up_images.clone(),
                            );
                        }
                        cx.notify();
                    }),
                _ => {}
            }
            let error = match outcome.result {
                Err(error) => Some(error),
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
                self.backend_failure(
                    &pending.session,
                    &feedback(error),
                    matches!(pending.purpose, Purpose::Open),
                    cx,
                );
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
        DrainResult {
            processed,
            deferred,
            poll_scheduled: false,
            needs_frame: changed || deferred > 0,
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
