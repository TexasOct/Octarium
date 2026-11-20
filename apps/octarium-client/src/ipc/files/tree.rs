//! Subscribe to verified directory snapshots and changes on the acquired workspace lane.
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use octarium_sync::PoisonExt;
use octarium_ui_files::{DirectoryReplica, DirectoryUpdate, WorkspaceError, WorkspaceNode};
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    files::{
        MAX_FILE_WATCH_DIRECTORIES, OPERATION_FILES_TREE, WireDirectoryChange,
        WireDirectoryInterest, WireFileFailure, WireFilesTreeAction, WireFilesTreeRequest,
    },
    ids::WirePath,
    lifecycle::WireSubscriptionEventBody,
};

use super::RemoteFiles;
use crate::ipc::remote::SubscriptionFrame;

mod baseline;
#[cfg(all(test, unix))]
mod tests;

static WORKERS: AtomicUsize = AtomicUsize::new(0);
const MAX_WORKERS: usize = 64;
const MAX_READY: usize = 32;
const MAX_READY_BYTES: usize = 16 * 1024 * 1024;
type Interest = Vec<(PathBuf, u64)>;

impl RemoteFiles {
    pub(crate) fn directory_replica(self) -> Result<Box<dyn DirectoryReplica>, String> {
        if !self.tree_stream {
            return Err(
                "This daemon does not support Files subscriptions; update the daemon".into(),
            );
        }
        WORKERS
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_WORKERS).then_some(n + 1)
            })
            .map_err(|_| "Files subscription worker limit reached")?;
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let worker = thread::Builder::new()
            .name("client-files-replica".into())
            .spawn(move || {
                struct Slot;
                impl Drop for Slot {
                    fn drop(&mut self) {
                        WORKERS.fetch_sub(1, Ordering::AcqRel);
                    }
                }
                let _slot = Slot;
                if let Err(error) = run(&self, &shared) {
                    publish(&shared, Err(error));
                }
            })
            .map_err(|e| {
                WORKERS.fetch_sub(1, Ordering::AcqRel);
                e.to_string()
            })?;
        Ok(Box::new(Replica {
            state,
            worker: worker.thread().clone(),
        }))
    }
}

#[derive(Default)]
struct State {
    stopped: bool,
    interest: Option<Interest>,
    updates: Vec<DirectoryUpdate>,
    ready_bytes: usize,
    error: Option<String>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}
struct Replica {
    state: Arc<Mutex<State>>,
    worker: thread::Thread,
}
impl DirectoryReplica for Replica {
    fn set_interest(&mut self, interest: Interest) {
        self.state.lock_or_recover().interest = Some(interest);
        self.worker.unpark();
    }
    fn take_updates(&mut self) -> Result<Vec<DirectoryUpdate>, String> {
        let mut state = self.state.lock_or_recover();
        if let Some(error) = &state.error {
            return Err(error.clone());
        }
        state.ready_bytes = 0;
        Ok(std::mem::take(&mut state.updates))
    }
    fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        let mut state = self.state.lock_or_recover();
        state.wake = Some(wake.clone());
        if state.error.is_some() || !state.updates.is_empty() {
            drop(state);
            wake();
        }
    }
}
impl Drop for Replica {
    fn drop(&mut self) {
        let mut state = self.state.lock_or_recover();
        state.stopped = true;
        state.wake = None;
        self.worker.unpark();
    }
}

fn publish(shared: &Mutex<State>, result: Result<DirectoryUpdate, String>) -> bool {
    let mut state = shared.lock_or_recover();
    if state.stopped {
        return false;
    }
    match result {
        Ok(update) => {
            let weight = update.path.as_os_str().len()
                + match &update.entries {
                    Ok(entries) => entries
                        .iter()
                        .map(|entry| 128 + entry.name.len() + entry.relative_path.as_os_str().len())
                        .sum::<usize>(),
                    Err(WorkspaceError::Unreadable(detail)) => detail.len(),
                    Err(_) => 0,
                };
            if state.updates.len() < MAX_READY && weight <= MAX_READY_BYTES - state.ready_bytes {
                state.ready_bytes += weight;
                state.updates.push(update);
            } else {
                state.error =
                    Some("Files replica fell behind; a fresh subscription is required".into());
            }
        }
        Err(error) => state.error = Some(error),
    }
    if state.error.is_some() {
        state.updates.clear();
        state.ready_bytes = 0;
    }
    let keep_running = state.error.is_none();
    let wake = state.wake.clone();
    drop(state);
    if let Some(wake) = wake {
        wake();
    }
    keep_running
}

fn run(files: &RemoteFiles, shared: &Mutex<State>) -> Result<(), String> {
    if shared.lock_or_recover().stopped {
        return Ok(());
    }
    let stream = files
        .client
        .subscribe_files(files.workspace().into(), files.tree_delta)
        .map_err(|e| e.to_string())?;
    stream.wake_current_thread();
    let mut revision = 0;
    let mut active = BTreeMap::new();
    let mut baselines = baseline::Baselines::default();
    loop {
        let pending = {
            let mut state = shared.lock_or_recover();
            if state.stopped {
                return Ok(());
            }
            state.interest.take()
        };
        if let Some(interest) = pending {
            if interest.len() > MAX_FILE_WATCH_DIRECTORIES {
                return Err("Too many expanded directories for the Files subscription".into());
            }
            let next: BTreeMap<_, _> = interest.iter().cloned().collect();
            baselines.retain(|path| next.get(path) == active.get(path) && next.contains_key(path));
            active = next;
            let directories = interest
                .into_iter()
                .map(|(path, token)| {
                    let path = if path.as_os_str().is_empty() {
                        None
                    } else {
                        Some(WirePath::from_path(&path).map_err(|e| e.detail)?)
                    };
                    Ok(WireDirectoryInterest { path, token })
                })
                .collect::<Result<Vec<_>, String>>()?;
            let ack: u64 = files
                .client
                .call(
                    OPERATION_FILES_TREE,
                    serde_json::to_value(WireFilesTreeRequest {
                        schema: WIRE_SCHEMA_VERSION,
                        subscription: stream.id(),
                        action: WireFilesTreeAction::SetInterest { directories },
                    })
                    .map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
            if ack != stream.id() {
                return Err("Unexpected Files interest acknowledgement".into());
            }
        }
        while let Some(frame) = stream.try_next() {
            match frame {
                SubscriptionFrame::Event(event) if event.revision == revision + 1 => {
                    revision = event.revision;
                    let (directory, change) = match event.event {
                        WireSubscriptionEventBody::FileDirectoryPatched { directory, change }
                            if files.tree_delta =>
                        {
                            (directory, change)
                        }
                        WireSubscriptionEventBody::FileDirectoryChanged { update }
                            if !files.tree_delta =>
                        {
                            (
                                update.directory,
                                WireDirectoryChange::Snapshot {
                                    entries: update.entries,
                                    delta_base: false,
                                },
                            )
                        }
                        _ => return Err("Unexpected Files subscription event".into()),
                    };
                    let path = directory
                        .path
                        .map(|path| path.to_path_buf())
                        .unwrap_or_default();
                    if active.get(&path) != Some(&directory.token) {
                        continue;
                    }
                    let entries = baselines
                        .apply(&path, change)?
                        .map_err(|error| match error {
                            WireFileFailure::Denied => WorkspaceError::Denied,
                            WireFileFailure::Missing => WorkspaceError::Missing,
                            WireFileFailure::ReadFailed { detail } => {
                                WorkspaceError::Unreadable(detail)
                            }
                            error => WorkspaceError::Unreadable(format!(
                                "Directory read failed: {error:?}"
                            )),
                        })
                        .map(|nodes| {
                            nodes
                                .into_iter()
                                .map(|node| WorkspaceNode {
                                    name: node.name,
                                    relative_path: node.path.to_path_buf(),
                                    is_directory: node.is_directory,
                                    is_symlink: node.is_symlink,
                                    size: node.size,
                                    modified: node.modified,
                                })
                                .collect()
                        });
                    if !publish(
                        shared,
                        Ok(DirectoryUpdate {
                            path,
                            token: directory.token,
                            entries,
                        }),
                    ) {
                        return Ok(());
                    }
                }
                SubscriptionFrame::Event(_) => return Err("Files subscription revision gap".into()),
                SubscriptionFrame::Resync(event) => return Err(event.reason),
                SubscriptionFrame::Closed(reason) => return Err(reason),
            }
        }
        thread::park();
    }
}
