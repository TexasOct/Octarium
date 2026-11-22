use super::*;

mod navigation;
mod regressions;
mod stale_restore;
use std::time::Instant;

use access::{Operation, Reply};
use octarium_api::{BackendId, identity::FileKey};
use octarium_domain::workspace::WorkspaceId;
use octarium_store::{
    files::{EditableText, FileFingerprint, FileOperationError, LineEnding},
    persistence::{DraftAdapterError, FileDraft},
};

#[derive(Default)]
pub(super) struct Drafts(Mutex<HashMap<FileKey, FileDraft>>);
impl FilesClientPersistence for Drafts {
    fn load_workspace(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<(Vec<FileDraft>, Vec<String>), DraftAdapterError> {
        Ok((
            self.0
                .lock()
                .unwrap()
                .iter()
                .filter(|(key, _)| &key.workspace == workspace)
                .map(|(_, draft)| draft.clone())
                .collect(),
            vec![],
        ))
    }
    fn load_file(&self, key: &FileKey) -> Result<Option<FileDraft>, DraftAdapterError> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn store_file(&self, key: &FileKey, draft: FileDraft) -> Result<u64, DraftAdapterError> {
        let revision = draft.revision;
        self.0.lock().unwrap().insert(key.clone(), draft);
        Ok(revision)
    }
    fn remove_file(&self, key: &FileKey, through: u64) -> Result<(), DraftAdapterError> {
        let mut rows = self.0.lock().unwrap();
        if rows.get(key).is_some_and(|draft| draft.revision <= through) {
            rows.remove(key);
        }
        Ok(())
    }
}
pub(crate) fn scope() -> FilesScope {
    FilesScope {
        workspace: WorkspaceKey {
            backend: BackendId::parse("editor-tests").unwrap(),
            workspace: WorkspaceId::new(),
        },
        request: 1,
        incarnation: 1,
    }
}
fn fingerprint(byte: u8) -> FileFingerprint {
    FileFingerprint {
        size: 0,
        modified_nanos: None,
        identity: None,
        content_digest: [byte; 32],
    }
}
fn loaded(file: WorkspaceFileId) -> EditableText {
    EditableText {
        file_id: file,
        text: String::new(),
        fingerprint: fingerprint(1),
        line_ending: LineEnding::CrLf,
        logical_lines: 1,
    }
}
pub(crate) fn wait(editor: &Editor, predicate: impl Fn(&EditorView) -> bool) -> EditorView {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let view = editor.view();
        if predicate(&view) {
            return view;
        }
        assert!(Instant::now() < deadline, "editor timed out");
        thread::sleep(Duration::from_millis(4));
    }
}
fn action(editor: &Editor, scope: &FilesScope, document: &DocumentView, action: EditorAction) {
    editor
        .submit(EditorIntent {
            scope: scope.clone(),
            file: document.file.clone(),
            incarnation: document.incarnation,
            action,
        })
        .unwrap();
}
pub(super) fn execute() -> Execute {
    execute_for(WorkspaceFileId::new("canonical.rs").unwrap())
}
fn execute_for(file: WorkspaceFileId) -> Execute {
    Arc::new(move |operation| match operation {
        Operation::Resolve(_) => Ok(Reply::Resolved(file.clone())),
        Operation::Load {
            request,
            key,
            drafts,
        } => {
            if let Some(draft) = drafts.load_file(&key).map_err(|e| e.to_string())? {
                Ok(Reply::Restored(request.generation, draft))
            } else {
                Ok(Reply::Loaded(
                    request.generation,
                    Ok(loaded(request.file_id)),
                ))
            }
        }
        Operation::Reload(request) => Ok(Reply::Loaded(
            request.generation,
            Ok(loaded(request.file_id)),
        )),
        Operation::Save(request) => Ok(Reply::Saved(request.generation, Ok(fingerprint(2)))),
        Operation::Stat(request) => Ok(Reply::Stat(request.generation, Ok(fingerprint(1)))),
    })
}
pub(crate) fn editor_with_scripted_loads(
    path: &str,
) -> (
    Editor,
    mpsc::Sender<Result<&'static str, FileOperationError>>,
) {
    let (send, loads) = mpsc::channel::<Result<&'static str, FileOperationError>>();
    let loads = Mutex::new(loads);
    let execute: Execute = Arc::new(move |operation| match operation {
        Operation::Resolve(file) => Ok(Reply::Resolved(file)),
        Operation::Load { request, .. } => {
            let result = loads
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(3))
                .expect("test must settle every source read");
            Ok(Reply::Loaded(
                request.generation,
                result.map(|text: &str| EditableText {
                    text: text.into(),
                    ..loaded(request.file_id)
                }),
            ))
        }
        _ => panic!("unexpected file operation"),
    });
    let scope = scope();
    let editor = Editor::spawn(
        scope.clone(),
        execute,
        Arc::new(Drafts::default()),
        Arc::new(AtomicU64::new(1)),
    )
    .unwrap();
    editor
        .open(scope, WorkspaceFileId::new(path).unwrap())
        .unwrap();
    (editor, send)
}

pub(crate) fn mounted_editor() -> (Editor, FilesScope) {
    mounted_editor_for("canonical.rs")
}
pub(crate) fn reattach_fixture(editor: &Editor, scope: FilesScope) {
    editor
        .send(Command::Attach(scope.clone(), execute()))
        .unwrap();
    wait(editor, |view| view.scope.as_ref() == Some(&scope));
}

pub(crate) fn mounted_documents(paths: &[&str]) -> (Editor, FilesScope) {
    mounted_documents_in_scope(paths, scope())
}

pub(crate) fn mounted_documents_in_scope(
    paths: &[&str],
    scope: FilesScope,
) -> (Editor, FilesScope) {
    let source = execute();
    let execute: Execute = Arc::new(move |operation| match operation {
        Operation::Resolve(file) => Ok(Reply::Resolved(file)),
        operation => source(operation),
    });
    let editor = Editor::spawn(
        scope.clone(),
        execute,
        Arc::new(Drafts::default()),
        Arc::new(AtomicU64::new(1)),
    )
    .unwrap();
    for path in paths {
        let file = WorkspaceFileId::new(path).unwrap();
        editor.open(scope.clone(), file.clone()).unwrap();
        wait(&editor, |view| {
            view.active.as_ref() == Some(&file)
                && view
                    .documents
                    .iter()
                    .any(|document| document.file == file && document.editable)
        });
    }
    (editor, scope)
}
pub(crate) fn mounted_editor_for(path: &str) -> (Editor, FilesScope) {
    let scope = scope();
    let editor = Editor::spawn(
        scope.clone(),
        execute_for(WorkspaceFileId::new(path).unwrap()),
        Arc::new(Drafts::default()),
        Arc::new(AtomicU64::new(1)),
    )
    .unwrap();
    editor
        .open(scope.clone(), WorkspaceFileId::new("fixture.rs").unwrap())
        .unwrap();
    wait(&editor, |view| {
        view.documents
            .first()
            .is_some_and(|document| document.editable)
    });
    (editor, scope)
}

#[test]
fn archive_fences_editor_admission_and_refuses_unsaved_edits() {
    let (editor, scope) = mounted_editor();
    let document = editor.view().documents[0].clone();
    let guard = editor.prepare_archive().unwrap();
    assert!(
        editor
            .edit(
                document.file.clone(),
                document.incarnation,
                "blocked".into()
            )
            .is_err()
    );
    drop(guard);

    editor
        .edit(
            document.file.clone(),
            document.incarnation,
            "unsaved".into(),
        )
        .unwrap();
    assert!(editor.prepare_archive().is_err());
    let view = wait(&editor, |view| {
        view.documents.first().is_some_and(|doc| doc.dirty)
    });
    assert_eq!(view.documents[0].text, "unsaved");
    assert_eq!(view.scope, Some(scope));
}

#[test]
fn canonical_aliases_share_buffer_and_workspace_rebind_retains_unsaved_text() {
    let scope = scope();
    let drafts = Arc::new(Drafts::default());
    let authority = Arc::new(AtomicU64::new(1));
    let editor =
        Editor::spawn(scope.clone(), execute(), drafts.clone(), authority.clone()).unwrap();
    editor
        .open(scope.clone(), WorkspaceFileId::new("alias.rs").unwrap())
        .unwrap();
    let view = wait(&editor, |view| {
        view.documents.first().is_some_and(|row| row.editable)
    });
    let document = &view.documents[0];
    editor
        .edit(
            document.file.clone(),
            document.incarnation,
            "unsaved 中文".into(),
        )
        .unwrap();
    editor
        .open(scope.clone(), WorkspaceFileId::new("canonical.rs").unwrap())
        .unwrap();
    wait(&editor, |view| {
        view.documents.len() == 1 && view.documents[0].text == "unsaved 中文"
    });
    editor.detach();
    wait(&editor, |view| view.scope.is_none());
    authority.store(2, Ordering::Release);
    let mut replacement = scope.clone();
    replacement.request = 2;
    replacement.incarnation = 2;
    editor
        .send(Command::Attach(replacement.clone(), execute()))
        .unwrap();
    let view = wait(&editor, |view| view.scope.as_ref() == Some(&replacement));
    assert_eq!(view.documents[0].text, "unsaved 中文");
    assert_eq!(view.documents[0].incarnation, document.incarnation);
    assert!(
        editor
            .submit(EditorIntent {
                scope,
                file: document.file.clone(),
                incarnation: document.incarnation,
                action: EditorAction::Save
            })
            .is_err()
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    while drafts
        .0
        .lock()
        .unwrap()
        .values()
        .all(|draft| draft.text != "unsaved 中文")
    {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(4));
    }
}
#[test]
fn edits_during_original_save_remain_dirty_and_discard_close_waits_for_completion() {
    let scope = scope();
    let drafts = Arc::new(Drafts::default());
    let (started, started_rx) = mpsc::channel();
    let (release, released) = mpsc::channel();
    let released = Mutex::new(released);
    let base = execute();
    let transport: Execute = Arc::new(move |operation| {
        if let Operation::Save(request) = operation {
            assert_eq!(request.text.as_str(), "first");
            assert_eq!(request.line_ending, LineEnding::CrLf);
            started.send(()).unwrap();
            released.lock().unwrap().recv().unwrap();
            Ok(Reply::Saved(request.generation, Ok(fingerprint(2))))
        } else {
            base(operation)
        }
    });
    let editor = Editor::spawn(
        scope.clone(),
        transport,
        drafts,
        Arc::new(AtomicU64::new(1)),
    )
    .unwrap();
    editor
        .open(scope.clone(), WorkspaceFileId::new("file.rs").unwrap())
        .unwrap();
    let view = wait(&editor, |view| {
        view.documents.first().is_some_and(|row| row.editable)
    });
    let doc = view.documents[0].clone();
    editor
        .edit(doc.file.clone(), doc.incarnation, "first".into())
        .unwrap();
    action(&editor, &scope, &doc, EditorAction::Save);
    started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    editor
        .edit(doc.file.clone(), doc.incarnation, "newer".into())
        .unwrap();
    wait(&editor, |view| {
        view.documents[0].text == "newer" && view.documents[0].saving
    });
    action(&editor, &scope, &doc, EditorAction::Close);
    action(&editor, &scope, &doc, EditorAction::DiscardAndClose);
    assert_eq!(editor.view().documents.len(), 1);
    release.send(()).unwrap();
    wait(&editor, |view| view.documents.is_empty());
}
#[test]
fn save_completion_never_replaces_a_newer_buffer_and_conflict_is_explicit() {
    let scope = scope();
    let drafts = Arc::new(Drafts::default());
    let mut doc = Document::new(
        scope.workspace,
        WorkspaceFileId::new("file.rs").unwrap(),
        1,
        drafts,
    )
    .unwrap();
    let Operation::Load { request, .. } = doc.load().unwrap() else {
        panic!()
    };
    doc.outcome(Ok(Reply::Loaded(
        request.generation,
        Ok(loaded(doc.file.clone())),
    )));
    doc.edit("first".into(), 1);
    let Operation::Save(request) = doc.action(EditorAction::Save).unwrap() else {
        panic!()
    };
    doc.edit("newer".into(), 2);
    doc.outcome(Ok(Reply::Saved(request.generation, Ok(fingerprint(2)))));
    assert_eq!(doc.view().text, "newer");
    assert!(doc.view().dirty);
    let Operation::Save(request) = doc.action(EditorAction::Save).unwrap() else {
        panic!()
    };
    doc.outcome(Ok(Reply::Saved(
        request.generation,
        Err(FileOperationError::conflict(fingerprint(2), fingerprint(3))),
    )));
    assert!(doc.view().conflict);
    assert!(doc.action(EditorAction::Save).is_none());
    let Operation::Save(overwrite) = doc.action(EditorAction::OverwriteConflict).unwrap() else {
        panic!()
    };
    assert!(
        matches!(overwrite.target, octarium_store::files::FileSaveTarget::Existing { expected } if expected == fingerprint(3))
    );
}
#[test]
fn a_reopened_tab_rejects_actions_captured_for_its_retired_incarnation() {
    let scope = scope();
    let editor = Editor::spawn(
        scope.clone(),
        execute(),
        Arc::new(Drafts::default()),
        Arc::new(AtomicU64::new(1)),
    )
    .unwrap();
    let alias = WorkspaceFileId::new("file.rs").unwrap();
    editor.open(scope.clone(), alias.clone()).unwrap();
    let original = wait(&editor, |view| {
        view.documents.first().is_some_and(|row| row.editable)
    })
    .documents[0]
        .clone();
    action(&editor, &scope, &original, EditorAction::Close);
    wait(&editor, |view| view.documents.is_empty());
    editor.open(scope.clone(), alias).unwrap();
    let reopened = wait(&editor, |view| {
        view.documents.first().is_some_and(|row| row.editable)
    })
    .documents[0]
        .clone();
    assert_ne!(original.incarnation, reopened.incarnation);
    action(&editor, &scope, &original, EditorAction::Close);
    thread::sleep(Duration::from_millis(40));
    assert_eq!(editor.view().documents[0].incarnation, reopened.incarnation);
}
