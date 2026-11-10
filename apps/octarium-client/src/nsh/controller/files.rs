//! Read-only directory actor. The connection worker never waits for file IO.

#![allow(dead_code, reason = "consumed when the rebuilt UI layers are wired")]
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
use octarium_ui_files::{
    FilesTreeModel, FilesTreePath, TreeLoadRequest, TreeProjectionItem, TreeProjectionKey,
    TreeProjectionModel, WorkspaceError, WorkspaceNode,
};
use octarium_wire::{WireFileFailure, WireFileOperation, WireFileValue, WirePath};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FilesScope {
    pub(crate) workspace: WorkspaceKey,
    pub(crate) request: u64,
    pub(crate) incarnation: u64,
}
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct FilesView {
    pub(crate) scope: Option<FilesScope>,
    pub(crate) tree: Option<TreeProjectionItem>,
    pub(crate) error: Option<String>,
    pub(crate) loading: Option<FilesTreePath>,
}
#[derive(Clone)]
pub(crate) enum FilesAction {
    Expand,
    Collapse,
    Refresh,
}
#[derive(Clone)]
pub(crate) struct FilesIntent {
    pub(crate) scope: FilesScope,
    pub(crate) key: TreeProjectionKey,
    pub(crate) action: FilesAction,
}

pub(crate) struct FileBrowser {
    scope: FilesScope,
    commands: SyncSender<FilesIntent>,
    latest: Arc<Mutex<Option<FilesView>>>,
    stop: Arc<AtomicBool>,
    request: Arc<AtomicU64>,
}
impl FileBrowser {
    pub(crate) fn start(
        scope: FilesScope,
        root: String,
        files: crate::RemoteFiles,
        request: Arc<AtomicU64>,
    ) -> Result<Self, String> {
        if files.workspace() != &scope.workspace {
            return Err("Files handle belongs to another workspace".into());
        }
        Self::spawn(scope, root, request, move |path| {
            let path = match path {
                FilesTreePath::Root => None,
                FilesTreePath::Entry(path) => Some(
                    WirePath::from_path(path.as_path())
                        .map_err(|e| WorkspaceError::Unreadable(e.to_string()))?,
                ),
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
                Err(WireFileFailure::ReadFailed { detail }) => {
                    Err(WorkspaceError::Unreadable(detail))
                }
                Err(error) => Err(WorkspaceError::Unreadable(format!(
                    "Directory read failed: {error:?}"
                ))),
            }
        })
    }
    pub(in crate::nsh) fn spawn(
        scope: FilesScope,
        root: String,
        request: Arc<AtomicU64>,
        list: impl Fn(&FilesTreePath) -> Result<Vec<WorkspaceNode>, WorkspaceError> + Send + 'static,
    ) -> Result<Self, String> {
        let (commands, receiver) = mpsc::sync_channel(16);
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let actor_scope = scope.clone();
        let actor_latest = latest.clone();
        let actor_stop = stop.clone();
        let actor_request = request.clone();
        thread::Builder::new()
            .name("octarium-nsh-files".into())
            .spawn(move || {
                let mut model =
                    FilesTreeModel::new(actor_scope.workspace.workspace.clone(), root, []);
                let mut pending =
                    VecDeque::from([model.begin_root_load().expect("new active tree")]);
                let current = || {
                    !actor_stop.load(Ordering::Acquire)
                        && actor_request.load(Ordering::Acquire) == actor_scope.request
                };
                let publish_state = |model: &FilesTreeModel, error, loading| {
                    if current() {
                        *actor_latest.lock().expect("Files mailbox") = Some(FilesView {
                            scope: Some(actor_scope.clone()),
                            tree: model.projection(),
                            error,
                            loading,
                        });
                    }
                };
                let publish = |model: &FilesTreeModel, error| publish_state(model, error, None);
                publish(&model, None);
                while current() {
                    // Apply queued disclosure/refresh before adopting a completed read.
                    while let Ok(intent) = receiver.try_recv() {
                        apply_intent(&mut model, &actor_scope, intent, &mut pending, &publish);
                    }
                    if let Some(load) = pending.pop_front() {
                        if !model.node(&load.path).is_some_and(|node| {
                            node.expanded && node.request_generation == load.generation
                        }) {
                            continue;
                        }
                        if !current() {
                            break;
                        }
                        publish_state(&model, None, Some(load.path.clone()));
                        let result = list(&load.path);
                        if !current() {
                            break;
                        }
                        let mut intent_error = None;
                        while let Ok(intent) = receiver.try_recv() {
                            intent_error = apply_intent(
                                &mut model,
                                &actor_scope,
                                intent,
                                &mut pending,
                                &publish,
                            );
                        }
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
                        publish(&model, intent_error);
                    } else {
                        match receiver.recv() {
                            Ok(intent) => {
                                apply_intent(
                                    &mut model,
                                    &actor_scope,
                                    intent,
                                    &mut pending,
                                    &publish,
                                );
                            }
                            Err(_) => break,
                        }
                    }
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
        })
    }
    /// The exact workspace observation this browser serves.
    pub(crate) fn scope(&self) -> FilesScope {
        self.scope.clone()
    }

    pub(crate) fn submit(&self, intent: FilesIntent) -> Result<(), String> {
        if self.stop.load(Ordering::Acquire)
            || self.request.load(Ordering::Acquire) != self.scope.request
            || intent.scope != self.scope
        {
            return Err("Files observation changed; use the current browser".into());
        }
        self.commands
            .try_send(intent)
            .map_err(|e| format!("Files command not admitted; try again: {e}"))
    }
    /// A non-consuming snapshot for the UI publisher: the browser keeps its own
    /// `take` semantics (a projection survives until someone consumes it).
    pub(crate) fn latest(&self) -> Option<FilesView> {
        if self.request.load(Ordering::Acquire) != self.scope.request {
            return None;
        }
        self.latest.lock().ok()?.clone()
    }

    pub(crate) fn take(&self) -> Option<FilesView> {
        if self.request.load(Ordering::Acquire) != self.scope.request {
            return None;
        }
        self.latest.try_lock().ok()?.take()
    }
}
impl Drop for FileBrowser {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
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
