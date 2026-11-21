//! Session commands share one bounded writer, not one receipt wait. Opaque
//! preparation tokens and workspace mutations remain ordered barriers: never
//! guess the owner of a token or overtake a destructive operation.
use std::{
    collections::{HashMap, VecDeque},
    num::NonZeroUsize,
    sync::mpsc::RecvTimeoutError,
};

use octarium_api::{
    SessionKey,
    requests::{AdmittedRequest, Completion},
};

use super::*;
use crate::ipc::remote::RemoteReceipt;

type Key = Option<SessionKey>;
type Request = AdmittedRequest<QueuedCommand, CommandResult>;

fn target(command: &Command) -> Key {
    use Command::*;
    match command {
        OpenSession { session }
        | OpenSessionAt { session, .. }
        | OpenSessionInitialized { session, .. }
        | EnsureSessionRuntime { session }
        | DiscoverSessionCommands { session }
        | Prompt { session, .. }
        | PromptWithImages { session, .. }
        | RenameSession { session, .. }
        | SetSessionTitle { session, .. }
        | Settings { session, .. }
        | PrepareSessionClose { session }
        | PrepareSessionCloseAt { session, .. }
        | PrepareSessionCloseAtBy { session, .. }
        | ArchiveSession { session, .. }
        | RestoreSession { session } => Some(session.clone()),
        MarkRead { through, .. } => Some(through.session.clone()),
        ClaimQueueRecovery { key } | AcknowledgeQueueRecovery { key, .. } => {
            Some(key.lease.session.clone())
        }
        CompactSession { lease, .. }
        | DecidePermission { lease, .. }
        | ClearQueue { lease }
        | ChangeQueueItem { lease, .. }
        | StopWork { lease }
        | InspectSubagentObservation { lease, .. }
        | RefreshSubagentObservation { lease }
        | SteerSubagentObservation { lease, .. }
        | CancelSubagentInspection { lease, .. }
        | ReleaseSession { lease }
        | RespondToExtension { lease, .. } => Some(lease.session.clone()),
        CreateSession { .. }
        | CreateSessionInitialized { .. }
        | CreateSessionWithProjectAgent { .. }
        | CommitSessionClose { .. }
        | CancelSessionClose { .. }
        | SaveFile { .. }
        | RegisterProject { .. }
        | UpdateProject { .. }
        | RenameProject { .. }
        | SetProjectAgent { .. }
        | RemoveProject { .. }
        | RegisterWorkspace { .. }
        | UpdateWorkspace { .. }
        | RenameWorkspace { .. }
        | RemoveWorkspace { .. }
        | PrepareWorkspaceRelease { .. }
        | PrepareWorkspaceReleaseBy { .. }
        | ApproveWorkspaceRelease { .. }
        | CancelWorkspaceRelease { .. }
        | CommitWorkspaceRelease { .. }
        | FlushPersistence => None,
    }
}

#[derive(Default)]
struct Slots {
    total: usize,
    per_key: HashMap<Key, usize>,
}

impl Slots {
    fn release(&mut self, key: &Key) {
        self.total -= 1;
        let count = self.per_key.get_mut(key).expect("admitted key");
        *count -= 1;
        if *count == 0 {
            self.per_key.remove(key);
        }
    }
}

#[derive(Clone)]
pub(super) struct Commands {
    queue: RequestQueue<QueuedCommand, CommandResult>,
    slots: Arc<Mutex<Slots>>,
    capacity: usize,
    driver: thread::Thread,
}

impl Commands {
    pub(super) fn start(
        sequence: RequestSequence,
        capacity: NonZeroUsize,
        client: Arc<RemoteClient>,
        workspace: WireWorkspaceKey,
    ) -> Result<Self, RemoteError> {
        let (queue, receiver) = RequestQueue::bounded_with_sequence(sequence, capacity);
        let slots = Arc::new(Mutex::new(Slots::default()));
        let counts = slots.clone();
        let worker = thread::Builder::new()
            .name("octarium-client-command".into())
            .spawn(move || run(&client, &workspace, receiver, &counts))
            .map_err(|e| RemoteError::Closed(format!("starting the command driver failed: {e}")))?;
        Ok(Self {
            queue,
            slots,
            capacity: capacity.get(),
            driver: worker.thread().clone(),
        })
    }

    pub(super) fn submit(
        &self,
        command: QueuedCommand,
    ) -> Result<RequestHandle<CommandResult>, BackendError> {
        let key = target(&command.command);
        let mut slots = self
            .slots
            .try_lock()
            .map_err(|_| BackendError::new(ErrorCode::Busy, "command admission is busy"))?;
        // Count queued AND written requests. A stalled session cannot consume
        // the entire negotiated budget when at least two slots are available.
        if slots.total >= self.capacity
            || slots.per_key.get(&key).copied().unwrap_or(0) >= self.capacity.div_ceil(2)
        {
            return Err(BackendError::new(
                ErrorCode::QueueFull,
                "command lane is full",
            ));
        }
        let handle = self.queue.submit(command)?;
        slots.total += 1;
        *slots.per_key.entry(key).or_default() += 1;
        drop(slots);
        self.driver.unpark();
        Ok(handle)
    }
}

fn start<'a>(
    client: &'a RemoteClient,
    workspace: &WireWorkspaceKey,
    sequence: u64,
    queued: &QueuedCommand,
) -> Result<RemoteReceipt<'a>, BackendError> {
    let command = WireCommand::try_from(&queued.command).map_err(|error| error.to_api())?;
    let mut payload = WireCommandRequest::new(workspace.clone(), command);
    payload.permission_grant = queued.permission_grant;
    payload.recovery_grant = queued.recovery_grant;
    client
        .start_notifying_call_at(
            sequence,
            OPERATION_COMMAND,
            serde_json::to_value(payload).map_err(encoding_failed)?,
            Some(thread::current()),
        )
        .map_err(remote_failed)
}

fn run(
    client: &RemoteClient,
    workspace: &WireWorkspaceKey,
    receiver: RequestReceiver<QueuedCommand, CommandResult>,
    slots: &Mutex<Slots>,
) {
    let mut waiting = VecDeque::<(Key, Request)>::new();
    let mut active = HashMap::<Key, (RemoteReceipt<'_>, Completion<CommandResult>)>::new();
    let mut disconnected = false;
    loop {
        active.retain(|key, (receipt, completion)| {
            let result = match receipt.try_result::<WireCommandResult>() {
                Ok(None) => return true,
                Ok(Some(result)) => result.to_api().map_err(|e| e.to_api()),
                Err(error) => Err(remote_failed(error)),
            };
            slots.lock_or_recover().release(key);
            let _ = completion.complete(result);
            false
        });
        // Scan in admission order. An occupied A blocks later A entries, but
        // not B; a workspace barrier must wait for all preceding work.
        let mut i = 0;
        while i < waiting.len() && !active.contains_key(&None) {
            let key = &waiting[i].0;
            if key.is_none() && (i != 0 || !active.is_empty()) {
                break;
            }
            if active.contains_key(key) {
                i += 1;
                continue;
            }
            let (key, req) = waiting.remove(i).unwrap();
            if matches!(req.completion.begin_execution(), Ok(true)) {
                match start(
                    client,
                    workspace,
                    req.completion.id().sequence,
                    &req.payload,
                ) {
                    Ok(receipt) => {
                        active.insert(key, (receipt, req.completion));
                        continue;
                    }
                    Err(error) => {
                        slots.lock_or_recover().release(&key);
                        let _ = req.completion.complete(Err(error));
                        continue;
                    }
                }
            }
            slots.lock_or_recover().release(&key);
        }
        if let Some(deadline) = active.values().map(|(receipt, _)| receipt.deadline()).min() {
            if !disconnected {
                match receiver.try_recv() {
                    Ok(req) => {
                        waiting.push_back((target(&req.payload.command), req));
                        continue;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => disconnected = true,
                    Err(std::sync::mpsc::TryRecvError::Empty) => (),
                }
            }
            // A send or a delivered reply leaves a wake token even if it
            // races this park. The original deadline bounds a silent peer.
            thread::park_timeout(deadline.saturating_duration_since(std::time::Instant::now()));
        } else if disconnected {
            return;
        } else {
            match receiver.recv_timeout(WORKER_IDLE) {
                Ok(req) => waiting.push_back((target(&req.payload.command), req)),
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => disconnected = true,
            }
        }
    }
}
