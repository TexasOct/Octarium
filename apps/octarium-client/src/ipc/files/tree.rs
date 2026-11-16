//! The Files tree's `WorkspaceService` over an acquired workspace lane: wire
//! directory listing and the daemon directory watch. Every call blocks and
//! runs on the browser actor or this watch's own worker, never the UI.
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use octarium_sync::PoisonExt;
use octarium_ui_files::{
    DirectoryChanges, DirectoryWatch, WorkspaceError, WorkspaceNode, WorkspaceService,
};
use octarium_wire::{
    files::{
        MAX_FILE_WATCH_DIRECTORIES, WireDirectoryChanges, WireFileFailure, WireFileOperation,
        WireFileValue,
    },
    ids::WirePath,
};

use super::RemoteFiles;

impl RemoteFiles {
    /// This lane as the Files tree's directory service. The empty relative
    /// path is the workspace root.
    pub(crate) fn workspace_service(self) -> WorkspaceService {
        let list = self.clone();
        WorkspaceService::new(self.workspace().workspace.clone(), move |path| {
            list_directory(&list, path)
        })
        .with_watch(move || {
            DaemonDirectoryWatch::new(self.clone())
                .map(|watch| Box::new(watch) as Box<dyn DirectoryWatch>)
        })
    }
}

fn list_directory(files: &RemoteFiles, path: &Path) -> Result<Vec<WorkspaceNode>, WorkspaceError> {
    let path = if path.as_os_str().is_empty() {
        None
    } else {
        Some(WirePath::from_path(path).map_err(|e| WorkspaceError::Unreadable(e.to_string()))?)
    };
    match files
        .execute(WireFileOperation::List { path })
        .map_err(|e| WorkspaceError::Unreadable(e.to_string()))?
    {
        Ok(WireFileValue::Directory { entries }) => Ok(entries
            .into_iter()
            .map(|node| WorkspaceNode {
                name: node.name,
                relative_path: node.path.to_path_buf(),
                is_directory: node.is_directory,
                is_symlink: node.is_symlink,
                size: node.size,
                modified: node.modified,
            })
            .collect()),
        Ok(_) => Err(WorkspaceError::Unreadable(
            "Unexpected directory response".into(),
        )),
        Err(WireFileFailure::Denied) => Err(WorkspaceError::Denied),
        Err(WireFileFailure::Missing) => Err(WorkspaceError::Missing),
        Err(WireFileFailure::ReadFailed { detail }) => Err(WorkspaceError::Unreadable(detail)),
        Err(error) => Err(WorkspaceError::Unreadable(format!(
            "Directory read failed: {error:?}"
        ))),
    }
}

// Transport-only implementation of the neutral watch port. The daemon owns
// native registration/containment; this worker carries one acquired scope.
static WATCH_WORKERS: AtomicUsize = AtomicUsize::new(0);
const MAX_WATCH_WORKERS: usize = 64;

#[derive(Default)]
struct WatchState {
    stopped: bool,
    directories: Vec<PathBuf>,
    ready: Option<DirectoryChanges>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}
type WatchShared = Arc<(Mutex<WatchState>, Condvar)>;

struct DaemonDirectoryWatch {
    shared: WatchShared,
}
impl DaemonDirectoryWatch {
    fn new(files: RemoteFiles) -> Result<Self, String> {
        WATCH_WORKERS
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < MAX_WATCH_WORKERS).then_some(count + 1)
            })
            .map_err(|_| "client watch worker limit reached")?;
        let shared: WatchShared = Arc::new((Mutex::new(WatchState::default()), Condvar::new()));
        let worker = shared.clone();
        if let Err(error) = thread::Builder::new()
            .name("octarium-files-watch".into())
            .spawn(move || {
                struct Slot;
                impl Drop for Slot {
                    fn drop(&mut self) {
                        WATCH_WORKERS.fetch_sub(1, Ordering::AcqRel);
                    }
                }
                let _slot = Slot;
                run_watch(files, &worker);
            })
        {
            WATCH_WORKERS.fetch_sub(1, Ordering::AcqRel);
            return Err(error.to_string());
        }
        Ok(Self { shared })
    }
}
impl DirectoryWatch for DaemonDirectoryWatch {
    fn poll(&mut self) -> Option<DirectoryChanges> {
        self.shared.0.lock_or_recover().ready.take()
    }
    fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        let ready = {
            let mut state = self.shared.0.lock_or_recover();
            state.wake = Some(wake.clone());
            state.ready.is_some()
        };
        if ready {
            wake();
        }
    }
    fn set_directories(&mut self, mut directories: Vec<PathBuf>) {
        directories.sort();
        directories.dedup();
        let mut state = self.shared.0.lock_or_recover();
        if state.directories != directories {
            state.directories = directories;
            self.shared.1.notify_one();
        }
    }
}
impl Drop for DaemonDirectoryWatch {
    fn drop(&mut self) {
        let mut state = self.shared.0.lock_or_recover();
        state.stopped = true;
        state.wake = None;
        self.shared.1.notify_one();
    }
}
fn watch_execute(
    files: &RemoteFiles,
    operation: WireFileOperation,
) -> Result<WireFileValue, String> {
    files
        .execute(operation)
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("daemon directory watch: {error:?}"))
}
fn run_watch(files: RemoteFiles, shared: &WatchShared) {
    // Never re-open after an unknown admission/outcome. Scope loss/EOF also
    // reclaims daemon resources if an original WatchOpen reply was unreadable.
    if shared.0.lock_or_recover().stopped {
        return;
    }
    let watch = match watch_execute(&files, WireFileOperation::WatchOpen) {
        Ok(WireFileValue::Watch { watch }) => watch,
        result => {
            publish_changes(
                shared,
                DirectoryChanges::new(
                    vec![],
                    true,
                    Some(format!("directory watch admission failed: {result:?}")),
                ),
            );
            return;
        }
    };
    loop {
        let directories = {
            let state = shared.0.lock_or_recover();
            if state.stopped {
                break;
            }
            if state.directories.len() > MAX_FILE_WATCH_DIRECTORIES {
                Err("directory watch scope exceeds daemon limit".to_owned())
            } else {
                state
                    .directories
                    .iter()
                    .map(|path| {
                        if path.as_os_str().is_empty() {
                            Ok(None)
                        } else {
                            WirePath::from_path(path)
                                .map(Some)
                                .map_err(|error| error.detail)
                        }
                    })
                    .collect::<Result<Vec<_>, _>>()
            }
        };
        let result = directories.and_then(|directories| {
            watch_execute(&files, WireFileOperation::WatchPoll { watch, directories })
        });
        match result {
            Ok(WireFileValue::Changes {
                changes: Some(changes),
            }) => {
                publish_changes(shared, changes_from_wire(changes));
            }
            Ok(WireFileValue::Changes { changes: None }) => {}
            other => {
                publish_changes(
                    shared,
                    DirectoryChanges::new(
                        vec![],
                        true,
                        Some(format!("directory observation ended: {other:?}")),
                    ),
                );
                break;
            }
        }
        let state = shared.0.lock_or_recover();
        if state.stopped {
            break;
        }
        let _ = shared.1.wait_timeout(state, Duration::from_millis(100));
    }
    // Drop only revokes the mailbox. This original worker performs cleanup;
    // neither the UI nor the connection worker waits for a network receipt.
    let _ = watch_execute(&files, WireFileOperation::WatchClose { watch });
}
fn changes_from_wire(changes: WireDirectoryChanges) -> DirectoryChanges {
    DirectoryChanges::new(
        changes
            .directories
            .into_iter()
            .map(|path| path.map(|path| path.to_path_buf()).unwrap_or_default())
            .collect(),
        changes.all,
        changes.failure,
    )
}
fn publish_changes(shared: &WatchShared, changes: DirectoryChanges) {
    let wake = {
        let mut state = shared.0.lock_or_recover();
        if state.stopped {
            return;
        }
        let pending = state.ready.get_or_insert_with(DirectoryChanges::default);
        pending.all |= changes.all;
        if changes.failure.is_some() {
            pending.failure = changes.failure;
        }
        if pending.all {
            pending.directories.clear();
        } else {
            let mut paths: BTreeSet<_> = pending.directories.drain(..).collect();
            for path in changes.directories {
                paths.insert(path);
                if paths.len() > MAX_FILE_WATCH_DIRECTORIES {
                    pending.all = true;
                    paths.clear();
                    break;
                }
            }
            pending.directories = paths.into_iter().collect();
        }
        state.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}
