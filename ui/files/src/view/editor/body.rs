//! PaneHeader-free file content; retained native input custody stays in `editor`.
use super::*;

/// Presentation only. The canonical workspace/file identity remains in the actor.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileTabLabel {
    pub name: String,
    pub directory: String,
    pub dirty: bool,
}

/// Follow the active retained document without exposing its mutable editor state.
/// `current` is sampled untracked once per frame.
pub fn editor_tab_label(current: Current) -> Memo<Option<FileTabLabel>> {
    let label = signal(None);
    let last = std::rc::Rc::new(std::cell::RefCell::new(None::<Option<(Editor, u64)>>));
    let refresh = move || {
        let editor = current();
        let key = editor.as_ref().map(|e| (e.clone(), e.view_version()));
        if last.borrow().as_ref() == Some(&key) {
            return;
        }
        *last.borrow_mut() = Some(key);
        let next = editor.and_then(|editor| file_tab_label(&editor.view()));
        if label.get_untracked() != next {
            label.set(next);
        }
    };
    refresh();
    set_interval(Duration::from_millis(16), refresh);
    computed(move || label.get())
}

pub fn file_tab_label(snapshot: &EditorView) -> Option<FileTabLabel> {
    let document = snapshot
        .documents
        .iter()
        .find(|document| snapshot.active.as_ref() == Some(&document.file))?;
    let path = document.file.as_path();
    Some(FileTabLabel {
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        directory: path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(|parent| parent.display().to_string())
            .unwrap_or_default(),
        dirty: document.dirty,
    })
}

/// The body of a file tab, without another card, title, or document-tab strip.
/// The caller owns PaneHeader, visibility and the workspace's composition pin.
pub fn editor_body(
    current: Current,
    syntax: Option<SyntaxService>,
    visible: Memo<bool>,
    composing: Signal<bool>,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let catalog = follow_syntax(syntax);
    let custody = CompositionPin::new(composing);
    let snapshot = signal(EditorView::default());
    let owner = signal(None::<Editor>);
    let last = std::rc::Rc::new(std::cell::RefCell::new(None::<Option<(Editor, u64)>>));
    let refresh = move || {
        let editor = current();
        let key = editor.as_ref().map(|e| (e.clone(), e.view_version()));
        if last.borrow().as_ref() == Some(&key) {
            return;
        }
        *last.borrow_mut() = Some(key);
        let next = editor.as_ref().map(Editor::view).unwrap_or_default();
        if snapshot.get_untracked() != next {
            snapshot.set(next);
        }
        owner.set(editor);
    };
    refresh();
    set_interval(Duration::from_millis(16), refresh);
    super::super::observe_error(move || snapshot.with(|view| view.error.clone()));
    let empty_copy = computed(move || {
        copy.with(|i18n| {
            let mut i18n = i18n.borrow_mut();
            (
                i18n.tr(MessageId::FileEditorEmptyTitle, &[]),
                i18n.tr(MessageId::FileEditorEmptyHint, &[]),
            )
        })
    });
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .h_full()
        .style_when(move || !visible.get(), |style| style.hidden())
        .child(when(
            move || snapshot.with(|view| view.documents.is_empty()),
            move || {
                octarium_ui_component::surface::empty_state(
                    "file-text",
                    move || empty_copy.get().0,
                    move || empty_copy.get().1,
                )
            },
        ))
        .child(each(
            move || snapshot.get().documents,
            |document| {
                (
                    document.workspace.clone(),
                    document.file.clone(),
                    document.incarnation,
                )
            },
            move |row, _| {
                document_surface(row, owner, snapshot, custody.clone(), catalog, copy, true)
            },
        ))
}

pub(super) struct Mode {
    pub row: ReadSignal<DocumentView>,
    pub composing: Signal<bool>,
    pub showing_preview: Memo<bool>,
    pub preview_available: Memo<bool>,
    pub preview_open: Signal<bool>,
    pub preview_kind: Signal<PreviewKind>,
    pub detected: Memo<Option<String>>,
    pub copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
}

pub(super) fn mode_bar(
    mode: Mode,
    current: impl Fn() -> bool + Copy + 'static,
    button: impl Fn(UiText, EditorAction) -> nsh_base::ButtonElement + Copy + 'static,
) -> impl IntoElement {
    let Mode {
        row,
        composing,
        showing_preview,
        preview_available,
        preview_open,
        preview_kind,
        detected,
        copy,
    } = mode;
    view()
        .flex_row()
        .items_center()
        .gap(px(dimension::FILE_MODE_GAP))
        .px(px(dimension::FILE_MODE_INSET_X))
        .py(px(dimension::FILE_MODE_INSET_Y))
        .border_b(px(dimension::BORDER))
        .border_color(style::color(ColorRole::SoftBorder))
        // Metadata yields width before the actions do, keeping one compact
        // header even in a narrow pane. The tab still owns file identity.
        .child(
            text(move || {
                copy.with(|i18n| {
                    let mut i18n = i18n.borrow_mut();
                    let document = row.get();
                    if document.image.is_some() {
                        let kind = image_mime_for_path(document.file.as_path());
                        return format!(
                            "{} · {}",
                            kind,
                            i18n.tr(MessageId::FileSourceReadOnly, &[])
                        );
                    }
                    let language = detected
                        .get()
                        .unwrap_or_else(|| i18n.tr(MessageId::SyntaxPlainText, &[]));
                    let state = if showing_preview.get() {
                        MessageId::FilePreviewReadOnly
                    } else if document.editable {
                        MessageId::FileSourceEditable
                    } else {
                        MessageId::FileSourceReadOnly
                    };
                    format!(
                        "{} · {} · {}",
                        language,
                        i18n.tr(MessageId::FileUtf8, &[]),
                        i18n.tr(state, &[])
                    )
                })
            })
            .modern_type(typography::FILE_FOOTER)
            .text_color(style::color(ColorRole::Quiet))
            .flex_1()
            .min_w(px(0.0))
            .truncate(),
        )
        .child(when(
            move || row.with(|document| document.image.is_none()),
            move || {
                button(UiText::message(MessageId::FileSave), EditorAction::Save).disabled(move || {
                    composing.get() || !row.get().dirty || row.get().saving || !current()
                })
            },
        ))
        .child(
            button(
                UiText::message(MessageId::FileCheckDisk),
                EditorAction::CheckDisk,
            )
            .disabled(move || composing.get() || row.get().saving || !current()),
        )
        .child(when(
            move || !row.get().editable,
            move || {
                button(
                    UiText::message(MessageId::FileRetryOpen),
                    EditorAction::RetryLoad,
                )
                .disabled(move || composing.get() || row.get().saving || !current())
            },
        ))
        // The rightmost toggle names the mode the press switches to.
        .children([when(
            move || preview_available.get(),
            move || {
                let toggle = move |icon: &'static str, target: MessageId| {
                    octarium_ui_component::button::icon_button(
                        octarium_ui_component::button::ButtonTone::Ghost,
                        octarium_ui_component::button::ButtonSize::Default,
                        icon,
                    )
                    .accessibility_label(move || {
                            Some(copy.with(|i18n| i18n.borrow_mut().tr(target, &[])).into())
                        })
                        .disabled(move || composing.get() || !current())
                        .on_press(move || {
                            if preview_available.get_untracked()
                                && !composing.get_untracked()
                                && current()
                            {
                                let open = !showing_preview.get_untracked();
                                if open {
                                    preview_kind.set(preview_for(
                                        row.get().file.as_path(),
                                        detected.get().is_some(),
                                    ));
                                }
                                preview_open.set(open);
                            }
                        })
                };
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(dimension::FILE_MODE_GAP))
                    .child(when(
                        move || showing_preview.get(),
                        move || toggle("code", MessageId::FileShowSource),
                    ))
                    .child(when(
                        move || !showing_preview.get(),
                        move || toggle("eye", MessageId::FileShowPreview),
                    ))
            },
        )])
}
