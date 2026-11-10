//! A memory-only UI mailbox. Native directory watches and their path validation
//! live in the daemon; this worker only carries desired scope and invalidations.
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use octarium_ui_files::{DirectoryChanges, DirectoryWatch};
use octarium_wire::{
    MAX_FILE_WATCH_DIRECTORIES, WireDirectoryChanges, WireFileOperation, WireFileValue, WirePath,
};
static WORKERS: AtomicUsize = AtomicUsize::new(0);
const MAX_WORKERS: usize = 64;
#[derive(Default)]
struct State {
    stopped: bool,
    directories: Vec<PathBuf>,
    ready: Option<DirectoryChanges>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}
type Shared = Arc<(Mutex<State>, Condvar)>;
pub struct DaemonDirectoryWatch {
    shared: Shared,
}
impl DaemonDirectoryWatch {
    pub fn new(files: crate::RemoteFiles) -> Result<Self, String> {
        WORKERS
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_WORKERS).then_some(n + 1)
            })
            .map_err(|_| "client watch worker limit reached")?;
        let shared: Shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let worker = shared.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("daemon-directory-observer".into())
            .spawn(move || {
                struct Slot;
                impl Drop for Slot {
                    fn drop(&mut self) {
                        WORKERS.fetch_sub(1, Ordering::AcqRel);
                    }
                }
                let _slot = Slot;
                run(files, &worker);
            })
        {
            WORKERS.fetch_sub(1, Ordering::AcqRel);
            return Err(error.to_string());
        }
        Ok(Self { shared })
    }
}
impl DirectoryWatch for DaemonDirectoryWatch {
    fn poll(&mut self) -> Option<DirectoryChanges> {
        self.shared
            .0
            .lock()
            .expect("directory observer poisoned")
            .ready
            .take()
    }
    fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        let ready = {
            let mut state = self.shared.0.lock().expect("directory observer poisoned");
            state.wake = Some(wake.clone());
            state.ready.is_some()
        };
        if ready {
            wake();
        }
    }
    fn set_directories(&mut self, directories: Vec<PathBuf>) {
        let mut state = self.shared.0.lock().expect("directory observer poisoned");
        // Preserve the entire desired scope or fail explicitly, never silently
        // truncate expansion interest and pretend a dropped branch is watched.
        if directories.len() > MAX_FILE_WATCH_DIRECTORIES {
            drop(state);
            publish(
                &self.shared,
                DirectoryChanges::new(
                    vec![],
                    true,
                    Some("directory watch scope exceeds daemon limit".into()),
                ),
            );
            return;
        }
        state.directories = directories;
        self.shared.1.notify_one();
    }
}
impl Drop for DaemonDirectoryWatch {
    fn drop(&mut self) {
        let mut state = self.shared.0.lock().expect("directory observer poisoned");
        state.stopped = true;
        state.wake = None;
        self.shared.1.notify_one();
    }
}
fn execute(
    files: &crate::RemoteFiles,
    operation: WireFileOperation,
) -> Result<WireFileValue, String> {
    files
        .execute(operation)
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("daemon directory watch: {e:?}"))
}
fn run(files: crate::RemoteFiles, shared: &Shared) {
    let watch = match execute(&files, WireFileOperation::WatchOpen) {
        Ok(WireFileValue::Watch { watch }) => watch,
        result => {
            publish(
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
            let state = shared.0.lock().expect("directory observer poisoned");
            if state.stopped {
                break;
            }
            state
                .directories
                .iter()
                .map(|path| {
                    if path.as_os_str().is_empty() {
                        Ok(None)
                    } else {
                        WirePath::from_path(path).map(Some).map_err(|e| e.detail)
                    }
                })
                .collect::<Result<Vec<_>, _>>()
        };
        let result = directories.and_then(|directories| {
            execute(&files, WireFileOperation::WatchPoll { watch, directories })
        });
        match result {
            Ok(WireFileValue::Changes {
                changes: Some(changes),
            }) => publish(shared, changes_from_wire(changes)),
            Ok(WireFileValue::Changes { changes: None }) => {}
            other => {
                publish(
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
        let state = shared.0.lock().expect("directory observer poisoned");
        if state.stopped {
            break;
        }
        let _ = shared.1.wait_timeout(state, Duration::from_millis(100));
    }
    // Only this worker performs network I/O. Drop itself is memory-only; the
    // daemon also revokes native resources on scope loss, EOF and idle expiry.
    let _ = execute(&files, WireFileOperation::WatchClose { watch });
}
fn changes_from_wire(changes: WireDirectoryChanges) -> DirectoryChanges {
    DirectoryChanges::new(
        changes
            .directories
            .into_iter()
            .map(|p| p.map(|p| p.to_path_buf()).unwrap_or_default())
            .collect(),
        changes.all,
        changes.failure,
    )
}
fn publish(shared: &Shared, changes: DirectoryChanges) {
    let wake = {
        let mut state = shared.0.lock().expect("directory observer poisoned");
        if state.stopped {
            return;
        }
        if let Some(pending) = state.ready.as_mut() {
            pending.all |= changes.all;
            if changes.failure.is_some() {
                pending.failure = changes.failure;
            }
            let paths: BTreeSet<_> = pending
                .directories
                .drain(..)
                .chain(changes.directories)
                .collect();
            if paths.len() > MAX_FILE_WATCH_DIRECTORIES {
                pending.all = true;
                pending.directories.clear();
            } else {
                pending.directories = paths.into_iter().collect();
            }
        } else {
            state.ready = Some(changes);
        }
        state.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}
