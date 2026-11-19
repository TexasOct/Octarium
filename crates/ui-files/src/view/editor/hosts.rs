//! Permanently keyed native surfaces sharing the canonical actor's buffers.
#[cfg(test)]
mod tests;

use octarium_api::WorkspaceKey;
use octarium_domain::workspace::WorkspaceFileId;

use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DocumentKey {
    pub workspace: WorkspaceKey,
    pub file: WorkspaceFileId,
    pub incarnation: u64,
}
impl DocumentKey {
    pub(super) fn of(document: &DocumentView) -> Self {
        Self {
            workspace: document.workspace.clone(),
            file: document.file.clone(),
            incarnation: document.incarnation,
        }
    }
}

/// A one-shot source location published after the app acknowledges activation.
#[derive(Clone, PartialEq, Eq)]
pub struct DocumentLineJump {
    pub key: DocumentKey,
    pub editor: Editor,
    pub scope: crate::browser::FilesScope,
    /// One-based source line.
    pub line: usize,
}

/// `None` means unavailable, not that the retained documents have closed.
pub type RetainedEditors = Rc<dyn Fn() -> Option<Vec<Editor>>>;

/// Read live presentation authority on both projection and native callbacks.
pub type DocumentAdmission = Rc<dyn Fn(&DocumentKey, &Editor) -> bool>;

/// Construct the wrapper once per key. Move its rectangle, never its body.
pub struct DocumentHost {
    pub key: DocumentKey,
    pub editor: Editor,
    pub composing: ReadSignal<bool>,
    pub focused: ReadSignal<bool>,
    pub restore_focus: Rc<dyn Fn()>,
    pub body: AnyElement,
    #[cfg(test)]
    source: ComponentRef<nsh_base::editor::Editor>,
}

#[derive(Clone, PartialEq)]
struct DocumentRow {
    editor: Editor,
    snapshot: EditorView,
    document: DocumentView,
    current: bool,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct HostKey(Editor, DocumentKey);

impl DocumentRow {
    fn key(&self) -> HostKey {
        HostKey(self.editor.clone(), DocumentKey::of(&self.document))
    }
}

pub fn document_hosts(
    editors: RetainedEditors,
    syntax: Option<SyntaxService>,
    composing: Signal<bool>,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
    admission: DocumentAdmission,
    line_jump: Signal<Option<DocumentLineJump>>,
    wrap: impl Fn(DocumentHost) -> AnyElement + 'static,
) -> impl IntoElement {
    let catalog = follow_syntax(syntax);
    let rows = signal(Vec::<DocumentRow>::new());
    // Parent-owned values, never handles to signals disposed with a child.
    let pins = signal(Vec::<(HostKey, bool, bool)>::new());
    let registry = editors.clone();
    let refresh = move || {
        let Some(editors) = registry() else { return };
        let mut next: Vec<_> = editors
            .into_iter()
            .flat_map(|editor| {
                let snapshot = editor.view();
                let scope = snapshot.scope;
                let active = snapshot.active;
                let error = snapshot.error;
                snapshot
                    .documents
                    .into_iter()
                    .map(move |document| DocumentRow {
                        editor: editor.clone(),
                        snapshot: EditorView {
                            scope: scope.clone(),
                            active: active.clone(),
                            error: error.clone(),
                            documents: Vec::new(),
                        },
                        document,
                        current: true,
                    })
            })
            .collect();
        let busy = pins.with_untracked(|pins| {
            pins.iter()
                .filter(|(_, marked, pending)| *marked || *pending)
                .map(|(key, _, _)| key.clone())
                .collect::<Vec<_>>()
        });
        let retained = rows.with_untracked(|rows| {
            rows.iter()
                .filter(|row| {
                    busy.contains(&row.key()) && !next.iter().any(|new| new.key() == row.key())
                })
                .cloned()
                .collect::<Vec<_>>()
        });
        // Do not bind a replacement actor to a marked or unacknowledged input.
        // Poll the original actor so its own pending edit can still settle.
        for mut old in retained {
            next.retain(|new| DocumentKey::of(&new.document) != DocumentKey::of(&old.document));
            let view = old.editor.view();
            if let Some(document) = view
                .documents
                .iter()
                .find(|document| DocumentKey::of(document) == DocumentKey::of(&old.document))
            {
                old.document = document.clone();
            }
            old.snapshot = EditorView {
                scope: view.scope,
                active: view.active,
                error: view.error,
                documents: Vec::new(),
            };
            old.current = false;
            next.push(old);
        }
        if rows.get_untracked() != next {
            rows.set(next);
        }
    };
    refresh();
    set_interval(Duration::from_millis(16), refresh);
    effect(move || {
        composing.try_set(pins.with(|pins| pins.iter().any(|(_, marked, _)| *marked)));
    });
    each(
        move || rows.get(),
        DocumentRow::key,
        move |row, _| {
            let key = DocumentKey::of(&row.get_untracked().document);
            let editor = row.get_untracked().editor;
            let host_key = HostKey(editor.clone(), key.clone());
            let owner = signal(Some(editor.clone()));
            let snapshot = signal(row.get_untracked().snapshot);
            let document = signal(row.get_untracked().document);
            effect(move || {
                let next = row.get();
                if snapshot.get_untracked() != next.snapshot {
                    snapshot.set(next.snapshot);
                }
                if document.get_untracked() != next.document {
                    document.set(next.document);
                }
            });
            let pin = signal(false);
            let pending = signal(false);
            let publishing = host_key.clone();
            effect(move || {
                let marked = pin.get();
                let awaiting_ack = pending.get();
                if let Some(mut values) = untracked(|| pins.try_get()) {
                    if let Some((_, value, awaiting)) =
                        values.iter_mut().find(|(key, _, _)| key == &publishing)
                    {
                        *value = marked;
                        *awaiting = awaiting_ack;
                    } else {
                        values.push((publishing.clone(), marked, awaiting_ack));
                    }
                    pins.try_set(values);
                }
            });
            let retiring = host_key;
            cleanup(move || {
                if let Some(mut values) = pins.try_get() {
                    values.retain(|(key, _, _)| key != &retiring);
                    pins.try_set(values);
                }
            });
            let authority = admission.clone();
            let admitted_key = key.clone();
            let host_editor = editor.clone();
            let editors = editors.clone();
            let permission = signal_with(
                Rc::new(move || {
                    row.get().current
                        && editors().is_some_and(|known| known.contains(&editor))
                        && authority(&admitted_key, &editor)
                }) as Rc<dyn Fn() -> bool>,
                SignalEquals::Never,
            )
            .read_only();
            let editor_ref = component_ref::<nsh_base::editor::Editor>();
            let focused = signal(false);
            let body = retained_document_surface(
                document.read_only(),
                owner,
                snapshot,
                CompositionPin::new(pin),
                catalog,
                copy,
                super::Presentation {
                    surface: Surface::Independent(permission, pending),
                    focus: Some((editor_ref, focused)),
                    line_jump: Some(line_jump),
                },
            )
            .into_element();
            wrap(DocumentHost {
                key,
                editor: host_editor,
                composing: pin.read_only(),
                focused: focused.read_only(),
                restore_focus: Rc::new(move || {
                    if let Some(api) = editor_ref.api::<nsh_base::editor::EditorApi>() {
                        api.focus();
                    }
                }),
                body,
                #[cfg(test)]
                source: editor_ref,
            })
        },
    )
}
