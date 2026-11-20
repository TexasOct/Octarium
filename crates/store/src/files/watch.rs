//! Native structural invalidations. The worker owns all registration I/O;
//! consumers only drain a bounded, coalesced in-memory mailbox.
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher, event::ModifyKind};
use octarium_sync::PoisonExt;

use super::WorkspaceService;

const MAX_DIRS: usize = 256;
const DEBOUNCE: Duration = Duration::from_millis(80);
#[derive(Default)]
struct State {
    stopped: bool,
    exited: bool,
    pending: bool,
    all: bool,
    paths: BTreeSet<PathBuf>,
    replaced: BTreeSet<PathBuf>,
    error: Option<String>,
    ready: Option<StructureChanges>,
    desired: BTreeSet<PathBuf>,
    scope_pending: bool,
    entry_metadata: bool,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}
type Shared = Arc<(Mutex<State>, Condvar)>;
/// A coalesced invalidation. `is_full` requests reconciliation of cached branches;
/// otherwise only the listed directories are affected.
#[derive(Default)]
pub struct StructureChanges {
    directories: BTreeSet<PathBuf>,
    all: bool,
    failure: Option<String>,
}
impl StructureChanges {
    pub fn directories(&self) -> impl Iterator<Item = &Path> {
        self.directories.iter().map(PathBuf::as_path)
    }
    pub fn is_full(&self) -> bool {
        self.all
    }
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }
}
/// Owned by one active Files tree. Drop revokes callbacks and wakes the worker;
/// the worker then drops native subscriptions, without joining from the UI thread.
pub struct StructureWatch {
    shared: Shared,
}
impl StructureWatch {
    /// Starts one background worker; no directory traversal happens on the caller.
    pub fn new(service: WorkspaceService) -> Result<Self, String> {
        Self::start(service, false)
    }

    /// Observe changes that can affect directory entry size or modified time.
    pub fn with_entry_metadata(service: WorkspaceService) -> Result<Self, String> {
        Self::start(service, true)
    }

    fn start(service: WorkspaceService, entry_metadata: bool) -> Result<Self, String> {
        let shared: Shared = Arc::new((
            Mutex::new(State {
                desired: BTreeSet::from([PathBuf::new()]),
                entry_metadata,
                ..Default::default()
            }),
            Condvar::new(),
        ));
        let worker = shared.clone();
        thread::Builder::new()
            .name("files-structure-watch".into())
            .spawn(move || run(service, worker))
            .map_err(|error| error.to_string())?;
        Ok(Self { shared })
    }
    /// Memory-only scope replacement. Registration and its reconciliation barrier
    /// run on the worker; collapsed subtrees never need directory registrations.
    pub fn set_directories(&mut self, directories: Vec<PathBuf>) {
        let mut desired: BTreeSet<_> = directories.into_iter().collect();
        desired.insert(PathBuf::new());
        let mut state = self.shared.0.lock_or_recover();
        if !state.stopped && state.desired != desired {
            state.desired = desired;
            state.scope_pending = true;
            self.shared.1.notify_one();
        }
    }
    /// Install a coalesced consumer wake. A result published before installation
    /// remains ready and wakes the new consumer without a polling timer.
    pub fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        let ready = {
            let mut state = self.shared.0.lock_or_recover();
            if state.stopped {
                return;
            }
            state.wake = Some(wake.clone());
            state.ready.is_some()
        };
        if ready {
            wake();
        }
    }
    /// Memory-only. No event list grows beyond MAX_DIRS, even for a stalled UI.
    pub fn take_changes(&mut self) -> Option<StructureChanges> {
        self.shared.0.lock_or_recover().ready.take()
    }
}
impl Drop for StructureWatch {
    fn drop(&mut self) {
        let mut state = self.shared.0.lock_or_recover();
        state.stopped = true;
        state.wake = None;
        self.shared.1.notify_one();
    }
}
fn signal(shared: &Shared, root: &Path, event: notify::Result<Event>) {
    let mut state = shared.0.lock_or_recover();
    if state.stopped {
        return;
    }
    match event {
        Err(error) => state.error = Some(error.to_string().chars().take(512).collect()),
        Ok(event) => {
            // Files replicas also expose size/mtime; the legacy structure
            // watcher still ignores content and metadata modifications.
            if !event.need_rescan()
                && !matches!(
                    event.kind,
                    EventKind::Create(_)
                        | EventKind::Remove(_)
                        | EventKind::Modify(ModifyKind::Name(_) | ModifyKind::Any)
                        | EventKind::Any
                        | EventKind::Other
                )
                && !(state.entry_metadata
                    && matches!(
                        event.kind,
                        EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Metadata(_))
                    ))
            {
                return;
            }
            if event.need_rescan() || event.paths.is_empty() {
                state.all = true;
            }
            let replaced = matches!(
                event.kind,
                EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
            );
            for path in event.paths {
                if path == root {
                    state.all = true;
                }
                if let Ok(relative) = path.strip_prefix(root)
                    && !state.all
                {
                    state
                        .paths
                        .insert(relative.parent().unwrap_or(Path::new("")).to_path_buf());
                    if replaced {
                        state.replaced.insert(relative.to_path_buf());
                    }
                }
            }
            if state.paths.len() + state.replaced.len() > MAX_DIRS {
                state.all = true;
            }
        }
    }
    if state.all {
        state.paths.clear();
        state.replaced.clear();
    }
    state.pending = true;
    shared.1.notify_one();
}
fn stopped(shared: &Shared) -> bool {
    shared.0.lock_or_recover().stopped
}
fn native_recursive() -> bool {
    matches!(
        RecommendedWatcher::kind(),
        notify::WatcherKind::Fsevent | notify::WatcherKind::ReadDirectoryChangesWatcher
    )
}
// Native recursive backends need one root. Other platforms register only the
// requested expanded directories, never enumerate descendants. Contained aliases
// are registered by canonical target, with the listing policy retaining authority.
fn register_scope(
    service: &WorkspaceService,
    native: &mut RecommendedWatcher,
    watched: &mut BTreeSet<PathBuf>,
    desired: &BTreeSet<PathBuf>,
    shared: &Shared,
    recursive: bool,
) -> Result<BTreeSet<PathBuf>, String> {
    let mut targets = BTreeSet::new();
    let root_only = BTreeSet::from([PathBuf::new()]);
    for relative in if recursive { &root_only } else { desired } {
        if stopped(shared) {
            return Ok(BTreeSet::new());
        }
        if watched.contains(relative) {
            targets.insert(relative.clone());
            continue;
        }
        match service.list_dir(relative) {
            Ok(_) => {}
            Err(super::WorkspaceError::Missing | super::WorkspaceError::Denied)
                if !relative.as_os_str().is_empty() =>
            {
                continue;
            }
            Err(error) => return Err(format!("{error:?}")),
        }
        let target = match service.root().join(relative).canonicalize() {
            Ok(target) => target,
            Err(error)
                if !relative.as_os_str().is_empty()
                    && error.kind() == std::io::ErrorKind::NotFound =>
            {
                continue;
            }
            Err(error) => return Err(error.to_string()),
        };
        let target = target
            .strip_prefix(service.root())
            .map_err(|_| "watch target escaped project")?;
        targets.insert(target.to_path_buf());
    }
    let removed: Vec<_> = watched.difference(&targets).cloned().collect();
    for relative in removed {
        let _ = native.unwatch(&service.root().join(&relative));
        watched.remove(&relative);
    }
    let added: BTreeSet<_> = targets.difference(watched).cloned().collect();
    for relative in &added {
        if stopped(shared) {
            return Ok(BTreeSet::new());
        }
        if let Err(error) = native.watch(
            &service.root().join(relative),
            if recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            },
        ) {
            if !relative.as_os_str().is_empty() && registration_missing(&error) {
                continue;
            }
            return Err(error.to_string());
        }
        // A post-registration read plus a published invalidation closes the
        // listing/registration race, even if the UI's first read already ran.
        match service.list_dir(relative) {
            Ok(_) => {
                watched.insert(relative.clone());
            }
            Err(super::WorkspaceError::Missing | super::WorkspaceError::Denied)
                if !relative.as_os_str().is_empty() =>
            {
                let _ = native.unwatch(&service.root().join(relative));
            }
            Err(error) => return Err(format!("{error:?}")),
        }
    }
    Ok(added)
}
fn registration_missing(error: &notify::Error) -> bool {
    matches!(error.kind, notify::ErrorKind::PathNotFound)
        || matches!(&error.kind, notify::ErrorKind::Io(error) if error.kind() == std::io::ErrorKind::NotFound)
}
fn publish(shared: &Shared, dirs: BTreeSet<PathBuf>, all: bool, failure: Option<String>) {
    let mut state = shared.0.lock_or_recover();
    if state.stopped {
        return;
    }
    let was_ready = state.ready.is_some();
    let ready = state.ready.get_or_insert_with(StructureChanges::default);
    ready.directories.extend(dirs);
    ready.all |= all || ready.directories.len() > MAX_DIRS;
    if ready.all {
        ready.directories.clear();
    }
    ready.failure = failure;
    let wake = (!was_ready).then(|| state.wake.clone()).flatten();
    drop(state);
    if let Some(wake) = wake {
        wake();
    }
}
struct WorkerExit(Shared);
impl Drop for WorkerExit {
    fn drop(&mut self) {
        self.0.0.lock_or_recover().exited = true;
    }
}
fn run(service: WorkspaceService, shared: Shared) {
    let _exit = WorkerExit(shared.clone());
    // At most three recovery registrations; never fall back to periodic tree scans.
    for attempt in 0..=3 {
        if stopped(&shared) {
            return;
        }
        let callback = shared.clone();
        let root = service.root().to_path_buf();
        let mut watched = BTreeSet::new();
        let result = (|| {
            if matches!(
                RecommendedWatcher::kind(),
                notify::WatcherKind::PollWatcher | notify::WatcherKind::NullWatcher
            ) {
                return Err("native file monitoring unsupported".into());
            }
            let mut native =
                notify::recommended_watcher(move |event| signal(&callback, &root, event))
                    .map_err(|error| error.to_string())?;
            let desired = shared.0.lock_or_recover().desired.clone();
            register_scope(
                &service,
                &mut native,
                &mut watched,
                &desired,
                &shared,
                native_recursive(),
            )?;
            // Registration-before-reconciliation closes the initial scan race.
            publish(&shared, BTreeSet::new(), true, None);
            loop {
                let mut state = shared.0.lock_or_recover();
                while !state.pending && !state.scope_pending && !state.stopped {
                    state = shared.1.wait(state).unwrap();
                }
                if state.stopped {
                    return Ok(());
                }
                // Scope changes are admission work, not event bursts. Register
                // promptly so the next listing has a reconciliation barrier.
                let deadline = Instant::now()
                    + if state.scope_pending {
                        Duration::ZERO
                    } else {
                        DEBOUNCE
                    };
                while !state.stopped && Instant::now() < deadline {
                    state = shared
                        .1
                        .wait_timeout(state, deadline.saturating_duration_since(Instant::now()))
                        .unwrap()
                        .0;
                }
                if state.stopped {
                    return Ok(());
                }
                let mut dirs = std::mem::take(&mut state.paths);
                let replaced = std::mem::take(&mut state.replaced);
                let all = std::mem::take(&mut state.all);
                state.pending = false;
                let error = state.error.take();
                let scope_changed = std::mem::take(&mut state.scope_pending);
                let desired = state.desired.clone();
                drop(state);
                if let Some(error) = error {
                    return Err(error);
                }
                if all {
                    // Overflow/rescan is a recovery barrier, not a permanent
                    // watcher failure and must not spend the error retry budget.
                    for path in std::mem::take(&mut watched) {
                        let _ = native.unwatch(&service.root().join(path));
                    }
                } else if !native_recursive() {
                    // A same-name directory may now be a different inode. Revoke
                    // old registrations and invalidate every previously cached descendant.
                    let retired: Vec<_> = watched
                        .iter()
                        .filter(|path| replaced.iter().any(|old| path.starts_with(old)))
                        .cloned()
                        .collect();
                    for path in retired {
                        let _ = native.unwatch(&service.root().join(&path));
                        watched.remove(&path);
                        dirs.insert(path);
                    }
                }
                if all || scope_changed || (!native_recursive() && !dirs.is_empty()) {
                    let added = register_scope(
                        &service,
                        &mut native,
                        &mut watched,
                        &desired,
                        &shared,
                        native_recursive(),
                    )?;
                    dirs.extend(added);
                }
                // Only replaced directory subtrees need descendant refreshes.
                // Atomic file saves must not reread every expanded directory.
                dirs.extend(
                    desired
                        .iter()
                        .filter(|path| replaced.iter().any(|old| path.starts_with(old)))
                        .cloned(),
                );
                publish(&shared, dirs, all, None);
            }
        })();
        match result {
            Ok(()) => return,
            Err(error) => {
                let failure = format!(
                    "File monitoring unavailable: {}{}",
                    error.chars().take(512).collect::<String>(),
                    if attempt < 3 {
                        "; retrying"
                    } else {
                        "; switch workspace to retry"
                    }
                );
                publish(&shared, BTreeSet::new(), true, Some(failure));
                if attempt < 3 {
                    let state = shared.0.lock_or_recover();
                    if state.stopped {
                        return;
                    }
                    let _ = shared
                        .1
                        .wait_timeout(state, Duration::from_millis(250 * (1 << attempt)))
                        .unwrap();
                }
            }
        }
    }
}
#[cfg(test)]
mod tests;
