use std::{collections::HashMap, sync::Mutex};

use octarium_api::requests::Completion;
use octarium_transport::{Transport, TransportError};
use octarium_wire::{
    catalog::{OPERATION_COMMAND, WireCommand, WireCommandRequest, WireCommandResult},
    error::WireErrorCode,
    lifecycle::{
        OPERATION_REQUEST_CANCEL, WireCancelReply, WireCancellation, WireRequestCancelRequest,
    },
    registry::{OPERATION_SET_WORKSPACE_ARCHIVED, WireSetWorkspaceArchived},
};

use super::*;

struct PendingCommands {
    handle: octarium_api::BackendHandle,
    queue: RequestQueue<Command, CommandResult>,
    completions: Mutex<HashMap<BackendRequestId, Completion<CommandResult>>>,
}

impl Backend for PendingCommands {
    fn identity(&self) -> ServiceId {
        self.handle.identity()
    }

    fn capabilities(&self) -> Capabilities {
        self.handle.capabilities()
    }

    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        let (handle, completion) = self.queue.admit(command)?;
        self.completions
            .lock()
            .unwrap()
            .insert(handle.id().clone(), completion);
        Ok(handle)
    }

    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        self.handle.query(query)
    }

    fn snapshot_subscribe(
        &self,
        resources: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        self.handle.snapshot_subscribe(resources, wake)
    }

    fn cancel(&self, id: &BackendRequestId) -> Result<Cancellation, BackendError> {
        self.completions.lock().unwrap()[id].cancel()
    }
}

struct CaptureFrames(mpsc::Sender<Vec<u8>>);

impl Transport for CaptureFrames {
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        self.0
            .send(frame.to_vec())
            .map_err(|_| TransportError::Closed)
    }

    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        Err(TransportError::Closed)
    }
}

#[test]
fn parked_commands_leave_control_and_cancel_responsive_without_releasing_the_workspace_fence() {
    let (_dir, state, workspace) = acquired_workspace();
    let handle = state.handle(ORIGIN, &workspace).unwrap();
    let (queue, commands) =
        RequestQueue::bounded(handle.identity(), NonZeroUsize::new(16).unwrap());
    state.replace_workspace_handle(
        &workspace,
        Arc::new(PendingCommands {
            handle,
            queue,
            completions: Mutex::default(),
        }),
    );
    let state = Arc::new(state);
    let runtime = runtime();
    let tasks = IpcTasks::new(runtime.handle().clone());
    let (send, replies) = mpsc::channel();
    let (done, _exited) = mpsc::channel();
    let (writer, join) =
        Writer::spawn_test_lane(Box::new(CaptureFrames(send)), Limits::default(), done);
    let arguments = serde_json::to_value(WireCommandRequest {
        schema: WIRE_SCHEMA_VERSION,
        workspace: WireWorkspaceKey::from(&workspace),
        command: WireCommand::CreateSession {
            workspace: WireWorkspaceKey::from(&workspace),
        },
        permission_grant: None,
        recovery_grant: None,
    })
    .unwrap();
    let submit = |operation| admit(&state, &tasks, ORIGIN, operation, writer.clone());
    let cancel = |sequence, target| {
        request(
            &state,
            sequence,
            OPERATION_REQUEST_CANCEL,
            serde_json::to_value(WireRequestCancelRequest {
                schema: WIRE_SCHEMA_VERSION,
                sequence: target,
            })
            .unwrap(),
        )
    };

    const PARKED: usize = BUSINESS_THREADS + 1;
    let mut pending = Vec::new();
    for sequence in 1..=PARKED as u64 {
        let operation = request(&state, sequence, OPERATION_COMMAND, arguments.clone());
        submit(operation.clone());
        pending.push(
            commands
                .recv_timeout(WAIT)
                .expect("another command must be admitted before the first completes")
                .completion,
        );
        if sequence == 1 {
            submit(operation); // Attach, never admit a second backend mutation.
        }
    }

    submit(request(
        &state,
        100,
        OPERATION_BACKEND_INFO,
        serde_json::Value::Null,
    ));
    let reply = receive(&replies);
    assert_eq!(reply.id.sequence, 100);
    assert!(matches!(reply.outcome, Outcome::Completed { .. }));

    let mut stale_version = state.registry_snapshot().unwrap().version.unwrap();
    stale_version.revision = stale_version.revision.wrapping_add(1);
    let archive = |seq| {
        request(
            &state,
            seq,
            OPERATION_SET_WORKSPACE_ARCHIVED,
            serde_json::to_value(WireSetWorkspaceArchived {
                schema: WIRE_SCHEMA_VERSION,
                service: state.bootstrap().service,
                workspace: WireWorkspaceKey::from(&workspace),
                version: stale_version.clone(),
                archived: true,
            })
            .unwrap(),
        )
    };
    submit(archive(101));
    let reply = receive(&replies);
    assert_eq!(reply.id.sequence, 101);
    let Outcome::Failed { error } = reply.outcome else {
        panic!("archive must stay fenced")
    };
    assert_eq!(
        WireErrorCode::from_name(&error.code),
        Some(WireErrorCode::Busy)
    );

    submit(cancel(102, 1));
    let mut cancelled_replies = 0;
    let mut cancel_receipts = 0;
    for _ in 0..3 {
        let reply = receive(&replies);
        match (reply.id.sequence, reply.outcome) {
            (1, Outcome::Cancelled) => cancelled_replies += 1,
            (102, Outcome::Completed { body }) => {
                cancel_receipts += 1;
                let cancel: WireCancelReply = serde_json::from_value(body).unwrap();
                assert_eq!(cancel.sequence, 1);
                assert_eq!(
                    cancel.cancellation,
                    WireCancellation::CancelledBeforeExecution
                );
            }
            reply => panic!("unexpected cancellation reply: {reply:?}"),
        }
    }
    assert_eq!((cancelled_replies, cancel_receipts), (2, 1));
    assert!(!pending.remove(0).begin_execution().unwrap());

    let early_sequence = PARKED as u64 + 1;
    submit(cancel(103, early_sequence));
    let reply = receive(&replies);
    assert_eq!(reply.id.sequence, 103);
    let Outcome::Completed { body } = reply.outcome else {
        panic!("expected early cancel receipt")
    };
    assert_eq!(
        serde_json::from_value::<WireCancelReply>(body)
            .unwrap()
            .cancellation,
        WireCancellation::OutcomeUncertain
    );
    submit(request(
        &state,
        early_sequence,
        OPERATION_COMMAND,
        arguments,
    ));
    let early = commands.recv_timeout(WAIT).unwrap().completion;
    let reply = receive(&replies);
    assert_eq!(reply.id.sequence, early_sequence);
    assert!(matches!(reply.outcome, Outcome::Cancelled));
    assert!(!early.begin_execution().unwrap());

    for (index, completion) in pending.into_iter().enumerate() {
        assert!(completion.begin_execution().unwrap());
        assert!(
            completion
                .complete(Ok(CommandResult::Applied {
                    revision: index as u64 + 1
                }))
                .unwrap()
        );
    }
    let mut seen = std::collections::BTreeSet::new();
    for _ in 1..PARKED {
        let reply = receive(&replies);
        assert!(
            seen.insert(reply.id.sequence),
            "original receipt delivered twice"
        );
        let Outcome::Completed { body } = reply.outcome else {
            panic!("expected original command receipt")
        };
        assert_eq!(
            serde_json::from_value::<WireCommandResult>(body).unwrap(),
            WireCommandResult::Applied {
                revision: reply.id.sequence - 1
            }
        );
    }
    assert_eq!(seen, (2..=PARKED as u64).collect());
    assert!(commands.try_recv().is_err(), "duplicate must not execute");
    submit(archive(104));
    let reply = receive(&replies);
    assert_eq!(reply.id.sequence, 104);
    let Outcome::Failed { error } = reply.outcome else {
        panic!("archive must check the registry revision")
    };
    assert_eq!(
        WireErrorCode::from_name(&error.code),
        Some(WireErrorCode::StaleRevision)
    );
    state.shutdown().unwrap();
    writer.close(CloseReason::EndOfStream);
    join.join().unwrap();
}
