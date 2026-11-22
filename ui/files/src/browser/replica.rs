//! Projection owner for the push-only directory source. No filesystem IO here.
use octarium_domain::workspace::WorkspaceFileId;

use super::*;
use crate::DirectoryReplica;

type SaveDisclosure =
    Box<dyn Fn(&[WorkspaceFileId], &[WorkspaceFileId]) -> Result<(), String> + Send>;

/// Initial disclosure is presentation state, not directory contents or authority.
pub struct Disclosure {
    pub expanded: Vec<WorkspaceFileId>,
    pub save: SaveDisclosure,
}
impl FileBrowser {
    pub fn subscribe(
        scope: FilesScope,
        root: String,
        open: impl Fn() -> Result<Box<dyn DirectoryReplica>, String> + Send + 'static,
        request: Arc<AtomicU64>,
        preferences: FileTreePreferences,
        disclosure: Disclosure,
        published: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        let (commands, receiver) = mpsc::sync_channel::<FilesIntent>(16);
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let preferences = Arc::new(Mutex::new(preferences));
        let (actor_scope, actor_latest, actor_stop, actor_request, actor_preferences) = (
            scope.clone(),
            latest.clone(),
            stop.clone(),
            request.clone(),
            preferences.clone(),
        );
        let worker = thread::Builder::new()
            .name("octarium-files-projection".into())
            .spawn(move || {
                let mut model = FilesTreeModel::new(
                    actor_scope.workspace.workspace.clone(),
                    root,
                    disclosure.expanded,
                );
                let wake = thread::current();
                let start = || {
                    let mut replica = open()?;
                    let wake = wake.clone();
                    replica.set_wake(Arc::new(move || wake.unpark()));
                    Ok(replica)
                };
                let current = || {
                    !actor_stop.load(Ordering::Acquire)
                        && actor_request.load(Ordering::Acquire) == actor_scope.request
                };
                let (mut replica, mut stream_error) = match start() {
                    Ok(replica) => (Some(replica), None),
                    Err(error) => (None, Some(error)),
                };
                let mut interest = Vec::new();
                let mut intent_error = None;
                let mut ignored_reads = VecDeque::new();
                let _ = model.begin_root_load();
                while current() {
                    model.set_preferences(*actor_preferences.lock_or_recover());
                    while let Ok(intent) = receiver.try_recv() {
                        let refresh_root = matches!(intent.action, FilesAction::Refresh)
                            && intent.key == TreeProjectionKey::Node(FilesTreePath::Root);
                        if replica.is_none() && refresh_root {
                            match start() {
                                Ok(source) => {
                                    replica = Some(source);
                                    stream_error = None;
                                    interest.clear();
                                }
                                Err(error) => stream_error = Some(error),
                            }
                        }
                        if intent.scope != actor_scope {
                            continue;
                        }
                        if refresh_root {
                            intent_error =
                                model.refresh_replica_root().err().map(|e| e.to_string());
                            continue;
                        }
                        let before = model.expanded_paths();
                        intent_error =
                            apply_intent(&mut model, &actor_scope, intent, &mut ignored_reads);
                        let after = model.expanded_paths();
                        if intent_error.is_none() && current() && before != after {
                            intent_error = (disclosure.save)(&before, &after).err();
                        }
                        ignored_reads.clear(); // The pending generations define stream interest.
                    }
                    if let Some(source) = &mut replica {
                        match source.take_updates() {
                            Ok(updates) => {
                                for update in updates {
                                    model.adopt_directory(update);
                                }
                                let next = model.replica_interest();
                                if interest != next {
                                    source.set_interest(next.clone());
                                    interest = next;
                                }
                            }
                            Err(error) => {
                                stream_error = Some(error);
                                replica = None;
                            }
                        }
                    }
                    if current() {
                        *actor_latest.lock_or_recover() = Some(FilesView {
                            scope: Some(actor_scope.clone()),
                            tree: model.projection(),
                            error: combine_errors(intent_error.clone(), &stream_error),
                            loading: replica.as_ref().and_then(|_| model.replica_loading()),
                            preferences: model.preferences(),
                            ..FilesView::default()
                        });
                        published();
                    }
                    thread::park();
                }
                model.teardown();
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            scope,
            commands,
            latest,
            stop,
            request,
            preferences,
            worker: worker.thread().clone(),
        })
    }
}
