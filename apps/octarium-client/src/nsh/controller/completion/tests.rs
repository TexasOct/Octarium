use std::num::NonZeroUsize;

use octarium_api::{
    BackendError, BackendId, WorkspaceKey,
    requests::{Completion, RequestQueue},
    snapshots::{InputCapabilities, SessionCommandInventory},
};

use super::*;

fn scope() -> (ServiceId, SessionSnapshot) {
    let service = ServiceId {
        backend: BackendId::parse("discovery-test").unwrap(),
        epoch: 4,
    };
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: service.backend.clone(),
            workspace: octarium_domain::workspace::WorkspaceId::new(),
        },
        session: octarium_domain::SessionId::new("test"),
    };
    (
        service,
        crate::nsh::controller::draft::composer::test_snapshot(&key),
    )
}
fn command(name: &str) -> SessionCommand {
    SessionCommand {
        name: name.into(),
        description: Some("description 中文".into()),
        input_hint: Some("[display-only argument]".into()),
        source: "agent-extension".into(),
    }
}
fn original(
    service: &ServiceId,
    snapshot: &SessionSnapshot,
) -> (Discoveries, Completion<CommandResult>) {
    let (queue, receiver) =
        RequestQueue::<(), CommandResult>::bounded(service.clone(), NonZeroUsize::new(2).unwrap());
    let (handle, completion) = queue.admit(()).unwrap();
    assert!(
        receiver
            .try_recv()
            .unwrap()
            .completion
            .begin_execution()
            .unwrap()
    );
    let discoveries = Discoveries {
        originals: vec![Original {
            target: DiscoveryTarget::from_snapshot(service, snapshot).unwrap(),
            connection: 3,
            handle,
            terminal: false,
            adoptable: true,
            state: DiscoveryState::Pending,
            status: String::new(),
            inventory: None,
            observed_generation: None,
        }],
        ..Default::default()
    };
    (discoveries, completion)
}
fn success(
    service: &ServiceId,
    snapshot: &SessionSnapshot,
    commands: Vec<SessionCommand>,
) -> CommandResult {
    CommandResult::SessionCommandsDiscovered {
        lease: RuntimeLease {
            service: service.clone(),
            session: snapshot.key.clone(),
            generation: snapshot.generation.unwrap(),
        },
        commands,
    }
}
fn reconcile(
    owner: &mut Discoveries,
    service: &ServiceId,
    snapshot: &SessionSnapshot,
    connection: u64,
) {
    owner.reconcile(
        connection,
        Some(service),
        &HashMap::from([(snapshot.key.clone(), Arc::new(snapshot.clone()))]),
    );
}

#[test]
fn undiscovered_empty_and_all_metadata_are_distinct() {
    let (service, mut snapshot) = scope();
    let mut owner = Discoveries::default();
    let view = owner.view(&snapshot, Some(&service), 3);
    assert!(view.inventory.is_none());
    assert!(view.enabled);
    assert!(!view.command_targets);
    snapshot.commands = Some(SessionCommandInventory::new(1, vec![]));
    let view = owner.view(&snapshot, Some(&service), 3);
    assert!(view.inventory.unwrap().commands.is_empty());
    snapshot.commands = Some(SessionCommandInventory::new(2, vec![command("inspect")]));
    let view = owner.view(&snapshot, Some(&service), 3);
    let inventory = view.inventory.unwrap();
    assert_eq!(inventory.commands, vec![command("inspect")]);
    assert_eq!(inventory.version, Some(2));
    assert_eq!(inventory.lease.generation, 1);
    assert_eq!(inventory.incarnation, 1);
}

#[test]
fn startup_none_adopts_only_original_returned_generation() {
    let (service, mut snapshot) = scope();
    snapshot.generation = None;
    let (mut owner, completion) = original(&service, &snapshot);
    let id = owner.originals[0].handle.id().clone();
    for _ in 0..3 {
        assert!(!owner.tick());
        assert!(!owner.view(&snapshot, Some(&service), 3).enabled);
    }
    snapshot.generation = Some(7);
    reconcile(&mut owner, &service, &snapshot, 3);
    completion
        .complete(Ok(success(&service, &snapshot, vec![command("original")])))
        .unwrap();
    assert!(owner.tick());
    let view = owner.view(&snapshot, Some(&service), 3);
    assert_eq!(view.inventory.unwrap().lease.generation, 7);
    assert_eq!(owner.originals.len(), 1);
    assert_eq!(*owner.originals[0].handle.id(), id);
    assert!(owner.is_settled());
}

#[test]
fn startup_receipt_can_precede_generation_snapshot() {
    let (service, mut snapshot) = scope();
    let result = success(&service, &snapshot, vec![]);
    snapshot.generation = None;
    let (mut owner, completion) = original(&service, &snapshot);
    completion.complete(Ok(result)).unwrap();
    owner.tick();
    assert!(owner.view(&snapshot, Some(&service), 3).inventory.is_none());
    snapshot.generation = Some(1);
    reconcile(&mut owner, &service, &snapshot, 3);
    assert!(owner.view(&snapshot, Some(&service), 3).inventory.is_some());
}

#[test]
fn competing_startup_generation_never_adopts_even_after_returning_to_receipt_generation() {
    let (service, mut snapshot) = scope();
    let result = success(&service, &snapshot, vec![command("stale")]);
    snapshot.generation = None;
    let (mut owner, completion) = original(&service, &snapshot);
    snapshot.generation = Some(9);
    reconcile(&mut owner, &service, &snapshot, 3);
    completion.complete(Ok(result)).unwrap();
    owner.tick();
    assert!(owner.view(&snapshot, Some(&service), 3).inventory.is_none());
    snapshot.generation = Some(1);
    reconcile(&mut owner, &service, &snapshot, 3);
    assert!(owner.view(&snapshot, Some(&service), 3).inventory.is_none());
    assert!(!owner.view(&snapshot, Some(&service), 3).enabled);
}

#[test]
fn foreign_and_zero_leases_and_wire_shape_errors_retain_terminal_original() {
    for invalid in 0..6 {
        let (service, snapshot) = scope();
        let (mut owner, completion) = original(&service, &snapshot);
        let mut lease = DiscoveryTarget::from_snapshot(&service, &snapshot)
            .unwrap()
            .lease()
            .unwrap();
        match invalid {
            0 => lease.service.epoch += 1,
            1 => lease.session.session = octarium_domain::SessionId::new("foreign"),
            2 => lease.generation += 1,
            3 => lease.generation = 0,
            _ => {}
        }
        let result = match invalid {
            4 => Ok(CommandResult::RuntimeAttached { lease }),
            5 => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "successful wire response failed decoding",
            )),
            _ => Ok(CommandResult::SessionCommandsDiscovered {
                lease,
                commands: vec![],
            }),
        };
        completion.complete(result).unwrap();
        owner.tick();
        let view = owner.view(&snapshot, Some(&service), 3);
        assert!(view.inventory.is_none());
        assert_eq!(view.state, DiscoveryState::Uncertain);
        assert!(!view.enabled);
        assert!(owner.is_settled());
        assert_eq!(owner.originals.len(), 1);
        assert!(!owner.tick());
    }
}

#[test]
fn request_service_must_match_original_target() {
    let (service, snapshot) = scope();
    let mut foreign = service.clone();
    foreign.epoch += 1;
    let (mut owner, completion) = original(&foreign, &snapshot);
    owner.originals[0].target.service = service.clone();
    completion
        .complete(Ok(success(&service, &snapshot, vec![])))
        .unwrap();
    owner.tick();
    assert_eq!(
        owner.view(&snapshot, Some(&service), 3).state,
        DiscoveryState::Uncertain
    );
}

#[test]
fn terminal_unknown_blocks_and_definitive_refusal_enables_only_explicit_attempt() {
    for (code, enabled) in [
        (ErrorCode::Busy, true),
        (ErrorCode::Rejected, true),
        (ErrorCode::Unsupported, true),
        (ErrorCode::UnknownOutcome, false),
        (ErrorCode::DeadlineExceeded, false),
        (ErrorCode::InvalidInput, false),
        (ErrorCode::Closed, false),
    ] {
        let (service, snapshot) = scope();
        let (mut owner, completion) = original(&service, &snapshot);
        completion
            .complete(Err(BackendError::new(code, "outcome")))
            .unwrap();
        owner.tick();
        for _ in 0..3 {
            reconcile(&mut owner, &service, &snapshot, 3);
            assert_eq!(owner.view(&snapshot, Some(&service), 3).enabled, enabled);
            assert!(!owner.tick());
            assert_eq!(owner.originals.len(), 1);
        }
    }
}

#[test]
fn connection_opening_service_generation_or_absence_revokes_adoption_permanently() {
    for invalid in 0..5 {
        let (service, snapshot) = scope();
        let (mut owner, completion) = original(&service, &snapshot);
        let mut current = snapshot.clone();
        let mut current_service = service.clone();
        let connection = if invalid == 0 { 4 } else { 3 };
        match invalid {
            1 => current.opening.as_mut().unwrap().incarnation += 1,
            2 => current_service.epoch += 1,
            3 => current.generation = Some(9),
            _ => {}
        }
        if invalid == 4 {
            owner.reconcile(3, Some(&service), &HashMap::new());
        } else {
            reconcile(&mut owner, &current_service, &current, connection);
        }
        completion
            .complete(Ok(success(&service, &snapshot, vec![command("late")])))
            .unwrap();
        owner.tick();
        reconcile(&mut owner, &service, &snapshot, 3);
        let view = owner.view(&snapshot, Some(&service), 3);
        assert!(view.inventory.is_none());
        assert!(!view.enabled);
        assert_eq!(owner.originals.len(), 1);
    }
}

#[test]
fn withdraw_retains_pending_original_and_reobserve_cannot_replay_or_adopt_it() {
    let (service, snapshot) = scope();
    let (mut owner, completion) = original(&service, &snapshot);
    owner.withdraw();
    assert!(!owner.is_settled());
    assert!(!owner.view(&snapshot, Some(&service), 4).enabled);
    completion
        .complete(Ok(success(&service, &snapshot, vec![command("late")])))
        .unwrap();
    owner.tick();
    let view = owner.view(&snapshot, Some(&service), 4);
    assert!(view.inventory.is_none());
    assert!(!view.enabled);
    assert_eq!(owner.originals.len(), 1);
    assert!(owner.is_settled());
}

#[test]
fn live_snapshot_versions_win_over_old_original_and_regressing_snapshots_without_editor_edits() {
    let (service, mut snapshot) = scope();
    let (mut owner, completion) = original(&service, &snapshot);
    snapshot.commands = Some(SessionCommandInventory::new(10, vec![command("new")]));
    let inventory = owner.view(&snapshot, Some(&service), 3).inventory.unwrap();
    completion
        .complete(Ok(success(&service, &snapshot, vec![command("old")])))
        .unwrap();
    owner.tick();
    assert_eq!(
        owner.view(&snapshot, Some(&service), 3).inventory.unwrap(),
        inventory
    );
    snapshot.commands = Some(SessionCommandInventory::new(11, vec![]));
    let empty = owner.view(&snapshot, Some(&service), 3).inventory.unwrap();
    assert!(empty.commands.is_empty());
    snapshot.commands = Some(SessionCommandInventory::new(9, vec![command("regressed")]));
    assert_eq!(
        owner.view(&snapshot, Some(&service), 3).inventory.unwrap(),
        empty
    );
    snapshot.commands = None;
    assert_eq!(
        owner.view(&snapshot, Some(&service), 3).inventory.unwrap(),
        empty
    );
}

#[test]
fn lease_or_opening_replacement_clears_catalog_and_requires_fresh_authority() {
    let (service, mut snapshot) = scope();
    let mut owner = Discoveries::default();
    snapshot.commands = Some(SessionCommandInventory::new(1, vec![command("old")]));
    assert!(owner.view(&snapshot, Some(&service), 3).inventory.is_some());
    snapshot.generation = Some(2);
    snapshot.commands = None;
    assert!(owner.view(&snapshot, Some(&service), 3).inventory.is_none());
    snapshot.commands = Some(SessionCommandInventory::new(1, vec![command("new")]));
    assert_eq!(
        owner
            .view(&snapshot, Some(&service), 3)
            .inventory
            .unwrap()
            .commands,
        vec![command("new")]
    );
    snapshot.opening.as_mut().unwrap().incarnation += 1;
    snapshot.commands = None;
    assert!(owner.view(&snapshot, Some(&service), 3).inventory.is_none());
}

#[test]
fn submission_watermark_is_per_session_and_capability_is_actual_snapshot_evidence() {
    let (service, mut snapshot) = scope();
    let mut owner = Discoveries::default();
    owner.acknowledge_submission(&snapshot.key, 7);
    owner.acknowledge_submission(&snapshot.key, 3);
    snapshot.input_capabilities = Some(InputCapabilities::default().with_command_targets(true));
    let view = owner.view(&snapshot, Some(&service), 3);
    assert_eq!(view.submission, 7);
    assert!(view.command_targets);
    snapshot.key.session = octarium_domain::SessionId::new("other");
    assert_eq!(owner.view(&snapshot, Some(&service), 3).submission, 0);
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
        unreachable!("not used by discovery")
    }
    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        self.queue.submit(command)
    }
    fn query(
        &self,
        _: octarium_api::Query,
    ) -> Result<RequestHandle<octarium_api::QueryResult>, BackendError> {
        panic!("discovery must never issue catalog queries")
    }
    fn snapshot_subscribe(
        &self,
        _: Vec<octarium_api::identity::ResourceKey>,
        _: Option<octarium_api::Wake>,
    ) -> Result<octarium_api::SnapshotSubscription, BackendError> {
        unreachable!("not used by discovery")
    }
    fn cancel(
        &self,
        _: &octarium_api::RequestId,
    ) -> Result<octarium_api::Cancellation, BackendError> {
        panic!("discovery must never cancel originals")
    }
}

#[test]
fn real_command_admission_is_once_and_known_refusal_needs_fresh_explicit_intent() {
    let (service, mut snapshot) = scope();
    snapshot.generation = None;
    let (queue, requests) = RequestQueue::bounded(service.clone(), NonZeroUsize::new(4).unwrap());
    let backend: BackendHandle = Arc::new(CommandBackend {
        service: service.clone(),
        queue,
    });
    let mut owner = Discoveries::default();
    let target = owner.view(&snapshot, Some(&service), 3).target.unwrap();
    let intent = || DiscoveryIntent {
        target: target.clone(),
        submission: 1,
    };
    owner.submit(&backend, &snapshot, 3, intent()).unwrap();
    let first = requests.try_recv().unwrap();
    assert!(
        matches!(first.payload, Command::DiscoverSessionCommands { session } if session == snapshot.key)
    );
    let id = first.completion.id().clone();
    for _ in 0..3 {
        assert!(!owner.tick());
        reconcile(&mut owner, &service, &snapshot, 3);
        assert!(owner.submit(&backend, &snapshot, 3, intent()).is_err());
        assert_eq!(*owner.originals[0].handle.id(), id);
        assert!(requests.try_recv().is_err());
    }
    assert!(first.completion.begin_execution().unwrap());
    first
        .completion
        .complete(Err(BackendError::new(ErrorCode::Busy, "not sent")))
        .unwrap();
    owner.tick();
    assert!(owner.view(&snapshot, Some(&service), 3).enabled);
    assert!(!owner.tick());
    assert!(requests.try_recv().is_err());
    owner.submit(&backend, &snapshot, 3, intent()).unwrap();
    let second = requests.try_recv().unwrap();
    assert_ne!(*second.completion.id(), id);
    assert!(matches!(
        second.payload,
        Command::DiscoverSessionCommands { .. }
    ));
    assert_eq!(owner.originals.len(), 2);
    assert!(second.completion.begin_execution().unwrap());
    second
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::InvalidInput,
            "invalid wire success",
        )))
        .unwrap();
    owner.tick();
    assert!(owner.submit(&backend, &snapshot, 3, intent()).is_err());
    owner.withdraw();
    assert!(!owner.tick());
    assert!(!owner.view(&snapshot, Some(&service), 4).enabled);
    assert!(requests.try_recv().is_err());
}

#[test]
fn stale_intent_is_refused_before_any_command_is_admitted() {
    let (service, snapshot) = scope();
    let (queue, requests) = RequestQueue::bounded(service.clone(), NonZeroUsize::new(4).unwrap());
    let backend: BackendHandle = Arc::new(CommandBackend {
        service: service.clone(),
        queue,
    });
    let mut owner = Discoveries::default();
    for invalid in 0..4 {
        let mut target = owner.view(&snapshot, Some(&service), 3).target.unwrap();
        match invalid {
            0 => target.service.epoch += 1,
            1 => target.incarnation += 1,
            2 => target.generation = None,
            3 => target.session.session = octarium_domain::SessionId::new("foreign"),
            _ => unreachable!(),
        }
        assert!(
            owner
                .submit(
                    &backend,
                    &snapshot,
                    3,
                    DiscoveryIntent {
                        target,
                        submission: 1
                    }
                )
                .is_err()
        );
        assert!(requests.try_recv().is_err());
    }
}

#[test]
fn completed_startup_does_not_block_explicit_discovery_for_replacement_generation() {
    let (service, mut snapshot) = scope();
    let result = success(&service, &snapshot, vec![]);
    snapshot.generation = None;
    let (mut owner, completion) = original(&service, &snapshot);
    completion.complete(Ok(result)).unwrap();
    owner.tick();
    snapshot.generation = Some(2);
    reconcile(&mut owner, &service, &snapshot, 3);
    let view = owner.view(&snapshot, Some(&service), 3);
    assert!(view.inventory.is_none());
    assert!(view.enabled);
    assert_eq!(owner.originals.len(), 1);
}

#[test]
fn startup_incarnation_transition_cannot_escape_pending_or_unknown_admission_custody() {
    for generation in [None, Some(7)] {
        for outcome in [
            None,
            Some(ErrorCode::UnknownOutcome),
            Some(ErrorCode::InvalidInput),
        ] {
            for withdrawn in [false, true] {
                let (service, mut snapshot) = scope();
                snapshot.generation = None;
                let (queue, requests) =
                    RequestQueue::bounded(service.clone(), NonZeroUsize::new(4).unwrap());
                let backend: BackendHandle = Arc::new(CommandBackend {
                    service: service.clone(),
                    queue,
                });
                let mut owner = Discoveries::default();
                let target = owner.view(&snapshot, Some(&service), 3).target.unwrap();
                owner
                    .submit(
                        &backend,
                        &snapshot,
                        3,
                        DiscoveryIntent {
                            target,
                            submission: 1,
                        },
                    )
                    .unwrap();
                let first = requests.try_recv().unwrap();
                assert!(matches!(
                    first.payload,
                    Command::DiscoverSessionCommands { .. }
                ));
                assert!(first.completion.begin_execution().unwrap());
                let id = first.completion.id().clone();
                // Service startup publishes a new incarnation before attachment;
                // the very same original command continuation remains executing.
                snapshot.opening.as_mut().unwrap().incarnation += 1;
                snapshot.generation = generation;
                let connection = if withdrawn { 4 } else { 3 };
                if withdrawn {
                    owner.withdraw();
                }
                reconcile(&mut owner, &service, &snapshot, connection);
                if let Some(code) = outcome {
                    first
                        .completion
                        .complete(Err(BackendError::new(code, "original terminal outcome")))
                        .unwrap();
                    assert!(owner.tick());
                }
                for _ in 0..3 {
                    reconcile(&mut owner, &service, &snapshot, connection);
                    let view = owner.view(&snapshot, Some(&service), connection);
                    assert!(!view.enabled);
                    assert_eq!(
                        view.state,
                        if outcome.is_some() {
                            DiscoveryState::Uncertain
                        } else {
                            DiscoveryState::Pending
                        }
                    );
                    assert!(view.inventory.is_none());
                    assert!(
                        owner
                            .submit(
                                &backend,
                                &snapshot,
                                connection,
                                DiscoveryIntent {
                                    target: view.target.unwrap(),
                                    submission: 2,
                                }
                            )
                            .is_err()
                    );
                    assert!(!owner.tick());
                    assert_eq!(*owner.originals[0].handle.id(), id);
                    assert_eq!(owner.originals.len(), 1);
                    assert!(requests.try_recv().is_err());
                }
                assert_eq!(owner.is_settled(), outcome.is_some());
            }
        }
    }
}

#[test]
fn startup_live_catalog_is_independent_of_original_custody_and_old_receipt_adoption() {
    for outcome in [
        None,
        Some(ErrorCode::UnknownOutcome),
        Some(ErrorCode::InvalidInput),
    ] {
        let (service, mut snapshot) = scope();
        snapshot.generation = None;
        let (mut owner, completion) = original(&service, &snapshot);
        snapshot.opening.as_mut().unwrap().incarnation += 1;
        reconcile(&mut owner, &service, &snapshot, 3);
        snapshot.generation = Some(7);
        snapshot.commands = Some(SessionCommandInventory::new(12, vec![command("live")]));
        reconcile(&mut owner, &service, &snapshot, 3);
        if let Some(code) = outcome {
            completion
                .complete(Err(BackendError::new(code, "original uncertain")))
                .unwrap();
            owner.tick();
        }
        let view = owner.view(&snapshot, Some(&service), 3);
        let catalog = view.inventory.unwrap();
        assert_eq!(catalog.version, Some(12));
        assert_eq!(
            catalog.incarnation,
            snapshot.opening.as_ref().unwrap().incarnation
        );
        assert_eq!(catalog.lease.generation, 7);
        assert_eq!(catalog.commands, vec![command("live")]);
        assert!(!view.enabled);
        assert_eq!(
            view.state,
            if outcome.is_some() {
                DiscoveryState::Uncertain
            } else {
                DiscoveryState::Pending
            }
        );
    }
    let (service, mut snapshot) = scope();
    snapshot.generation = None;
    let (mut owner, completion) = original(&service, &snapshot);
    snapshot.opening.as_mut().unwrap().incarnation += 1;
    snapshot.generation = Some(7);
    reconcile(&mut owner, &service, &snapshot, 3);
    completion
        .complete(Ok(success(
            &service,
            &snapshot,
            vec![command("unproven-opening")],
        )))
        .unwrap();
    owner.tick();
    let view = owner.view(&snapshot, Some(&service), 3);
    // The receipt has no incarnation/transition proof: never weaken adoption.
    assert!(view.inventory.is_none());
    assert!(view.enabled); // The original is now conclusively complete, not unknown.
    snapshot.commands = Some(SessionCommandInventory::new(
        13,
        vec![command("authoritative")],
    ));
    let view = owner.view(&snapshot, Some(&service), 3);
    assert_eq!(
        view.inventory.unwrap().commands,
        vec![command("authoritative")]
    );
}

#[test]
fn conclusive_refusal_after_startup_transition_allows_only_fresh_current_explicit_intent() {
    for code in [ErrorCode::Busy, ErrorCode::Rejected, ErrorCode::Unsupported] {
        let (service, mut snapshot) = scope();
        snapshot.generation = None;
        let (queue, requests) =
            RequestQueue::bounded(service.clone(), NonZeroUsize::new(4).unwrap());
        let backend: BackendHandle = Arc::new(CommandBackend {
            service: service.clone(),
            queue,
        });
        let mut owner = Discoveries::default();
        let old_target = owner.view(&snapshot, Some(&service), 3).target.unwrap();
        owner
            .submit(
                &backend,
                &snapshot,
                3,
                DiscoveryIntent {
                    target: old_target.clone(),
                    submission: 1,
                },
            )
            .unwrap();
        let first = requests.try_recv().unwrap();
        assert!(first.completion.begin_execution().unwrap());
        let id = first.completion.id().clone();
        snapshot.opening.as_mut().unwrap().incarnation += 1;
        snapshot.generation = Some(7);
        owner.withdraw();
        reconcile(&mut owner, &service, &snapshot, 4);
        assert!(!owner.view(&snapshot, Some(&service), 4).enabled);
        first
            .completion
            .complete(Err(BackendError::new(code, "definitive refusal")))
            .unwrap();
        assert!(owner.tick());
        for _ in 0..3 {
            reconcile(&mut owner, &service, &snapshot, 4);
            assert!(!owner.tick());
            assert!(requests.try_recv().is_err());
        }
        assert!(
            owner
                .submit(
                    &backend,
                    &snapshot,
                    4,
                    DiscoveryIntent {
                        target: old_target,
                        submission: 2
                    }
                )
                .is_err()
        );
        let view = owner.view(&snapshot, Some(&service), 4);
        assert!(view.enabled);
        owner
            .submit(
                &backend,
                &snapshot,
                4,
                DiscoveryIntent {
                    target: view.target.unwrap(),
                    submission: 3,
                },
            )
            .unwrap();
        let second = requests.try_recv().unwrap();
        assert!(matches!(
            second.payload,
            Command::DiscoverSessionCommands { .. }
        ));
        assert_ne!(*second.completion.id(), id);
        assert_eq!(*owner.originals[0].handle.id(), id);
        assert_eq!(owner.originals.len(), 2);
        assert!(!owner.view(&snapshot, Some(&service), 4).enabled);
        assert!(requests.try_recv().is_err());
    }
}

#[test]
fn independent_reopen_cannot_replay_unknown_known_generation_original_or_adopt_old_catalog() {
    for code in [ErrorCode::UnknownOutcome, ErrorCode::InvalidInput] {
        let (service, mut snapshot) = scope();
        let (mut owner, completion) = original(&service, &snapshot);
        let id = owner.originals[0].handle.id().clone();
        completion
            .complete(Err(BackendError::new(code, "unresolved prior generation")))
            .unwrap();
        owner.tick();
        snapshot.opening.as_mut().unwrap().incarnation += 1;
        snapshot.generation = Some(9);
        owner.withdraw();
        reconcile(&mut owner, &service, &snapshot, 4);
        let view = owner.view(&snapshot, Some(&service), 4);
        assert!(!view.enabled);
        assert_eq!(view.state, DiscoveryState::Uncertain);
        assert!(view.inventory.is_none());
        assert_eq!(*owner.originals[0].handle.id(), id);
        assert!(!owner.tick());
    }
}
