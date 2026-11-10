use std::num::NonZeroUsize;

use octarium_api::{BackendError, BackendId, WorkspaceKey, requests::RequestQueue};

use super::*;

pub(in crate::nsh) fn fixture() -> (ServiceId, SessionSnapshot, ProjectId) {
    let service = ServiceId {
        backend: BackendId::parse("agent-picker").unwrap(),
        epoch: 7,
    };
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: service.backend.clone(),
            workspace: octarium_domain::workspace::WorkspaceId::new(),
        },
        session: octarium_domain::SessionId::new("source"),
    };
    let mut snapshot = crate::nsh::controller::draft::composer::test_snapshot(&key);
    let project =
        ProjectId::from_persisted_path(std::path::Path::new("/tmp/agent-fixture")).unwrap();
    let mut choice = SettingChoice::new(
        "opaque-id",
        "Advertised agent",
        SettingAction::NewAgentSession {
            project: project.clone(),
            agent: "opaque-agent".into(),
        },
    );
    choice.description = Some("Advertised description".into());
    choice.selected = true;
    snapshot.settings.controls.agent =
        Some(SettingControl::new("Source agent", true, vec![choice]));
    (service, snapshot, project)
}
fn intent(
    owner: &AgentPicker,
    service: &ServiceId,
    snapshot: &SessionSnapshot,
    project: &ProjectId,
) -> AgentIntent {
    let view = owner.view(snapshot, Some(service), 3, Some(project));
    AgentIntent {
        target: view.target.unwrap(),
        choice: view.control.unwrap().choices[0].clone(),
        submission: 1,
    }
}

#[test]
fn real_request_queue_dispatches_atomic_exact_command_once_without_touching_source() {
    let (service, snapshot, project) = fixture();
    let source = snapshot.clone();
    let (queue, receiver) = RequestQueue::bounded(service.clone(), NonZeroUsize::new(4).unwrap());
    let mut owner = AgentPicker::default();
    let intent = intent(&owner, &service, &snapshot, &project);
    owner
        .admit(
            &snapshot,
            &service,
            3,
            &project,
            intent.clone(),
            |command| queue.submit(command),
        )
        .unwrap();
    let request = receiver.try_recv().unwrap();
    assert!(
        matches!(request.payload, Command::CreateSessionWithProjectAgent { workspace, agent } if workspace == snapshot.key.workspace && agent == "opaque-agent")
    );
    let id = request.completion.id().clone();
    for _ in 0..3 {
        owner.tick();
        assert!(
            owner
                .admit(
                    &snapshot,
                    &service,
                    3,
                    &project,
                    intent.clone(),
                    |command| queue.submit(command)
                )
                .is_err()
        );
        assert_eq!(owner.originals[0].handle.id(), &id);
        assert!(receiver.try_recv().is_err());
    }
    let destination = SessionKey {
        session: octarium_domain::SessionId::new("new"),
        ..snapshot.key.clone()
    };
    request.completion.begin_execution().unwrap();
    request
        .completion
        .complete(Ok(CommandResult::SessionCreated(destination.clone())))
        .unwrap();
    assert!(owner.tick());
    let results = owner.take_created();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].request, id);
    assert_eq!(results[0].session, destination);
    assert_eq!(results[0].intent, intent);
    assert!(owner.take_created().is_empty());
    assert!(!owner.tick());
    assert_eq!(snapshot.key, source.key);
    assert_eq!(snapshot.settings.controls, source.settings.controls);
    assert_eq!(snapshot.generation, source.generation);
}

#[test]
fn advertisement_revision_project_service_opening_generation_and_choice_fences() {
    let (service, snapshot, project) = fixture();
    let mut owner = AgentPicker::default();
    let original = intent(&owner, &service, &snapshot, &project);
    for invalid in 0..11 {
        let mut snapshot = snapshot.clone();
        let mut service = service.clone();
        let mut connection = 3;
        let mut project = project.clone();
        match invalid {
            0 => snapshot.revision += 1,
            1 => snapshot.opening.as_mut().unwrap().incarnation += 1,
            2 => snapshot.generation = Some(2),
            3 => service.epoch += 1,
            4 => connection += 1,
            5 => {
                project =
                    ProjectId::from_persisted_path(std::path::Path::new("/tmp/foreign-project"))
                        .unwrap()
            }
            6 => snapshot.settings.controls.agent.as_mut().unwrap().choices[0].enabled = false,
            7 => {
                snapshot.settings.controls.agent.as_mut().unwrap().choices[0].action =
                    SettingAction::EnsureRuntime {
                        session: snapshot.key.clone(),
                    }
            }
            8 => snapshot.settings.controls.agent.as_mut().unwrap().loading = true,
            9 => snapshot.transition_prepared = true,
            10 => {
                snapshot.settings.controls.agent.as_mut().unwrap().choices[0].id =
                    "replacement".into()
            }
            _ => unreachable!(),
        }
        assert!(
            owner
                .admit(
                    &snapshot,
                    &service,
                    connection,
                    &project,
                    original.clone(),
                    |_| panic!("stale intent admitted")
                )
                .is_err()
        );
    }
}

#[test]
fn malformed_unknown_invalid_input_foreign_zero_originals_never_replay_after_navigation() {
    for invalid in 0..6 {
        let (service, snapshot, project) = fixture();
        let mut owner = AgentPicker::default();
        let original = intent(&owner, &service, &snapshot, &project);
        let mut request_service = service.clone();
        if invalid == 5 {
            request_service.epoch += 1;
        }
        let (queue, receiver) =
            RequestQueue::bounded(request_service, NonZeroUsize::new(2).unwrap());
        owner
            .admit(
                &snapshot,
                &service,
                3,
                &project,
                original.clone(),
                |command| queue.submit(command),
            )
            .unwrap();
        let request = receiver.try_recv().unwrap();
        let mut destination = SessionKey {
            session: octarium_domain::SessionId::new("new"),
            ..snapshot.key.clone()
        };
        if invalid == 0 {
            destination = snapshot.key.clone();
        }
        if invalid == 1 {
            destination.workspace.workspace = octarium_domain::workspace::WorkspaceId::new();
        }
        let result = match invalid {
            2 => Err(BackendError::new(ErrorCode::UnknownOutcome, "unknown")),
            3 => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "malformed success",
            )),
            4 => Ok(CommandResult::Applied { revision: 1 }),
            _ => Ok(CommandResult::SessionCreated(destination)),
        };
        request.completion.begin_execution().unwrap();
        request.completion.complete(result).unwrap();
        owner.tick();
        assert!(owner.take_created().is_empty());
        assert!(
            !owner
                .view(&snapshot, Some(&service), 9, Some(&project))
                .enabled
        );
        assert!(
            owner
                .admit(&snapshot, &service, 3, &project, original, |_| panic!(
                    "replay"
                ))
                .is_err()
        );
    }
}

#[test]
fn only_conclusive_refusal_allows_explicit_retry_and_no_automatic_command() {
    let (service, snapshot, project) = fixture();
    let mut owner = AgentPicker::default();
    let original = intent(&owner, &service, &snapshot, &project);
    let (queue, receiver) = RequestQueue::bounded(service.clone(), NonZeroUsize::new(4).unwrap());
    owner
        .admit(
            &snapshot,
            &service,
            3,
            &project,
            original.clone(),
            |command| queue.submit(command),
        )
        .unwrap();
    let request = receiver.try_recv().unwrap();
    request.completion.begin_execution().unwrap();
    request
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::Rejected,
            "explicit refusal",
        )))
        .unwrap();
    owner.tick();
    assert!(receiver.try_recv().is_err());
    owner
        .admit(&snapshot, &service, 3, &project, original, |command| {
            queue.submit(command)
        })
        .unwrap();
    assert!(receiver.try_recv().is_ok());
}

#[test]
fn original_request_id_requires_exact_service_and_nonzero_sequence() {
    let (service, _, _) = fixture();
    assert!(!valid_request(
        &RequestId {
            service: service.clone(),
            sequence: 0
        },
        &service
    ));
    assert!(valid_request(
        &RequestId {
            service: service.clone(),
            sequence: 1
        },
        &service
    ));
}

struct CommandBackend {
    service: ServiceId,
    queue: RequestQueue<Command, CommandResult>,
}
impl octarium_api::Backend for CommandBackend {
    fn identity(&self) -> ServiceId {
        self.service.clone()
    }
    fn capabilities(&self) -> octarium_api::Capabilities {
        unreachable!()
    }
    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        self.queue.submit(command)
    }
    fn query(
        &self,
        _: octarium_api::Query,
    ) -> Result<RequestHandle<octarium_api::QueryResult>, BackendError> {
        panic!("picker must not query agents")
    }
    fn snapshot_subscribe(
        &self,
        _: Vec<octarium_api::identity::ResourceKey>,
        _: Option<octarium_api::Wake>,
    ) -> Result<octarium_api::SnapshotSubscription, BackendError> {
        unreachable!()
    }
    fn cancel(&self, _: &RequestId) -> Result<octarium_api::Cancellation, BackendError> {
        panic!("picker must retain original")
    }
}
#[test]
fn production_backend_submit_and_reobservation_keep_same_original_after_disconnect() {
    let (service, snapshot, project) = fixture();
    let (queue, receiver) = RequestQueue::bounded(service.clone(), NonZeroUsize::new(4).unwrap());
    let backend: BackendHandle = std::sync::Arc::new(CommandBackend {
        service: service.clone(),
        queue,
    });
    let mut owner = AgentPicker::default();
    let original = intent(&owner, &service, &snapshot, &project);
    owner
        .submit(&backend, &snapshot, 3, &project, original.clone())
        .unwrap();
    let request = receiver.try_recv().unwrap();
    let id = request.completion.id().clone();
    assert!(
        owner
            .view(&snapshot, None, 4, Some(&project))
            .target
            .is_none()
    );
    assert!(
        !owner
            .view(&snapshot, Some(&service), 5, Some(&project))
            .enabled
    );
    assert!(
        owner
            .submit(&backend, &snapshot, 3, &project, original)
            .is_err()
    );
    request.completion.begin_execution().unwrap();
    let destination = SessionKey {
        session: octarium_domain::SessionId::new("late"),
        ..snapshot.key.clone()
    };
    request
        .completion
        .complete(Ok(CommandResult::SessionCreated(destination)))
        .unwrap();
    owner.tick();
    assert_eq!(owner.take_created()[0].request, id);
    assert!(receiver.try_recv().is_err());
}

pub(in crate::nsh) fn queued_backend(
    service: &ServiceId,
) -> (
    BackendHandle,
    octarium_api::requests::RequestReceiver<Command, CommandResult>,
) {
    let (queue, receiver) = RequestQueue::bounded(service.clone(), NonZeroUsize::new(4).unwrap());
    (
        std::sync::Arc::new(CommandBackend {
            service: service.clone(),
            queue,
        }),
        receiver,
    )
}
