//! Shared invalidation and single-flight status reads for an exact workspace root.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use octarium_api::{BackendId, WorkspaceKey, git::GitRepository, observe::resources::GitOverview};
use octarium_git::{GitCancellation, GitController, GitOptions};
use octarium_sync::PoisonExt;
use octarium_wire::error::{WireBackendError, WireErrorCode};
use tokio::sync::watch;

const MAX_SOURCES: usize = 64;
const MAX_OBSERVERS: usize = 256;
const MIN_REFRESH_INTERVAL: Duration = Duration::from_millis(100);

type Identity = (u64, u64);
#[derive(PartialEq, Eq, Hash)]
struct Key(BackendId, PathBuf, Identity);

#[derive(Default)]
pub(crate) struct Pool {
    sources: Mutex<HashMap<Key, Weak<Source>>>,
    holds: Mutex<HashMap<WorkspaceKey, usize>>,
}

pub(crate) struct Hold<'a> {
    pool: &'a Pool,
    workspace: WorkspaceKey,
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        let mut holds = self.pool.holds.lock_or_recover();
        let count = holds.get_mut(&self.workspace).expect("registered Git hold");
        *count -= 1;
        if *count == 0 {
            holds.remove(&self.workspace);
        }
    }
}

impl Pool {
    pub(crate) fn hold(&self, workspace: &WorkspaceKey) -> Result<Hold<'_>, WireBackendError> {
        let mut holds = self.holds.lock_or_recover();
        if holds.values().sum::<usize>() >= MAX_OBSERVERS {
            return Err(WireBackendError::new(
                WireErrorCode::Backpressure,
                "Git observer limit reached",
            ));
        }
        *holds.entry(workspace.clone()).or_default() += 1;
        Ok(Hold {
            pool: self,
            workspace: workspace.clone(),
        })
    }

    pub(crate) fn has_holds(&self, workspace: &WorkspaceKey) -> bool {
        self.holds.lock_or_recover().contains_key(workspace)
    }

    pub(crate) fn subscribe(
        &self,
        workspace: &WorkspaceKey,
        root: &Path,
    ) -> Result<Arc<Source>, WireBackendError> {
        let root = root
            .canonicalize()
            .map_err(|_| unavailable("Git workspace root is unavailable"))?;
        let identity = directory_identity(&root)?;
        let key = Key(workspace.backend.clone(), root.clone(), identity);
        let mut sources = self.sources.lock_or_recover();
        sources.retain(|_, source| source.strong_count() != 0);
        if let Some(source) = sources.get(&key).and_then(Weak::upgrade) {
            return Ok(source);
        }
        if sources.len() >= MAX_SOURCES {
            return Err(WireBackendError::new(
                WireErrorCode::Backpressure,
                "Git observation limit reached",
            ));
        }
        let source = Arc::new(Source {
            workspace: workspace.clone(),
            root,
            identity,
            watch: Mutex::new(None),
            changed: watch::Sender::new(()),
        });
        sources.insert(key, Arc::downgrade(&source));
        Ok(source)
    }
}

pub(crate) struct Source {
    // The controller scopes status by this canonical root. Its workspace key
    // never leaves the producer; each observer supplies its own wire identity.
    workspace: WorkspaceKey,
    root: PathBuf,
    identity: Identity,
    watch: Mutex<Option<Result<Active, WireBackendError>>>,
    changed: watch::Sender<()>,
}

struct Signals {
    dirty: AtomicBool,
    failed: AtomicBool,
}

struct Active {
    _watcher: RecommendedWatcher,
    signals: Arc<Signals>,
    controller: GitController,
    latest: Option<Arc<GitOverview>>,
    next_refresh: Instant,
}

impl Source {
    pub(crate) fn changes(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    #[cfg(test)]
    fn sample(&self) -> Result<Option<Arc<GitOverview>>, WireBackendError> {
        self.sample_with_deadline().map(|(value, _)| value)
    }

    pub(crate) fn sample_with_deadline(
        &self,
    ) -> Result<(Option<Arc<GitOverview>>, Option<Instant>), WireBackendError> {
        // No I/O under the pool lock. A busy source has exactly one producer
        // doing work; the other subscribers just keep their current replica.
        let Ok(mut state) = self.watch.try_lock() else {
            return Ok((None, Some(Instant::now() + MIN_REFRESH_INTERVAL)));
        };
        let active = state.get_or_insert_with(|| self.start());
        let result = match active {
            Ok(active) => self.refresh(active).map(|value| {
                let deadline = active
                    .signals
                    .dirty
                    .load(Ordering::Acquire)
                    .then_some(active.next_refresh);
                (value, deadline)
            }),
            Err(error) => return Err(error.clone()),
        };
        if let Err(error) = &result {
            // Retire the failed source for every subscriber. Don't leave the
            // preceding overview live on the other side of a failed read.
            *active = Err(error.clone());
            self.changed.send_modify(|()| {});
        }
        result
    }

    fn refresh(&self, state: &mut Active) -> Result<Option<Arc<GitOverview>>, WireBackendError> {
        if state.signals.failed.load(Ordering::Acquire) {
            return Err(unavailable("Git native observation failed"));
        }
        if Instant::now() >= state.next_refresh && state.signals.dirty.swap(false, Ordering::AcqRel)
        {
            if directory_identity(&self.root)? != self.identity {
                return Err(unavailable("Git workspace root changed"));
            }
            let status = state
                .controller
                .status(&GitCancellation::default())
                .map_err(|error| WireBackendError::from(&error))?;
            if state.signals.failed.load(Ordering::Acquire) {
                return Err(unavailable("Git native observation failed"));
            }
            let next = GitOverview {
                repository: status.repository,
                status: status.value,
            };
            if state.latest.as_deref() != Some(&next) {
                state.latest = Some(Arc::new(next));
                self.changed.send_modify(|()| {});
            }
            state.next_refresh = Instant::now() + MIN_REFRESH_INTERVAL;
        }
        Ok(state.latest.clone())
    }

    fn start(&self) -> Result<Active, WireBackendError> {
        if directory_identity(&self.root)? != self.identity {
            return Err(unavailable("Git workspace root changed"));
        }
        let controller = GitController::open(
            self.workspace.clone(),
            &self.root,
            GitOptions {
                timeout: Duration::from_secs(4),
                ..GitOptions::default()
            },
            &GitCancellation::default(),
        )
        .map_err(|error| WireBackendError::from(&error))?;
        let repository = controller.repository().clone();
        let watched = [
            &repository.worktree_root,
            &repository.git_directory,
            &repository.common_directory,
        ];
        let identities = watched.map(|path| directory_identity(path));
        let signals = Arc::new(Signals {
            dirty: AtomicBool::new(true),
            failed: AtomicBool::new(false),
        });
        let notify = signals.clone();
        let changed = self.changed.clone();
        let binding = repository.clone();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| match event {
                Ok(event)
                    if !matches!(event.kind, EventKind::Access(_))
                        && (event.paths.is_empty()
                            || event.paths.iter().any(|path| relevant(&binding, path))) =>
                {
                    if !notify.dirty.swap(true, Ordering::AcqRel) {
                        changed.send_modify(|()| {});
                    }
                }
                Ok(_) => {}
                Err(_) => {
                    notify.failed.store(true, Ordering::Release);
                    changed.send_modify(|()| {});
                }
            })
            .map_err(|_| unavailable("Git native observation could not start"))?;
        for (index, path) in watched.iter().enumerate() {
            // Recursive parents already cover nested gitdirs. External gitdirs
            // and external common directories still get native registrations.
            if watched.iter().enumerate().any(|(other, parent)| {
                index != other && path.starts_with(parent) && (*path != *parent || other < index)
            }) {
                continue;
            }
            watcher
                .watch(path, RecursiveMode::Recursive)
                .map_err(|_| unavailable("Git native observation could not register the source"))?;
        }
        for (path, before) in watched.into_iter().zip(identities) {
            if directory_identity(path)? != before? {
                return Err(unavailable(
                    "Git repository changed while installing observation",
                ));
            }
        }
        Ok(Active {
            _watcher: watcher,
            signals,
            controller,
            latest: None,
            next_refresh: Instant::now(),
        })
    }
}

fn relevant(repo: &GitRepository, path: &Path) -> bool {
    if let Ok(relative) = path.strip_prefix(&repo.git_directory) {
        // Locks and object writes don't commit a status change. The resulting
        // ref/index/worktree changes are delivered separately by the watcher.
        return !["objects", "logs", "worktrees"]
            .iter()
            .any(|dir| relative.starts_with(dir));
    }
    if let Ok(relative) = path.strip_prefix(&repo.common_directory) {
        return !["objects", "logs", "worktrees"]
            .iter()
            .any(|dir| relative.starts_with(dir));
    }
    // Status is filtered after Git computes it. Changes outside the workspace
    // can affect a cross-boundary rename or an ancestor ignore rule.
    path.starts_with(&repo.worktree_root) || repo.worktree_root.starts_with(path)
}

fn directory_identity(path: &Path) -> Result<Identity, WireBackendError> {
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|_| unavailable("Git observation directory is unavailable"))?;
    if !metadata.is_dir() {
        return Err(unavailable("Git observation path is not a directory"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((metadata.dev(), metadata.ino()))
    }
    #[cfg(not(unix))]
    Err(unavailable(
        "Git observation lacks directory identity on this platform",
    ))
}

fn unavailable(detail: &str) -> WireBackendError {
    WireBackendError::new(WireErrorCode::Unsupported, detail)
}

#[cfg(all(test, unix))]
mod tests;
