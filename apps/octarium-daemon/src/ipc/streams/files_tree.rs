//! The daemon owns both enumeration and the native change feed. This worker
//! sends directory baselines and patches, never a hint requiring a second client read.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use octarium_api::WorkspaceKey;
use octarium_protocol::{FrameKind, OperationRequest};
use octarium_store::files::{WorkspaceError, WorkspaceService};
use octarium_sync::PoisonExt;
use octarium_wire::{
    error::{WireBackendError, WireErrorCode},
    files::{
        MAX_FILE_WATCH_DIRECTORIES, MAX_FILES_DELTA_BASE_BYTES, WireDirectoryChange,
        WireDirectoryInterest, WireFileDirectoryUpdate, WireFileFailure, WireFileNode,
        WireFilesTreeAction, WireFilesTreeRequest, file_delta_weight,
    },
    ids::WirePath,
    lifecycle::{WireResync, WireSubscriptionEvent, WireSubscriptionEventBody},
};

use super::StreamRegistry;
use crate::{
    backend::state::DaemonState,
    ipc::control::writer::{CloseReason, PreparedPayload, Writer},
};

type Interest = BTreeMap<PathBuf, WireDirectoryInterest>;
const QUEUE_WAIT: Duration = Duration::from_millis(20);

#[derive(Clone)]
pub(super) struct InterestMailbox {
    scope: Arc<Scope>,
    pending: Arc<Mutex<Option<Interest>>>,
    worker: Arc<Mutex<Option<thread::Thread>>>,
}

struct Scope {
    origin: u64,
    workspace: WorkspaceKey,
    generation: u64,
}

impl Scope {
    fn with_current<T>(
        &self,
        state: &DaemonState,
        action: impl FnOnce() -> T,
    ) -> Result<T, WireBackendError> {
        state
            .files
            .with_current_scope(self.origin, &self.workspace, self.generation, action)
            .ok_or_else(|| WireBackendError::new(WireErrorCode::NotOpen, "Files scope has ended"))
    }
}

impl InterestMailbox {
    fn new(scope: Scope) -> Self {
        Self {
            scope: Arc::new(scope),
            pending: Arc::default(),
            worker: Arc::default(),
        }
    }

    pub(super) fn wake(&self) {
        if let Some(worker) = self.worker.lock_or_recover().as_ref() {
            worker.unpark();
        }
    }
    fn replace(&self, interest: Interest) {
        *self.pending.lock_or_recover() = Some(interest);
        self.wake();
    }
}

pub(super) fn route(
    state: &Arc<DaemonState>,
    origin: u64,
    request: OperationRequest,
    writer: &Writer,
    streams: &StreamRegistry,
) {
    let id = request.id;
    if id.backend != state.info().backend_id || id.epoch != state.info().epoch {
        return writer.send_failed(
            id,
            WireBackendError::new(
                WireErrorCode::StaleEpoch,
                "Files stream names a different daemon",
            ),
        );
    }
    let payload: WireFilesTreeRequest = match serde_json::from_value(request.arguments) {
        Ok(payload) => payload,
        Err(e) => {
            return writer.send_failed(
                id,
                WireBackendError::invalid(format!("invalid Files stream request: {e}")),
            );
        }
    };
    if payload.subscription == 0 || !octarium_wire::schema_is_supported(payload.schema) {
        return writer.send_failed(
            id,
            WireBackendError::invalid("invalid Files stream identity or schema"),
        );
    }
    let subscription = payload.subscription;
    match payload.action {
        WireFilesTreeAction::SetInterest { directories } => {
            let result = parse_interest(directories).and_then(|interest| {
                streams
                    .with_files_mailbox(subscription, |mailbox| {
                        mailbox
                            .scope
                            .with_current(state, || mailbox.replace(interest))
                    })
                    .ok_or_else(|| {
                        WireBackendError::new(WireErrorCode::NotOpen, "Files stream is closed")
                    })?
            });
            match result {
                Ok(()) => {
                    writer.deliver_completed(id, subscription);
                }
                Err(error) => writer.send_failed(id, error),
            }
        }
        WireFilesTreeAction::Open {
            workspace,
            entry_deltas,
        } => {
            let workspace = match workspace.to_api() {
                Ok(workspace) => workspace,
                Err(error) => return writer.send_failed(id, error),
            };
            let generation = match state.handle(origin, &workspace) {
                Ok(_) => state.files.scope_generation(origin, &workspace),
                Err(error) => return writer.send_failed(id, error),
            };
            let Some(generation) = generation else {
                return writer.send_failed(
                    id,
                    WireBackendError::new(WireErrorCode::NotOpen, "Files scope has ended"),
                );
            };
            let mailbox = InterestMailbox::new(Scope {
                origin,
                workspace,
                generation,
            });
            let stop = Arc::new(AtomicBool::new(false));
            if streams
                .reserve_files(subscription, stop.clone(), mailbox.clone())
                .is_err()
            {
                return writer.send_failed(
                    id,
                    WireBackendError::new(
                        WireErrorCode::Backpressure,
                        "Files subscription slot unavailable",
                    ),
                );
            }
            let worker = Producer {
                state: state.clone(),
                subscription,
                entry_deltas,
                mailbox,
                writer: writer.clone(),
                stop: stop.clone(),
            };
            let slots = streams.clone();
            if let Err(error) = thread::Builder::new()
                .name("daemon-files-replica".into())
                .spawn(move || {
                    worker.run(&slots);
                    slots.remove_if_same(subscription, &stop);
                })
            {
                streams.remove(subscription);
                return writer.send_failed(
                    id,
                    WireBackendError::new(WireErrorCode::WorkerFailed, error.to_string()),
                );
            }
            writer.deliver_completed(id, subscription);
        }
    }
}

fn parse_interest(directories: Vec<WireDirectoryInterest>) -> Result<Interest, WireBackendError> {
    if directories.len() > MAX_FILE_WATCH_DIRECTORIES {
        return Err(WireBackendError::invalid(
            "Files subscription has too many directories",
        ));
    }
    let mut result = BTreeMap::new();
    for directory in directories {
        let path = directory
            .path
            .as_ref()
            .map(WirePath::to_path_buf)
            .unwrap_or_default();
        if directory.token == 0
            || (directory.path.is_some()
                && (path.as_os_str().is_empty()
                    || !path
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_)))))
            || result.insert(path, directory).is_some()
        {
            return Err(WireBackendError::invalid(
                "Files interest must identify distinct workspace-relative directories",
            ));
        }
    }
    Ok(result)
}

struct Producer {
    state: Arc<DaemonState>,
    subscription: u64,
    entry_deltas: bool,
    mailbox: InterestMailbox,
    writer: Writer,
    stop: Arc<AtomicBool>,
}
impl Producer {
    fn current(&self) -> bool {
        !self.stop.load(Ordering::Acquire)
            && !self.writer.is_closed()
            && self.mailbox.scope.with_current(&self.state, || ()).is_ok()
    }

    fn with_subscription<T>(
        &self,
        streams: &StreamRegistry,
        action: impl FnOnce() -> T,
    ) -> Result<T, WireBackendError> {
        streams
            .with_matching(self.subscription, &self.stop, action)
            .ok_or_else(|| WireBackendError::new(WireErrorCode::NotOpen, "Files stream is closed"))
    }

    fn enqueue(
        &self,
        streams: &StreamRegistry,
        mut frame: Vec<u8>,
        terminal: bool,
    ) -> Result<(), WireBackendError> {
        let deadline = Instant::now() + QUEUE_WAIT;
        loop {
            // Keep the subscription slot current even for a terminal barrier.
            // Event fragments additionally require the original workspace scope.
            frame = match self.with_subscription(streams, || {
                let queue = || self.writer.try_enqueue_guarded_or_return(frame);
                if terminal {
                    Ok(queue())
                } else {
                    self.mailbox.scope.with_current(&self.state, queue)
                }
            })?? {
                Ok(()) => return Ok(()),
                Err(unsent) => unsent,
            };
            if self.writer.is_closed() || Instant::now() >= deadline {
                return Err(WireBackendError::new(
                    WireErrorCode::Backpressure,
                    "Files frame could not be queued",
                ));
            }
            // Wait off-lock; recheck both guards before retrying this fragment.
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn run(self, streams: &StreamRegistry) {
        let mut revision = 0;
        if let Err(reason) = self.produce(streams, &mut revision) {
            // Discard any partial transfer without requiring a live workspace
            // scope or targeting a replacement subscription's ID.
            let prepared = self.writer.prepare_payload(
                FrameKind::Resync,
                WireResync {
                    subscription: self.subscription,
                    revision,
                    reason,
                },
            );
            let lost = match prepared {
                Ok(PreparedPayload::Frame(frame)) => self
                    .enqueue(streams, frame, true)
                    .is_err_and(|error| error.code == WireErrorCode::Backpressure),
                _ => self.with_subscription(streams, || ()).is_ok(),
            };
            if lost {
                self.writer.close(CloseReason::SubscriptionLoss);
            }
        }
    }

    fn produce(&self, streams: &StreamRegistry, revision: &mut u64) -> Result<(), String> {
        *self.mailbox.worker.lock_or_recover() = Some(thread::current());
        let scope = &self.mailbox.scope;
        let workspace = &scope.workspace;
        // Only archive/removal admission and scope registration share a guard.
        // The producer releases it before any filesystem or writer work.
        let _hold = {
            let _admission = self
                .state
                .workspace_operation()
                .map_err(|error| error.detail)?;
            self.state
                .files
                .hold_tree(scope.origin, workspace, scope.generation)
                .ok_or("Files workspace subscription ended")?
        };
        if !self.current() {
            return Err("Files workspace subscription ended".into());
        }
        let root = self
            .state
            .file_workspace_root(workspace)
            .map_err(|e| e.detail)?;
        let service = WorkspaceService::for_workspace(root, workspace.workspace.clone())
            .map_err(|e| e.to_string())?;
        let mut watch = self
            .state
            .files
            .watches
            .subscribe(service.clone(), self.entry_deltas)?;
        let worker = thread::current();
        watch.set_wake(Arc::new(move || worker.unpark()));
        let mut interest = Interest::new();
        let mut sent = BTreeMap::<PathBuf, SentDirectory>::new();
        let mut dirty = BTreeSet::new();
        while self.current() {
            let next = self.mailbox.pending.lock_or_recover().take();
            if let Some(next) = next {
                dirty.retain(|path| next.contains_key(path));
                sent.retain(|path, _| next.get(path) == interest.get(path));
                dirty.extend(
                    next.keys()
                        .filter(|path| next.get(*path) != interest.get(*path))
                        .cloned(),
                );
                watch.set_directories(next.keys().cloned().collect());
                interest = next;
            }
            if let Some(change) = watch.take_changes() {
                if let Some(error) = change.failure() {
                    return Err(error.to_owned());
                }
                dirty.extend(
                    interest
                        .keys()
                        .filter(|path| {
                            change.is_full()
                                || change
                                    .directories()
                                    .any(|changed| changed == path.as_path())
                        })
                        .cloned(),
                );
                // Lexical directory aliases can be invalidated by canonical events.
                if !change.is_full() {
                    dirty.extend(
                        interest
                            .keys()
                            .filter(|path| {
                                !path.as_os_str().is_empty()
                                    && service.root().join(path).canonicalize().is_ok_and(
                                        |canonical| {
                                            canonical != service.root().join(path)
                                                && change.directories().any(|changed| {
                                                    canonical == service.root().join(changed)
                                                })
                                        },
                                    )
                            })
                            .cloned(),
                    );
                }
            }
            if let Some(path) = dirty.pop_first() {
                let Ok(admission) = self.state.workspace_operation() else {
                    // Registry transitions briefly fence all listings. A scope
                    // that survived (including a same-root neighbor) can resume.
                    dirty.insert(path);
                    thread::park_timeout(Duration::from_millis(25));
                    continue;
                };
                if !self.current() {
                    break;
                }
                let entries = listing(&service, &path);
                drop(admission);
                if !self.current() {
                    break;
                }
                let fingerprint = fingerprint(&entries)?;
                let previous = sent.get(&path);
                if previous.is_some_and(|old| old.fingerprint == fingerprint) {
                    continue;
                }
                let directory = interest[&path].clone();
                let mut baseline = None;
                let event = if self.entry_deltas {
                    let retained: usize = sent
                        .iter()
                        .filter(|(key, _)| *key != &path)
                        .filter_map(|(_, old)| old.baseline.as_ref().map(|base| base.weight))
                        .sum();
                    baseline = entries.as_ref().ok().and_then(|nodes| {
                        Baseline::new(nodes, MAX_FILES_DELTA_BASE_BYTES.saturating_sub(retained))
                    });
                    let change = match (previous.and_then(|old| old.baseline.as_ref()), &baseline) {
                        (Some(old), Some(next)) => next.diff_from(old),
                        _ => WireDirectoryChange::Snapshot {
                            entries,
                            delta_base: baseline.is_some(),
                        },
                    };
                    WireSubscriptionEventBody::FileDirectoryPatched { directory, change }
                } else {
                    WireSubscriptionEventBody::FileDirectoryChanged {
                        update: WireFileDirectoryUpdate { directory, entries },
                    }
                };
                let next_revision = revision.checked_add(1).ok_or("Files revision exhausted")?;
                self.writer
                    .send_guarded_event(
                        WireSubscriptionEvent {
                            subscription: self.subscription,
                            revision: next_revision,
                            event,
                        },
                        |frame| self.enqueue(streams, frame, false),
                    )
                    .map_err(|error| error.detail)?;
                *revision = next_revision;
                sent.insert(
                    path,
                    SentDirectory {
                        fingerprint,
                        baseline,
                    },
                );
            } else {
                // Only recheck lease lifetime; no filesystem reads or network
                // requests occur while the subscription is idle.
                thread::park_timeout(Duration::from_secs(1));
            }
        }
        Err("Files workspace subscription ended".into())
    }
}

struct SentDirectory {
    fingerprint: u64,
    baseline: Option<Baseline>,
}

struct Baseline {
    nodes: BTreeMap<String, WireFileNode>,
    weight: usize,
}

impl Baseline {
    fn new(nodes: &[WireFileNode], budget: usize) -> Option<Self> {
        let weight = nodes.iter().map(file_delta_weight).sum();
        if weight > budget {
            return None;
        }
        Some(Self {
            nodes: nodes
                .iter()
                .map(|node| (node.path.as_str().to_owned(), node.clone()))
                .collect(),
            weight,
        })
    }

    fn diff_from(&self, old: &Self) -> WireDirectoryChange {
        let upserts = self
            .nodes
            .iter()
            .filter(|(key, node)| old.nodes.get(*key) != Some(*node))
            .map(|(_, node)| node.clone())
            .collect();
        let removes = old
            .nodes
            .iter()
            .filter(|(key, _)| !self.nodes.contains_key(*key))
            .map(|(_, node)| node.path.clone())
            .collect();
        WireDirectoryChange::Delta { upserts, removes }
    }
}

fn fingerprint(entries: &Result<Vec<WireFileNode>, WireFileFailure>) -> Result<u64, String> {
    use std::hash::Hasher;
    struct Sink(std::collections::hash_map::DefaultHasher);
    impl std::io::Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.write(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut sink = Sink(Default::default());
    serde_json::to_writer(&mut sink, entries).map_err(|e| e.to_string())?;
    Ok(sink.0.finish())
}

fn listing(service: &WorkspaceService, path: &Path) -> Result<Vec<WireFileNode>, WireFileFailure> {
    service
        .list_dir(path)
        .map_err(|error| match error {
            WorkspaceError::Denied => WireFileFailure::Denied,
            WorkspaceError::Missing => WireFileFailure::Missing,
            WorkspaceError::Unreadable(detail) => WireFileFailure::ReadFailed { detail },
        })
        .and_then(|nodes| {
            nodes
                .into_iter()
                .filter_map(|node| {
                    node.relative_path.to_str()?;
                    Some(
                        WirePath::from_path(&node.relative_path)
                            .map(|path| WireFileNode {
                                name: node.name,
                                path,
                                is_directory: node.is_directory,
                                is_symlink: node.is_symlink,
                                size: node.size,
                                modified: node.modified,
                            })
                            .map_err(|error| WireFileFailure::ReadFailed {
                                detail: error.detail,
                            }),
                    )
                })
                .collect()
        })
}
