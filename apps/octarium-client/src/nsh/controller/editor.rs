//! Retained workspace file editors, independent of session selection. The actor
//! owns canonical buffers and FileResource; transport/draft IO runs separately.
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::Duration,
};

use octarium_api::WorkspaceKey;
use octarium_domain::workspace::WorkspaceFileId;
use octarium_store::persistence::FilesClientPersistence;

use super::files::FilesScope;

mod access;
mod document;

use document::Document;
pub(crate) use document::DocumentView;

type Execute = Arc<dyn Fn(access::Operation) -> Result<access::Reply, String> + Send + Sync>;

#[derive(Clone, Default, PartialEq)]
pub(crate) struct EditorView {
    pub(crate) scope: Option<FilesScope>,
    pub(crate) documents: Vec<DocumentView>,
    pub(crate) active: Option<WorkspaceFileId>,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditorAction {
    Activate,
    Save,
    CheckDisk,
    Close,
    SaveAndClose,
    DiscardAndClose,
    CancelClose,
    ReloadConflict,
    OverwriteConflict,
    Recreate,
    RetryLoad,
}

pub(crate) struct EditorIntent {
    pub(crate) scope: FilesScope,
    pub(crate) file: WorkspaceFileId,
    pub(crate) incarnation: u64,
    pub(crate) action: EditorAction,
}

struct Edit {
    file: WorkspaceFileId,
    incarnation: u64,
    revision: u64,
    text: String,
}

enum Command {
    Attach(FilesScope, Execute),
    Detach,
    Open(FilesScope, WorkspaceFileId),
    Action(EditorIntent),
}

struct Shared {
    workspace: WorkspaceKey,
    authority: Arc<AtomicU64>,
    commands: SyncSender<Command>,
    edits: Arc<Mutex<HashMap<WorkspaceFileId, Edit>>>,
    view: Mutex<EditorView>,
    sequence: AtomicU64,
}

#[derive(Clone)]
pub(crate) struct Editor(Arc<Shared>);
impl PartialEq for Editor {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Editor {
    pub(crate) fn start(
        scope: FilesScope,
        workspace: crate::RemoteWorkspace,
        drafts: Arc<dyn FilesClientPersistence>,
        authority: Arc<AtomicU64>,
    ) -> Result<Self, String> {
        Self::spawn(scope, access::remote(workspace), drafts, authority)
    }

    fn spawn(
        scope: FilesScope,
        execute: Execute,
        drafts: Arc<dyn FilesClientPersistence>,
        authority: Arc<AtomicU64>,
    ) -> Result<Self, String> {
        let (commands, receiver) = mpsc::sync_channel(16);
        let shared = Arc::new(Shared {
            workspace: scope.workspace.clone(),
            authority: authority.clone(),
            commands,
            edits: Arc::new(Mutex::new(HashMap::new())),
            view: Mutex::new(EditorView::default()),
            sequence: AtomicU64::new(0),
        });
        let weak = Arc::downgrade(&shared);
        let final_edits = shared.edits.clone();
        thread::Builder::new()
            .name("octarium-workspace-editor".into())
            .spawn(move || {
                let (results, outcomes) = mpsc::channel();
                let mut actor = Actor {
                    scope: Some(scope),
                    authority,
                    execute,
                    drafts,
                    documents: Vec::new(),
                    active: None,
                    error: None,
                    sequence: 0,
                    pending_opens: HashMap::new(),
                    results,
                };
                // Restore client-owned buffers even if their source was deleted;
                // no file-tree click or session selection is needed after restart.
                if let Some(scope) = actor.scope.clone() {
                    match actor.drafts.load_workspace(&scope.workspace) {
                        Ok((drafts, warnings)) => {
                            if !warnings.is_empty() {
                                actor.error = Some(warnings.join("\n"));
                            }
                            for draft in drafts {
                                if actor
                                    .documents
                                    .iter()
                                    .any(|document| document.file == draft.file_id)
                                {
                                    continue;
                                }
                                actor.sequence += 1;
                                match Document::new(
                                    scope.workspace.clone(),
                                    draft.file_id.clone(),
                                    actor.sequence,
                                    actor.drafts.clone(),
                                ) {
                                    Ok(mut document) => {
                                        document.outcome(Ok(access::Reply::Restored(0, draft)));
                                        if actor.active.is_none() {
                                            actor.active = Some(document.file.clone());
                                        }
                                        actor.documents.push(document);
                                    }
                                    Err(error) => actor.error = Some(error),
                                }
                            }
                        }
                        Err(error) => actor.error = Some(error.to_string()),
                    }
                }
                loop {
                    let command = match receiver.recv_timeout(Duration::from_millis(16)) {
                        Ok(command) => Some(command),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => None,
                    };
                    let shared = weak.upgrade();
                    // Edit admission and document retirement share this lock.
                    // Every admitted edit is applied before a close receipt can
                    // remove its incarnation and publish the replacement view.
                    let mut edits = final_edits.lock().expect("editor edit mailbox");
                    actor.apply_edits(&mut edits);
                    if let Some(command) = command {
                        actor.command(command);
                    }
                    while let Ok(outcome) = outcomes.try_recv() {
                        actor.outcome(outcome);
                    }
                    for document in &mut actor.documents {
                        document.tick();
                    }
                    actor.remove_closed();
                    if let Some(shared) = shared {
                        *shared.view.lock().expect("editor view mailbox") = actor.view();
                    } else {
                        while let Ok(command) = receiver.try_recv() {
                            actor.command(command);
                        }
                        actor.apply_edits(&mut edits);
                        break;
                    }
                }
                // Losing the frontend never cancels an admitted source write or
                // loses edits made during it. Finish observing the original write,
                // then capture its latest buffer for the ordered draft writer.
                while actor.documents.iter().any(Document::saving) {
                    match outcomes.recv_timeout(Duration::from_millis(100)) {
                        Ok(outcome) => actor.outcome(outcome),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
                for document in &mut actor.documents {
                    document.persist();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self(shared))
    }

    pub(crate) fn attach(
        &self,
        scope: FilesScope,
        workspace: crate::RemoteWorkspace,
    ) -> Result<(), String> {
        self.send(Command::Attach(scope, access::remote(workspace)))
    }
    pub(crate) fn detach(&self) {
        let _ = self.send(Command::Detach);
    }
    pub(crate) fn open(&self, scope: FilesScope, file: WorkspaceFileId) -> Result<(), String> {
        self.send(Command::Open(scope, file))
    }
    pub(crate) fn submit(&self, intent: EditorIntent) -> Result<(), String> {
        self.send(Command::Action(intent))
    }
    fn send(&self, command: Command) -> Result<(), String> {
        let scope = match &command {
            Command::Attach(scope, _) | Command::Open(scope, _) => Some(scope),
            Command::Action(intent) => Some(&intent.scope),
            Command::Detach => None,
        };
        if scope.is_some_and(|scope| {
            scope.workspace != self.0.workspace
                || scope.request != self.0.authority.load(Ordering::Acquire)
        }) {
            return Err("Workspace observation changed; use the current editor".into());
        }
        self.0
            .commands
            .try_send(command)
            .map_err(|e| format!("Editor action not admitted: {e}"))
    }
    pub(crate) fn edit(
        &self,
        file: WorkspaceFileId,
        incarnation: u64,
        text: String,
    ) -> Result<u64, String> {
        let mut edits = self
            .0
            .edits
            .lock()
            .map_err(|_| "Editor mailbox unavailable")?;
        if !self
            .0
            .view
            .lock()
            .map_err(|_| "Editor view unavailable")?
            .documents
            .iter()
            .any(|document| document.file == file && document.incarnation == incarnation)
        {
            return Err("This editor was closed; reopen the file before applying this text".into());
        }
        let revision = self.0.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        edits.insert(
            file.clone(),
            Edit {
                file,
                incarnation,
                revision,
                text,
            },
        );
        Ok(revision)
    }
    pub(crate) fn view(&self) -> EditorView {
        self.0.view.lock().expect("editor view mailbox").clone()
    }
    pub(crate) fn workspace(&self) -> &WorkspaceKey {
        &self.0.workspace
    }
}

struct Outcome {
    file: WorkspaceFileId,
    incarnation: u64,
    scope: FilesScope,
    result: Result<access::Reply, String>,
}

struct Actor {
    scope: Option<FilesScope>,
    authority: Arc<AtomicU64>,
    execute: Execute,
    drafts: Arc<dyn FilesClientPersistence>,
    documents: Vec<Document>,
    active: Option<WorkspaceFileId>,
    error: Option<String>,
    sequence: u64,
    pending_opens: HashMap<WorkspaceFileId, u64>,
    results: mpsc::Sender<Outcome>,
}

impl Actor {
    fn apply_edits(&mut self, edits: &mut HashMap<WorkspaceFileId, Edit>) {
        for (_, edit) in edits.drain() {
            if let Some(document) = self.documents.iter_mut().find(|document| {
                document.file == edit.file && document.incarnation == edit.incarnation
            }) {
                document.edit(edit.text, edit.revision);
            }
        }
    }
    fn command(&mut self, command: Command) {
        match command {
            Command::Attach(scope, execute)
                if self.authority.load(Ordering::Acquire) == scope.request =>
            {
                self.pending_opens.clear();
                self.scope = Some(scope);
                self.execute = execute;
                self.error = None;
            }
            Command::Detach => {
                self.scope = None;
                self.pending_opens.clear();
            }
            Command::Open(scope, file)
                if self.scope.as_ref() == Some(&scope)
                    && self.authority.load(Ordering::Acquire) == scope.request =>
            {
                if self.pending_opens.contains_key(&file) {
                    return;
                }
                self.sequence += 1;
                self.pending_opens.insert(file.clone(), self.sequence);
                self.run(
                    scope,
                    file.clone(),
                    self.sequence,
                    access::Operation::Resolve(file),
                );
            }
            Command::Action(intent)
                if self.scope.as_ref() == Some(&intent.scope)
                    && self.authority.load(Ordering::Acquire) == intent.scope.request =>
            {
                if intent.action == EditorAction::Activate {
                    if self.documents.iter().any(|document| {
                        document.file == intent.file && document.incarnation == intent.incarnation
                    }) {
                        self.active = Some(intent.file);
                    }
                    return;
                }
                let Some(index) = self.documents.iter().position(|document| {
                    document.file == intent.file && document.incarnation == intent.incarnation
                }) else {
                    return;
                };
                let operation = self.documents[index].action(intent.action);
                if let Some(operation) = operation {
                    self.run(
                        intent.scope,
                        intent.file,
                        self.documents[index].incarnation,
                        operation,
                    );
                }
                self.remove_closed();
            }
            _ => {}
        }
    }
    fn run(
        &self,
        scope: FilesScope,
        file: WorkspaceFileId,
        incarnation: u64,
        operation: access::Operation,
    ) {
        let execute = self.execute.clone();
        let send = self.results.clone();
        // An admitted write is run exactly once, including if observation moves.
        // Its result belongs to the retained document, never a reopened tab.
        let fallback = operation.failed("Unable to start file IO worker".into());
        let failed_file = file.clone();
        let failed_scope = scope.clone();
        if let Err(error) = thread::Builder::new()
            .name("octarium-editor-io".into())
            .spawn(move || {
                let result = execute(operation);
                let _ = send.send(Outcome {
                    file,
                    incarnation,
                    scope,
                    result,
                });
            })
        {
            let _ = self.results.send(Outcome {
                file: failed_file,
                incarnation,
                scope: failed_scope,
                result: fallback.map(Ok).unwrap_or_else(|| Err(error.to_string())),
            });
        }
    }
    fn outcome(&mut self, outcome: Outcome) {
        if self.pending_opens.get(&outcome.file) == Some(&outcome.incarnation) {
            self.pending_opens.remove(&outcome.file);
            if self.scope.as_ref() != Some(&outcome.scope)
                || self.authority.load(Ordering::Acquire) != outcome.scope.request
            {
                return;
            }
            match outcome.result {
                Ok(access::Reply::Resolved(canonical)) => {
                    if self
                        .documents
                        .iter()
                        .any(|document| document.file == canonical)
                    {
                        self.active = Some(canonical);
                        return;
                    }
                    self.sequence += 1;
                    let mut document = match Document::new(
                        outcome.scope.workspace.clone(),
                        canonical.clone(),
                        self.sequence,
                        self.drafts.clone(),
                    ) {
                        Ok(document) => document,
                        Err(error) => {
                            self.error = Some(error);
                            return;
                        }
                    };
                    let load = document.load();
                    let incarnation = document.incarnation;
                    self.active = Some(canonical.clone());
                    self.documents.push(document);
                    if let Some(load) = load {
                        self.run(outcome.scope, canonical, incarnation, load);
                    }
                }
                Ok(_) => self.error = Some("Unexpected file resolution response".into()),
                Err(error) => self.error = Some(error),
            }
            return;
        }
        let Some(index) = self.documents.iter().position(|document| {
            document.file == outcome.file && document.incarnation == outcome.incarnation
        }) else {
            return;
        };
        if matches!(&outcome.result, Ok(access::Reply::Stat(..)))
            && (self.scope.as_ref() != Some(&outcome.scope)
                || self.authority.load(Ordering::Acquire) != outcome.scope.request)
        {
            return;
        }
        if let Some(next) = self.documents[index].outcome(outcome.result) {
            self.run(outcome.scope, outcome.file, outcome.incarnation, next);
        }
        self.remove_closed();
    }
    fn remove_closed(&mut self) {
        self.documents.retain(|document| !document.closed);
        if !self
            .documents
            .iter()
            .any(|document| Some(&document.file) == self.active.as_ref())
        {
            self.active = self.documents.last().map(|document| document.file.clone());
        }
    }
    fn view(&self) -> EditorView {
        EditorView {
            scope: self.scope.clone(),
            documents: self.documents.iter().map(Document::view).collect(),
            active: self.active.clone(),
            error: self.error.clone(),
        }
    }
}

#[cfg(test)]
pub(in crate::nsh) mod tests;
