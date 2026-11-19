//! Workspace-level text editor. Buffers belong to [`crate::editor`] and are
//! keyed independently of sessions. Native input state only bridges pending edits.

#[cfg(test)]
mod modern_tests;
#[cfg(test)]
mod tests;
use std::{cell::Cell, path::Path, rc::Rc, time::Duration};

use nsh_base::editor::editor;
use nsh_core::prelude::*;
use octarium_i18n::message::{MessageId, UiText, UiValue};
use octarium_ui_syntax::service::{CatalogRead, CatalogSnapshot, SyntaxService};

mod body;
mod hosts;
mod preview;
pub use body::{FileTabLabel, editor_body, editor_tab_label};
pub use hosts::{
    DocumentAdmission, DocumentHost, DocumentKey, DocumentLineJump, RetainedEditors, document_hosts,
};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};
use preview::PreviewKind;

use crate::editor::{DocumentView, Editor, EditorAction, EditorIntent, EditorView};

/// The retained editor of the workspace the App currently shows, if any.
pub type Current = Rc<dyn Fn() -> Option<Editor>>;

/// Follow the service's accepted catalog. Only a changed grammar generation
/// re-registers NSH's highlighters and republishes the catalog, so a theme- or
/// diagnostics-only adoption never resets live highlighting. A pending or
/// unavailable catalog leaves the last accepted one in place.
fn follow_syntax(syntax: Option<SyntaxService>) -> Signal<Option<CatalogSnapshot>> {
    let catalog = signal_with(None::<CatalogSnapshot>, SignalEquals::Never);
    let Some(syntax) = syntax else {
        return catalog;
    };
    let registered = Rc::new(Cell::new(None));
    let poll = move || {
        let CatalogRead::Ready(next) = syntax.catalog_state() else {
            return;
        };
        if registered.get() == Some(next.generation()) {
            return;
        }
        registered.set(Some(octarium_ui_syntax::editor::register(
            &syntax,
            &next,
            registered.get(),
        )));
        catalog.set(Some(next));
    };
    poll();
    set_interval(Duration::from_millis(16), poll);
    catalog
}

/// The display name of the language the accepted grammars detect for this
/// path and first line; `None` for plain text.
fn language(catalog: &CatalogSnapshot, path: &Path, text: &str) -> Option<String> {
    let id = catalog.detect(path, text.lines().next().unwrap_or_default());
    catalog
        .languages()
        .iter()
        .find(|language| language.id == id && language.id != "text.plain")
        .map(|language| language.name.clone())
}

type Dispatch = Rc<dyn Fn(DocumentView, EditorAction)>;
fn dispatch(
    owner: Signal<Option<Editor>>,
    snapshot: Signal<EditorView>,
    composing: Signal<bool>,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> Dispatch {
    Rc::new(move |document, action| {
        if composing.get_untracked() {
            return;
        }
        let Some(scope) = snapshot
            .get_untracked()
            .scope
            .filter(|scope| scope.workspace == document.workspace)
        else {
            return;
        };
        let result = owner
            .get_untracked()
            .filter(|owner| owner.workspace() == &document.workspace)
            .ok_or_else(|| {
                copy.with(|i18n| {
                    i18n.borrow_mut()
                        .tr(MessageId::ShellWorkspaceUnavailable, &[])
                })
            })
            .and_then(|owner| {
                owner.submit(EditorIntent {
                    scope,
                    file: document.file,
                    incarnation: document.incarnation,
                    action,
                })
            });
        if let Err(error) = result {
            snapshot.update(|view| view.error = Some(error));
        }
    })
}
#[cfg(test)]
fn document_panel(
    row: ReadSignal<DocumentView>,
    owner: Signal<Option<Editor>>,
    snapshot: Signal<EditorView>,
    composing: Signal<bool>,
    catalog: Signal<Option<CatalogSnapshot>>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    document_surface(
        row,
        owner,
        snapshot,
        CompositionPin::new(composing),
        catalog,
        copy,
        false,
    )
}

/// Non-reactive custody survives the reactive children that disposal frees
/// before cleanup. Only the current document lease may clear the shared pin.
#[derive(Clone)]
struct CompositionPin {
    signal: Signal<bool>,
    /// The surface that marks composition is the NSH editor now, so only the
    /// disposal contract tests exercise the lease; it stays as the record of
    /// what a native input would require.
    #[allow(dead_code)]
    holder: Rc<std::cell::RefCell<Option<Rc<Cell<bool>>>>>,
}
impl CompositionPin {
    fn new(signal: Signal<bool>) -> Self {
        Self {
            signal,
            holder: Rc::default(),
        }
    }
    #[allow(dead_code)]
    fn lease(&self) -> impl Fn(bool) + 'static {
        let token = Rc::new(Cell::new(true));
        let owner = Owner::current();
        let retiring = token.clone();
        let holder = self.holder.clone();
        let pin = self.signal;
        cleanup(move || {
            retiring.set(false);
            let owns = holder
                .borrow()
                .as_ref()
                .is_some_and(|held| Rc::ptr_eq(held, &retiring));
            if owns {
                holder.borrow_mut().take();
                // A parent-owned pin still needs clearing; a same-owner pin
                // has already been freed and has no surviving consumer.
                pin.try_set(false);
            }
        });
        let holder = self.holder.clone();
        move |marked| {
            if !token.get() || !owner.is_live() {
                return;
            }
            if marked {
                *holder.borrow_mut() = Some(token.clone());
                pin.try_set(true);
            } else {
                let owns = holder
                    .borrow()
                    .as_ref()
                    .is_some_and(|held| Rc::ptr_eq(held, &token));
                if owns {
                    holder.borrow_mut().take();
                    pin.try_set(false);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Surface {
    Legacy,
    Modern,
    Independent(ReadSignal<Rc<dyn Fn() -> bool>>, Signal<bool>),
}

#[derive(Clone, Copy)]
struct Presentation {
    surface: Surface,
    focus: Option<(ComponentRef<nsh_base::editor::Editor>, Signal<bool>)>,
    line_jump: Option<Signal<Option<DocumentLineJump>>>,
}

fn document_surface(
    row: ReadSignal<DocumentView>,
    owner: Signal<Option<Editor>>,
    snapshot: Signal<EditorView>,
    custody: CompositionPin,
    catalog: Signal<Option<CatalogSnapshot>>,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
    modern: bool,
) -> impl IntoElement {
    retained_document_surface(
        row,
        owner,
        snapshot,
        custody,
        catalog,
        copy,
        Presentation {
            surface: if modern {
                Surface::Modern
            } else {
                Surface::Legacy
            },
            focus: None,
            line_jump: None,
        },
    )
}

fn retained_document_surface(
    row: ReadSignal<DocumentView>,
    owner: Signal<Option<Editor>>,
    snapshot: Signal<EditorView>,
    custody: CompositionPin,
    catalog: Signal<Option<CatalogSnapshot>>,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
    presentation: Presentation,
) -> impl IntoElement {
    let retry = dispatch(owner, snapshot, custody.signal, copy);
    let independent = matches!(presentation.surface, Surface::Independent(..));
    let may_retry = move || {
        let document = row.get();
        let visible = match presentation.surface {
            Surface::Independent(permission, _) => permission.with(|admit| admit()),
            _ => snapshot.with(|view| view.active.as_ref() == Some(&document.file)),
        };
        !document.loaded && !document.loading && visible && !custody.signal.get()
    };
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .style_when(
            move || {
                !independent && snapshot.with(|view| view.active.as_ref() != Some(&row.get().file))
            },
            |style| style.hidden(),
        )
        .child(
            when(move || row.with(|document| document.loaded), {
                let custody = custody.clone();
                move || {
                    loaded_document_surface(
                        row,
                        owner,
                        snapshot,
                        custody.clone(),
                        catalog,
                        copy,
                        presentation,
                    )
                }
            })
            .otherwise(move || {
                let retry = retry.clone();
                view()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .items_center()
                    .justify_center()
                    .gap(px(space::SM))
                    .p(px(space::LG))
                    .child(
                        text(move || {
                            let message = row.with(|document| {
                                if document.loading {
                                    MessageId::FileLoading
                                } else if document.deleted {
                                    MessageId::FileOpenMissing
                                } else {
                                    MessageId::FileOpenFailed
                                }
                            });
                            copy.with(|i18n| i18n.borrow_mut().tr(message, &[]))
                        })
                        .modern_type(typography::HEADING)
                        .text_color(style::color(ColorRole::Text))
                        .text_center(),
                    )
                    .child(when(
                        move || row.with(|document| !document.loading),
                        move || {
                            let retry = retry.clone();
                            let label = move || {
                                copy.with(|i18n| {
                                    i18n.borrow_mut().tr(MessageId::FileRetryOpen, &[])
                                })
                            };
                            style::label_action("refresh-cw")
                                .accessibility_label(move || Some(label().into()))
                                .disabled(move || !may_retry())
                                .on_press(move || {
                                    if untracked(may_retry)
                                        && document_admitted(
                                            row,
                                            owner,
                                            snapshot,
                                            presentation.surface,
                                        )
                                    {
                                        retry(row.get_untracked(), EditorAction::RetryLoad);
                                    }
                                })
                                .child(text(label))
                        },
                    ))
            }),
        )
}

// Presentation may belong to another pane, but editor actions still require
// the actor's exact current activation, not a queued command.
fn document_admitted(
    row: ReadSignal<DocumentView>,
    owner: Signal<Option<Editor>>,
    snapshot: Signal<EditorView>,
    surface: Surface,
) -> bool {
    let independent = matches!(surface, Surface::Independent(..));
    if let Surface::Independent(permission, _) = surface
        && !untracked(|| permission.with(|admit| admit()))
    {
        return false;
    }
    let document = row.get_untracked();
    owner.get_untracked().is_some_and(|editor| {
        let view = editor.view();
        view.active.as_ref() == Some(&document.file)
            && view
                .scope
                .as_ref()
                .is_some_and(|scope| scope.workspace == document.workspace)
            && (!independent || view.scope == snapshot.get_untracked().scope)
            && view.documents.iter().any(|known| {
                known.file == document.file && known.incarnation == document.incarnation
            })
    })
}

fn loaded_document_surface(
    row: ReadSignal<DocumentView>,
    owner: Signal<Option<Editor>>,
    snapshot: Signal<EditorView>,
    custody: CompositionPin,
    catalog: Signal<Option<CatalogSnapshot>>,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
    presentation: Presentation,
) -> impl IntoElement {
    let Presentation {
        surface,
        focus,
        line_jump,
    } = presentation;
    let editor_ref = focus.map(|(reference, _)| reference);
    let focused = focus.map(|(_, focused)| focused);
    let modern = surface != Surface::Legacy;
    let permission = match surface {
        Surface::Independent(permission, _) => Some(permission),
        _ => None,
    };
    let independent = permission.is_some();
    let composing = custody.signal;
    let local = signal(row.get_untracked().text);
    // The text the editor is handed, once: after the first edit the editor
    // owns its sink, and pushing the same value back on every commit makes
    // the platform append it to what was typed.
    let controlled = signal(Some(row.get_untracked().text));
    let detected = computed(move || {
        catalog.with(|catalog| {
            let catalog = catalog.as_ref()?;
            local.with(|text| language(catalog, row.get().file.as_path(), text))
        })
    });
    let pending = signal(None::<u64>);
    if let Surface::Independent(_, retained) = surface {
        effect(move || {
            retained.try_set(pending.get().is_some());
        });
    }
    let error = signal(None::<UiText>);
    super::observe_error(move || {
        error
            .get()
            .map(|error| copy.with(|i18n| i18n.borrow_mut().render(&error)))
            .or_else(|| row.get().error)
    });
    let preview_open = signal(false);
    let preview_kind = signal(PreviewKind::Plain);
    let preview_available =
        computed(move || preview_for(row.get().file.as_path(), false) == PreviewKind::Markdown);
    // Visibility is style-only: the native input and pending EditAck bridge
    // keep their owner, native selection and local text through preview changes.
    // Grammar detection is not permission to offer a second code editor.
    let showing_preview =
        computed(move || preview_available.get() && preview_open.get() && !composing.get());
    effect(move || {
        if !preview_available.get() && !composing.get() && preview_open.get_untracked() {
            preview_open.set(false);
        }
    });
    let current = move || {
        permission.is_none_or(|permission| permission.with(|admit| admit()))
            && snapshot.with(|view| {
                view.active.as_ref() == Some(&row.get().file)
                    && view
                        .scope
                        .as_ref()
                        .is_some_and(|scope| scope.workspace == row.get().workspace)
            })
    };
    effect(move || {
        let document = row.get();
        if !composing.get()
            && pending
                .get_untracked()
                .is_none_or(|version| document.edit_version >= version)
        {
            pending.set(None);
            if local.get_untracked() != document.text {
                local.set(document.text.clone());
                controlled.set(Some(document.text));
            }
        }
    });
    let source_laid_out = signal(false);
    if let (Some(request), Some(reference)) = (line_jump, editor_ref) {
        effect(move || {
            let Some(jump) = request.get() else { return };
            if !owner.with(|owner| owner.as_ref() == Some(&jump.editor))
                || !row.with(|document| DocumentKey::of(document) == jump.key)
                || !snapshot.with(|view| view.scope.as_ref() == Some(&jump.scope))
                || !current()
                || composing.get()
            {
                return;
            }
            // Track layout even while closing the preview, so its next layout can
            // complete the jump once the native editor has a viewport.
            let laid_out = source_laid_out.get();
            if preview_open.get() {
                preview_open.set(false);
            }
            if !laid_out {
                return;
            }
            let Some(api) = reference.api::<nsh_base::editor::EditorApi>() else {
                return;
            };
            // NSH takes a zero-based line and rejects locations past EOF.
            let last = api.offset_to_position(u32::MAX).line;
            let line = u32::try_from(jump.line.saturating_sub(1)).unwrap_or(u32::MAX);
            request.set(None);
            api.go_to_line(line.min(last));
        });
    }
    let admitted = move || document_admitted(row, owner, snapshot, surface);
    let button = move |label: UiText, intent| {
        let accessible_label = label.clone();
        let action = dispatch(owner, snapshot, composing, copy);
        style::label_action(match intent {
            EditorAction::Save | EditorAction::SaveAndClose => "save",
            EditorAction::Close | EditorAction::DiscardAndClose => "close",
            EditorAction::CheckDisk | EditorAction::RetryLoad | EditorAction::ReloadConflict => {
                "refresh-cw"
            }
            _ => "file-text",
        })
        .accessibility_label(move || {
            Some(
                copy.with(|i18n| i18n.borrow_mut().render(&accessible_label))
                    .into(),
            )
        })
        .on_press(move || {
            if !composing.get_untracked() && current() && (!independent || admitted()) {
                action(row.get_untracked(), intent);
            }
        })
        .disabled(move || composing.get() || !current())
        .child(text(move || {
            copy.with(|i18n| i18n.borrow_mut().render(&label))
        }))
    };
    // The modern bar speaks in icons: the label stays as the accessible name.
    let icon = move |label: UiText, intent| {
        let accessible_label = label;
        let action = dispatch(owner, snapshot, composing, copy);
        style::icon_action(match intent {
            EditorAction::Save | EditorAction::SaveAndClose => "save",
            EditorAction::Close | EditorAction::DiscardAndClose => "close",
            EditorAction::CheckDisk | EditorAction::RetryLoad | EditorAction::ReloadConflict => {
                "refresh-cw"
            }
            _ => "file-text",
        })
        .accessibility_label(move || {
            Some(
                copy.with(|i18n| i18n.borrow_mut().render(&accessible_label))
                    .into(),
            )
        })
        .on_press(move || {
            if !composing.get_untracked() && current() && (!independent || admitted()) {
                action(row.get_untracked(), intent);
            }
        })
        .disabled(move || composing.get() || !current())
    };
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .gap(px(if modern { 0.0 } else { space::XS }))
        .children((!modern).then(|| {
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(space::SM))
                .border_b(px(dimension::BORDER))
                .border_color(style::color(ColorRole::SoftBorder))
                .pb(px(space::SM))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(space::XS))
                        .child(style::icon("file-text"))
                        .child(
                            text(move || {
                                row.get()
                                    .file
                                    .as_path()
                                    .parent()
                                    .filter(|parent| !parent.as_os_str().is_empty())
                                    .map(|parent| format!("{} /", parent.display()))
                                    .unwrap_or_default()
                            })
                            .modern_secondary(),
                        )
                        .child(
                            text(move || {
                                row.get()
                                    .file
                                    .as_path()
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned()
                            })
                            .modern_type(typography::UI)
                            .text_color(style::color(ColorRole::Text)),
                        )
                        .child(
                            text(move || {
                                copy.with(|i18n| {
                                    i18n.borrow_mut()
                                        .tr(status_key(&row.get(), pending.get().is_some()), &[])
                                })
                            })
                            .modern_secondary(),
                        ),
                )
                .child(when(
                    move || preview_available.get(),
                    move || {
                        style::icon_action("code")
                            .accessibility_label(move || {
                                Some(
                                    copy.with(|i18n| {
                                        i18n.borrow_mut().tr(
                                            octarium_i18n::message::MessageId::FileShowSource,
                                            &[],
                                        )
                                    })
                                    .into(),
                                )
                            })
                            .selected(move || !showing_preview.get())
                            .disabled(move || composing.get() || !current())
                            .on_press(move || {
                                if preview_available.get_untracked()
                                    && !composing.get_untracked()
                                    && current()
                                {
                                    preview_open.set(false);
                                }
                            })
                    },
                ))
                .child(when(
                    move || preview_available.get(),
                    move || {
                        style::icon_action("eye")
                            .accessibility_label(move || {
                                Some(
                                    copy.with(|i18n| {
                                        i18n.borrow_mut().tr(MessageId::FileShowPreview, &[])
                                    })
                                    .into(),
                                )
                            })
                            .selected(move || showing_preview.get())
                            .disabled(move || composing.get() || !current())
                            .on_press(move || {
                                if preview_available.get_untracked()
                                    && !composing.get_untracked()
                                    && current()
                                {
                                    preview_kind.set(preview_for(
                                        row.get().file.as_path(),
                                        detected.get().is_some(),
                                    ));
                                    preview_open.set(true);
                                }
                            })
                    },
                ))
                .child(
                    button(
                        octarium_i18n::message::UiText::message(MessageId::FileSave),
                        EditorAction::Save,
                    )
                    .disabled(move || {
                        composing.get() || !row.get().dirty || row.get().saving || !current()
                    }),
                )
                .child(
                    button(
                        UiText::message(MessageId::FileCheckDisk),
                        EditorAction::CheckDisk,
                    )
                    .disabled(move || composing.get() || row.get().saving || !current()),
                )
                .child(
                    button(
                        UiText::message(MessageId::FileRetryOpen),
                        EditorAction::RetryLoad,
                    )
                    .disabled(move || {
                        composing.get() || row.get().editable || row.get().saving || !current()
                    }),
                )
                .child(
                    button(
                        octarium_i18n::message::UiText::message(MessageId::FileClose),
                        EditorAction::Close,
                    )
                    .disabled(move || composing.get() || !current()),
                )
        }))
        .children(modern.then(|| {
            body::mode_bar(
                body::Mode {
                    row,
                    composing,
                    showing_preview,
                    preview_available,
                    preview_open,
                    preview_kind,
                    detected,
                    copy,
                },
                current,
                icon,
            )
        }))
        .child(when(
            move || row.get().conflict,
            move || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .child(
                        text(move || {
                            copy.with(|i18n| {
                                i18n.borrow_mut().tr(MessageId::FileConflictPrompt, &[])
                            })
                        })
                        .modern_secondary(),
                    )
                    .gap(px(space::SM))
                    .child(button(
                        octarium_i18n::message::UiText::message(MessageId::FileReload),
                        EditorAction::ReloadConflict,
                    ))
                    .child(button(
                        octarium_i18n::message::UiText::message(MessageId::FileOverwrite),
                        EditorAction::OverwriteConflict,
                    ))
            },
        ))
        .child(when(
            move || row.get().deleted,
            move || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(space::SM))
                    .child(
                        text(move || {
                            copy.with(|i18n| {
                                i18n.borrow_mut().tr(MessageId::FileDeletedPrompt, &[])
                            })
                        })
                        .modern_secondary(),
                    )
                    .child(button(
                        UiText::message(MessageId::FileRecreate),
                        EditorAction::Recreate,
                    ))
            },
        ))
        .child(when(
            move || row.get().close_requested,
            move || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(space::SM))
                    .child(
                        text(move || {
                            copy.with(|i18n| i18n.borrow_mut().tr(MessageId::FileClosePrompt, &[]))
                        })
                        .modern_secondary(),
                    )
                    .child(button(
                        UiText::message(MessageId::FileSaveAndClose),
                        EditorAction::SaveAndClose,
                    ))
                    .child(button(
                        octarium_i18n::message::UiText::message(MessageId::FileDiscardAndClose),
                        EditorAction::DiscardAndClose,
                    ))
                    .child(button(
                        UiText::message(MessageId::FileKeepOpen),
                        EditorAction::CancelClose,
                    ))
            },
        ))
        .child(
            octarium_ui_theme::style::quiet_scroll()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .style_when(move || !showing_preview.get(), |style| style.hidden())
                .child(
                    view().items_center().w_full().min_w(px(0.0)).child(
                        view()
                            .w_full()
                            .max_w(px(dimension::READING_MAX))
                            .p(px(space::LG))
                            .min_w(px(0.0))
                            .child(when(
                                move || showing_preview.get(),
                                move || preview::preview(local, preview_kind, detected),
                            )),
                    ),
                ),
        )
        .child({
            let editor = editor();
            let editor = if let Some(reference) = editor_ref {
                editor.component_ref(&reference)
            } else {
                editor
            };
            let source = editor
                .on_focus(move || {
                    if let Some(focused) = focused {
                        focused.set(true);
                    }
                })
                .on_blur(move || {
                    if let Some(focused) = focused {
                        focused.set(false);
                    }
                })
                .language(move || detected.get().map(SharedString::from))
                .read_only(move || !row.get().editable || independent && !current())
                .default_value(move || SharedString::from(local.get_untracked()))
                .font_family(move || Some(SharedString::from("monospace")))
                .accessibility_label(move || {
                    Some(SharedString::from(copy.with(|i18n| {
                        i18n.borrow_mut().render(
                            &UiText::message(MessageId::FileContentsPath)
                                .with_arg("path", UiValue::Text(row.get().file.to_string())),
                        )
                    })))
                })
                .on_change(move |text: &SharedString| {
                    let text = text.to_string();
                    eprintln!("[probe] on_change {:?}", text);
                    let document = row.get_untracked();
                    if independent && (!document.editable || !admitted()) {
                        return;
                    }
                    let result = owner
                        .get_untracked()
                        .filter(|owner| owner.workspace() == &document.workspace)
                        .ok_or_else(|| UiText::message(MessageId::ShellWorkspaceUnavailable))
                        .and_then(|owner| {
                            owner
                                .edit(document.file, document.incarnation, text.clone())
                                .map_err(UiText::verbatim)
                        });
                    // Never overwrite a user's text with an older worker snapshot.
                    local.set(text);
                    controlled.set(None);
                    match result {
                        Ok(version) => {
                            pending.set(Some(version));
                            error.set(None);
                        }
                        Err(message) => error.set(Some(message)),
                    }
                })
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .py(px(dimension::FILE_SOURCE_INSET_Y))
                .pl(px(dimension::FILE_MODE_INSET_X))
                .pr(px(dimension::FILE_SOURCE_END));
            view()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .style_when(move || showing_preview.get(), |style| style.hidden())
                .on_layout(move |bounds: &Bounds<Points>| {
                    let ready = bounds.size.width.0 > 0.0 && bounds.size.height.0 > 0.0;
                    if ready {
                        // The nested editor receives its viewport layout later in this batch.
                        after_answer(move || source_laid_out.set(true));
                    } else {
                        source_laid_out.set(false);
                    }
                })
                .child(source)
        })
        .children((!modern).then(|| {
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(space::SM))
                .border_t(px(dimension::BORDER))
                .border_color(style::color(ColorRole::SoftBorder))
                .py(px(space::SM))
                .child(
                    text(move || detected.get().unwrap_or_default())
                        .modern_secondary()
                        .flex_1(),
                )
                .child(
                    text(move || {
                        copy.with(|i18n| {
                            i18n.borrow_mut()
                                .tr(status_key(&row.get(), pending.get().is_some()), &[])
                        })
                    })
                    .modern_secondary(),
                )
                .child(
                    text(move || {
                        copy.with(|i18n| {
                            i18n.borrow_mut().tr(
                                if showing_preview.get() {
                                    MessageId::FilePreviewReadOnly
                                } else if row.get().editable {
                                    MessageId::FileSourceEditable
                                } else {
                                    MessageId::FileSourceReadOnly
                                },
                                &[],
                            )
                        })
                    })
                    .modern_secondary(),
                )
        }))
}

/// Project the actor's flags into typed copy; the actor's English status string
/// is diagnostic data, never a user-facing localization key.
fn status_key(document: &DocumentView, pending: bool) -> MessageId {
    if document.saving {
        MessageId::FileStatusSaving
    } else if document.conflict {
        MessageId::FileStatusConflict
    } else if document.deleted {
        MessageId::FileStatusDeleted
    } else if document.error.is_some() {
        MessageId::FileStatusFailed
    } else if pending || document.dirty {
        MessageId::FileStatusDirty
    } else if !document.editable {
        // Noneditable also covers readonly resources and retiring documents;
        // it cannot truthfully be projected as a loading flag.
        MessageId::FileSourceReadOnly
    } else {
        MessageId::FileStatusSaved
    }
}

fn preview_for(path: &Path, detected: bool) -> PreviewKind {
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
    {
        PreviewKind::Markdown
    } else if detected {
        PreviewKind::Code
    } else {
        PreviewKind::Plain
    }
}
