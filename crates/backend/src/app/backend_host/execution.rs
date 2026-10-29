//! Process admission shared by every workspace retained by one application.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Context as _, Result, bail};
use minipi_api::ServiceId;

use crate::{
    domain::SessionId,
    pi::{
        history::{SessionHeaderWire, saved::RecordedSelection},
        protocol::ExtensionUiResponse,
        runtime::{
            EventReadyWake, RuntimeCommandError, RuntimeEvent, RuntimeStatus, RuntimeStopOutcome,
        },
    },
    sessions::RuntimeAdapter,
};

const MAX_HEADER_BYTES: u64 = 8192;
const MAX_RESERVATIONS: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ExecutionKey {
    Session {
        root: PathBuf,
        id: SessionId,
    },
    File(PathBuf),
    #[cfg(unix)]
    FileIdentity {
        device: u64,
        inode: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Claim {
    sequence: u64,
    service: ServiceId,
    session: SessionId,
    keys: Vec<ExecutionKey>,
    generation: Option<u64>,
    ready: bool,
}

#[derive(Default)]
struct State {
    sequence: u64,
    keys: HashMap<ExecutionKey, u64>,
    claims: HashMap<u64, (ServiceId, SessionId)>,
}

#[derive(Clone, Default)]
pub(super) struct ExecutionReservations(Arc<Mutex<State>>);

impl ExecutionReservations {
    fn reserve(
        &self,
        service: &ServiceId,
        session: &SessionId,
        keys: Vec<ExecutionKey>,
    ) -> Result<Claim> {
        let mut state = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("execution reservations poisoned"))?;
        if keys.iter().any(|key| state.keys.contains_key(key)) {
            bail!("session execution is already reserved");
        }
        if state.claims.len() >= MAX_RESERVATIONS {
            bail!("session execution reservation capacity reached");
        }
        let sequence = state
            .sequence
            .checked_add(1)
            .context("execution reservation identity exhausted")?;
        state.sequence = sequence;
        for key in &keys {
            state.keys.insert(key.clone(), sequence);
        }
        state
            .claims
            .insert(sequence, (service.clone(), session.clone()));
        Ok(Claim {
            sequence,
            service: service.clone(),
            session: session.clone(),
            keys,
            generation: None,
            ready: false,
        })
    }

    fn owns(&self, claim: &Claim) -> bool {
        self.0.lock().is_ok_and(|state| {
            state.claims.get(&claim.sequence)
                == Some(&(claim.service.clone(), claim.session.clone()))
                && claim
                    .keys
                    .iter()
                    .all(|key| state.keys.get(key) == Some(&claim.sequence))
        })
    }

    fn release(&self, claim: &Claim) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        if state.claims.get(&claim.sequence)
            != Some(&(claim.service.clone(), claim.session.clone()))
        {
            return;
        }
        state.claims.remove(&claim.sequence);
        for key in &claim.keys {
            if state.keys.get(key) == Some(&claim.sequence) {
                state.keys.remove(key);
            }
        }
    }
}

/// Existing ancestors are canonicalized without creating an unsaved directory.
/// Raw process arguments are retained by the caller.
fn canonical_directory(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        bail!("session directory must be absolute");
    }
    let mut parent = path.to_path_buf();
    let mut suffix = Vec::new();
    let mut canonical = loop {
        match parent.canonicalize() {
            Ok(canonical) => break canonical,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if std::fs::symlink_metadata(&parent).is_ok() {
                    bail!("session directory contains an unavailable alias");
                }
                let Some(component) = parent.components().next_back() else {
                    return Err(error.into());
                };
                suffix.push(component.as_os_str().to_owned());
                if !parent.pop() {
                    return Err(error.into());
                }
            }
            Err(error) => return Err(error).context("session directory cannot be canonicalized"),
        }
    };
    if !canonical.is_dir() {
        bail!("session directory ancestor is not a directory");
    }
    for component in suffix.into_iter().rev() {
        match Path::new(&component).components().next() {
            Some(Component::CurDir) => {}
            Some(Component::ParentDir) => {
                canonical.pop();
            }
            Some(Component::Normal(value)) => canonical.push(value),
            _ => bail!("invalid session directory component"),
        }
    }
    Ok(canonical)
}

fn execution_keys(
    session: &SessionId,
    workspace: &Path,
    root: &Path,
    file: Option<&Path>,
) -> Result<Vec<ExecutionKey>> {
    if session.0.is_empty() {
        bail!("empty session execution identity");
    }
    let workspace = workspace
        .canonicalize()
        .context("execution workspace is unavailable")?;
    let root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        workspace.join(root)
    };
    let root = canonical_directory(&root)?;
    let mut keys = vec![ExecutionKey::Session {
        root,
        id: session.clone(),
    }];
    if let Some(file) = file {
        let file = file
            .canonicalize()
            .context("saved session is unavailable")?;
        let source = std::fs::File::open(&file).context("saved session cannot be read")?;
        let metadata = source.metadata()?;
        if !metadata.is_file() {
            bail!("saved session is not a regular file");
        }
        let mut header = String::new();
        BufReader::new(source)
            .take(MAX_HEADER_BYTES + 1)
            .read_line(&mut header)?;
        if header.len() as u64 > MAX_HEADER_BYTES {
            bail!("saved session header exceeds its bound");
        }
        let raw: serde_json::Value =
            serde_json::from_str(&header).context("saved session header is malformed")?;
        if !raw.is_object() {
            bail!("saved session header is not an object");
        }
        let header: SessionHeaderWire = serde_json::from_value(raw)?;
        if header.record_type.as_deref() != Some("session")
            || header.id.as_deref() != Some(session.0.as_ref())
        {
            bail!("saved session header identity changed");
        }
        let cwd = PathBuf::from(
            header
                .cwd
                .context("saved session header has no workspace")?,
        );
        if cwd.canonicalize().ok().as_ref() != Some(&workspace) {
            bail!("saved session belongs to another workspace");
        }
        let source_root = ExecutionKey::Session {
            root: file
                .parent()
                .context("saved session has no directory")?
                .to_path_buf(),
            id: session.clone(),
        };
        if !keys.contains(&source_root) {
            keys.push(source_root);
        }
        keys.push(ExecutionKey::File(file));
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            keys.push(ExecutionKey::FileIdentity {
                device: metadata.dev(),
                inode: metadata.ino(),
            });
        }
    }
    Ok(keys)
}

pub(super) struct ReservedRuntime {
    runtime: Box<dyn RuntimeAdapter>,
    reservations: ExecutionReservations,
    service: ServiceId,
    claims: HashMap<SessionId, Claim>,
}

impl ReservedRuntime {
    pub(super) fn new(
        runtime: Box<dyn RuntimeAdapter>,
        reservations: ExecutionReservations,
        service: ServiceId,
    ) -> Self {
        Self {
            runtime,
            reservations,
            service,
            claims: HashMap::new(),
        }
    }

    fn can_deliver(&self, session: &SessionId) -> bool {
        self.claims.get(session).is_some_and(|claim| {
            claim.ready && self.reservations.owns(claim) && matches!(self.runtime.status(session), RuntimeStatus::Running { generation } if Some(generation) == claim.generation)
        })
    }

    fn release_drained(&mut self) {
        self.claims.retain(|session, claim| {
            if matches!(self.runtime.status(session), RuntimeStatus::NotRunning) {
                self.reservations.release(claim);
                false
            } else {
                true
            }
        });
    }
}

impl RuntimeAdapter for ReservedRuntime {
    fn set_logger(&mut self, logger: Option<minipi_logging::Logger>) {
        self.runtime.set_logger(logger);
    }
    fn bind_session_identity(&mut self, id: &SessionId, context: minipi_logging::LogContext) {
        self.runtime.bind_session_identity(id, context);
    }
    fn reserve_queue_response_custody(&mut self, session: &SessionId, generation: u64) -> bool {
        self.can_deliver(session)
            && self
                .claims
                .get(session)
                .is_some_and(|claim| claim.generation == Some(generation))
            && self
                .runtime
                .reserve_queue_response_custody(session, generation)
    }

    fn queue_responses_drained(&self, session: &SessionId, generation: u64) -> bool {
        // Cleanup authority belongs to the original native custody record,
        // even after the current execution/source claim has been released.
        self.runtime.queue_responses_drained(session, generation)
    }

    fn release_queue_response_custody(&mut self, session: &SessionId, generation: u64) {
        self.runtime
            .release_queue_response_custody(session, generation);
    }

    fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        self.runtime.set_event_ready_wake(wake);
    }

    fn status(&self, session: &SessionId) -> RuntimeStatus {
        let status = self.runtime.status(session);
        match status {
            RuntimeStatus::Running { generation } => match self.claims.get(session) {
                Some(claim)
                    if claim.ready
                        && claim.generation == Some(generation)
                        && self.reservations.owns(claim) =>
                {
                    status
                }
                Some(claim) => RuntimeStatus::Stopping {
                    generation: claim.generation.unwrap_or(generation),
                },
                None => RuntimeStatus::NotRunning,
            },
            _ => status,
        }
    }

    fn start_selected(
        &mut self,
        session: SessionId,
        workspace: &Path,
        root: &Path,
        file: Option<&Path>,
        selection: &RecordedSelection,
    ) -> Result<u64> {
        let keys = execution_keys(&session, workspace, root, file)?;
        self.release_drained();
        if let Some(claim) = self.claims.get(&session) {
            if claim.keys != keys || !self.reservations.owns(claim) {
                bail!("session execution source changed");
            }
            if !claim.ready
                || !matches!(self.runtime.status(&session), RuntimeStatus::Running { generation } if Some(generation) == claim.generation)
            {
                bail!("previous session execution has not settled");
            }
        } else {
            let claim = self.reservations.reserve(&self.service, &session, keys)?;
            self.claims.insert(session.clone(), claim);
        }
        let result = self
            .runtime
            .start_selected(session.clone(), workspace, root, file, selection);
        let generation = match &result {
            Ok(generation) => Some(*generation),
            Err(_) => match self.runtime.status(&session) {
                RuntimeStatus::Running { generation } | RuntimeStatus::Stopping { generation } => {
                    Some(generation)
                }
                RuntimeStatus::NotRunning => None,
            },
        };
        let claim = self.claims.get_mut(&session).expect("reserved startup");
        claim.generation = generation;
        claim.ready = result.is_ok();
        self.release_drained();
        result
    }

    fn send_command(
        &mut self,
        session: &SessionId,
        command: serde_json::Value,
    ) -> std::result::Result<String, RuntimeCommandError> {
        if !self.can_deliver(session) {
            return Err(RuntimeCommandError::NotRunning {
                session_id: session.clone(),
            });
        }
        self.runtime.send_command(session, command)
    }

    fn extension_response_typed(
        &mut self,
        session: &SessionId,
        response: ExtensionUiResponse,
    ) -> std::result::Result<(), RuntimeCommandError> {
        if !self.can_deliver(session) {
            return Err(RuntimeCommandError::NotRunning {
                session_id: session.clone(),
            });
        }
        self.runtime.extension_response_typed(session, response)
    }

    fn stop(&mut self, session: &SessionId, timeout: Duration) -> RuntimeStopOutcome {
        self.release_drained();
        let Some(claim) = self.claims.get(session) else {
            return RuntimeStopOutcome::NotRunning {
                session_id: session.clone(),
            };
        };
        if !self.reservations.owns(claim)
            || !matches!(self.runtime.status(session), RuntimeStatus::Running { generation } | RuntimeStatus::Stopping { generation } if Some(generation) == claim.generation)
        {
            return RuntimeStopOutcome::TimedOut {
                session_id: session.clone(),
                generation: claim.generation.unwrap_or(0),
            };
        }
        let outcome = self.runtime.stop(session, timeout);
        self.release_drained();
        outcome
    }

    fn poll(&mut self) -> Vec<RuntimeEvent> {
        let events = self.runtime.poll();
        self.release_drained();
        events
    }
}

#[cfg(test)]
mod tests;
