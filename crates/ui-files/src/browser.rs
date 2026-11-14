//! Read-only directory actor. The connection worker never waits for file IO.
//!
//! The actor lists through the injected [`WorkspaceService`] and invalidates
//! through its [`DirectoryWatch`]; the client adapts its acquired workspace
//! lane to both. A structure watch is not an editor content subscription.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
};

use octarium_api::WorkspaceKey;
use octarium_sync::PoisonExt;

use crate::{
    DirectoryWatch, FilesTreeModel, FilesTreePath, TreeLoadRequest, TreeProjectionItem,
    TreeProjectionKey, TreeProjectionModel, WorkspaceError, WorkspaceNode, WorkspaceService,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FilesScope {
    pub workspace: WorkspaceKey,
    pub request: u64,
    pub incarnation: u64,
}
#[derive(Clone, Default, PartialEq, Eq)]
pub struct FilesView {
    pub scope: Option<FilesScope>,
    pub tree: Option<TreeProjectionItem>,
    pub error: Option<String>,
    pub loading: Option<FilesTreePath>,
}
#[derive(Clone)]
pub enum FilesAction {
    Expand,
    Collapse,
    Refresh,
}
#[derive(Clone)]
pub struct FilesIntent {
    pub scope: FilesScope,
    pub key: TreeProjectionKey,
    pub action: FilesAction,
}

pub struct FileBrowser {
    scope: FilesScope,
    commands: SyncSender<FilesIntent>,
    latest: Arc<Mutex<Option<FilesView>>>,
    stop: Arc<AtomicBool>,
    request: Arc<AtomicU64>,
    worker: thread::Thread,
}
impl FileBrowser {
    /// Start the actor for one observation. The service must belong to the
    /// scope's workspace; its watch, if any, is admitted here, before the actor
    /// runs, and owned by the actor from then on.
    pub fn start(
        scope: FilesScope,
        root: String,
        service: WorkspaceService,
        request: Arc<AtomicU64>,
    ) -> Result<Self, String> {
        if service.workspace_id().map_err(|error| error.to_string())? != scope.workspace.workspace {
            return Err("Files handle belongs to another workspace".into());
        }
        let watch = service.watch();
        Self::spawn_with_watch(
            scope,
            root,
            request,
            move |path| service.list_dir(path.as_relative_path()),
            watch,
        )
    }
    #[cfg(test)]
    pub(crate) fn spawn(
        scope: FilesScope,
        root: String,
        request: Arc<AtomicU64>,
        list: impl Fn(&FilesTreePath) -> Result<Vec<WorkspaceNode>, WorkspaceError> + Send + 'static,
    ) -> Result<Self, String> {
        Self::spawn_with_watch(scope, root, request, list, Ok(None))
    }
    fn spawn_with_watch(
        scope: FilesScope,
        root: String,
        request: Arc<AtomicU64>,
        list: impl Fn(&FilesTreePath) -> Result<Vec<WorkspaceNode>, WorkspaceError> + Send + 'static,
        watch: Result<Option<Box<dyn DirectoryWatch>>, String>,
    ) -> Result<Self, String> {
        let (commands, receiver) = mpsc::sync_channel(16);
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let actor_scope = scope.clone();
        let actor_latest = latest.clone();
        let actor_stop = stop.clone();
        let actor_request = request.clone();
        let worker = thread::Builder::new()
            .name("octarium-nsh-files".into())
            .spawn(move || {
                let (mut watch, mut watch_error) = match watch {
                    Ok(watch) => (watch, None),
                    Err(error) => (None, Some(error)),
                };
                if let Some(watch) = watch.as_mut() {
                    let worker = thread::current();
                    // One unpark token coalesces wakes, including already-ready
                    // mail. No UI polling or unbounded watch-event queue.
                    watch.set_wake(Arc::new(move || worker.unpark()));
                }
                let mut model =
                    FilesTreeModel::new(actor_scope.workspace.workspace.clone(), root, []);
                let mut pending =
                    VecDeque::from([model.begin_root_load().expect("new active tree")]);
                let current = || {
                    !actor_stop.load(Ordering::Acquire)
                        && actor_request.load(Ordering::Acquire) == actor_scope.request
                };
                let publish_state =
                    |model: &FilesTreeModel, error, loading, watch_error: &Option<String>| {
                        if current() {
                            *actor_latest.lock_or_recover() = Some(FilesView {
                                scope: Some(actor_scope.clone()),
                                tree: model.projection(),
                                error: combine_errors(error, watch_error),
                                loading,
                            });
                        }
                    };
                let mut intent_error = None;
                publish_state(&model, None, None, &watch_error);
                while current() {
                    // Apply queued disclosure and original watch invalidations
                    // before starting a read and again before adopting it.
                    while let Ok(intent) = receiver.try_recv() {
                        intent_error = apply_intent(
                            &mut model,
                            &actor_scope,
                            intent,
                            &mut pending,
                            &|model, error| publish_state(model, error, None, &watch_error),
                        );
                    }
                    invalidate_watch(&mut model, &mut watch, &mut pending, &mut watch_error);
                    if let Some(load) = pending.pop_front() {
                        if !model.request_is_current(&load) {
                            continue;
                        }
                        if !current() {
                            break;
                        }
                        publish_state(
                            &model,
                            intent_error.clone(),
                            Some(load.path.clone()),
                            &watch_error,
                        );
                        let result = list(&load.path);
                        if !current() {
                            break;
                        }
                        while let Ok(intent) = receiver.try_recv() {
                            intent_error = apply_intent(
                                &mut model,
                                &actor_scope,
                                intent,
                                &mut pending,
                                &|model, error| publish_state(model, error, None, &watch_error),
                            );
                        }
                        invalidate_watch(&mut model, &mut watch, &mut pending, &mut watch_error);
                        match result {
                            Ok(nodes) => match model.apply_loaded(&load, nodes) {
                                Ok(followups) => enqueue(&mut pending, followups),
                                Err(error) => {
                                    model.apply_error(
                                        &load,
                                        WorkspaceError::Unreadable(error.to_string()),
                                    );
                                }
                            },
                            Err(error) => {
                                model.apply_error(&load, error);
                            }
                        }
                        if let Some(watch) = watch.as_mut() {
                            watch.set_directories(model.watch_directories());
                        }
                        publish_state(&model, intent_error.clone(), None, &watch_error);
                    } else {
                        publish_state(&model, intent_error.clone(), None, &watch_error);
                        // submit, watch publication and Drop unpark this actor.
                        // A wake racing this call is retained by std::thread.
                        thread::park();
                    }
                }
                model.teardown();
            })
            .map_err(|e| e.to_string())?;
        let worker = worker.thread().clone();
        Ok(Self {
            scope,
            commands,
            latest,
            stop,
            request,
            worker,
        })
    }
    /// The exact workspace observation this browser serves.
    pub fn scope(&self) -> FilesScope {
        self.scope.clone()
    }

    pub fn submit(&self, intent: FilesIntent) -> Result<(), String> {
        if self.stop.load(Ordering::Acquire)
            || self.request.load(Ordering::Acquire) != self.scope.request
            || intent.scope != self.scope
        {
            return Err("Files observation changed; use the current browser".into());
        }
        self.commands
            .try_send(intent)
            .map_err(|e| format!("Files command not admitted; try again: {e}"))?;
        self.worker.unpark();
        Ok(())
    }
    /// A non-consuming snapshot for the UI publisher: the browser keeps its own
    /// `take` semantics (a projection survives until someone consumes it).
    pub fn latest(&self) -> Option<FilesView> {
        if self.request.load(Ordering::Acquire) != self.scope.request {
            return None;
        }
        self.latest.lock().ok()?.clone()
    }

    pub fn take(&self) -> Option<FilesView> {
        if self.request.load(Ordering::Acquire) != self.scope.request {
            return None;
        }
        self.latest.try_lock().ok()?.take()
    }
}
impl Drop for FileBrowser {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.unpark();
    }
}
fn combine_errors(error: Option<String>, watch_error: &Option<String>) -> Option<String> {
    match (error, watch_error) {
        (Some(error), Some(watch_error)) => Some(format!("{watch_error}\n{error}")),
        (Some(error), None) => Some(error),
        (None, watch_error) => watch_error.clone(),
    }
}
fn invalidate_watch(
    model: &mut FilesTreeModel,
    watch: &mut Option<Box<dyn DirectoryWatch>>,
    pending: &mut VecDeque<TreeLoadRequest>,
    error: &mut Option<String>,
) {
    let Some(watch) = watch.as_mut() else {
        return;
    };
    if let Some(changes) = watch.poll() {
        if let Some(failure) = changes.failure {
            // Keep the original failure across reads/manual refresh. An
            // unchanged directory result is not proof that watching recovered.
            *error = Some(failure);
        }
        enqueue(pending, model.invalidate(&changes.directories, changes.all));
    }
    watch.set_directories(model.watch_directories());
}
fn enqueue(pending: &mut VecDeque<TreeLoadRequest>, loads: Vec<TreeLoadRequest>) {
    for load in loads {
        pending.retain(|previous| previous.path != load.path);
        pending.push_back(load);
    }
}
fn apply_intent(
    model: &mut FilesTreeModel,
    scope: &FilesScope,
    intent: FilesIntent,
    pending: &mut VecDeque<TreeLoadRequest>,
    publish: &impl Fn(&FilesTreeModel, Option<String>),
) -> Option<String> {
    if &intent.scope != scope {
        return None;
    }
    let TreeProjectionKey::Node(path) = intent.key else {
        let error = "Not a directory control".to_owned();
        publish(model, Some(error.clone()));
        return Some(error);
    };
    if matches!(intent.action, FilesAction::Refresh)
        && path == FilesTreePath::Root
        && !model.node(&path).is_some_and(|node| node.expanded)
    {
        let error = "Expand the root directory before refreshing".to_owned();
        publish(model, Some(error.clone()));
        return Some(error);
    }
    let result = match intent.action {
        FilesAction::Expand => model.expand(&path),
        FilesAction::Collapse => model.collapse(&path).map(|()| Vec::new()),
        FilesAction::Refresh => if path == FilesTreePath::Root {
            model.begin_root_load()
        } else {
            model.refresh(&path)
        }
        .map(|load| vec![load]),
    };
    match result {
        Ok(loads) => {
            enqueue(pending, loads);
            publish(model, None);
            None
        }
        Err(error) => {
            let error = error.to_string();
            publish(model, Some(error.clone()));
            Some(error)
        }
    }
}

#[cfg(test)]
mod tests;
