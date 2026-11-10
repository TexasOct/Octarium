//! Workspace-level text editor. Buffers belong to controller::editor and are
//! keyed independently of sessions. Native input state only bridges pending edits.

#[cfg(test)]
mod tests;
use std::{rc::Rc, time::Duration};

use nsh_base::{ButtonElement, button};
use nsh_core::{
    element::{input, scroll},
    prelude::*,
};

mod preview;
use preview::PreviewKind;

use super::{
    shell::{
        layout::Layout,
        style::{self, ColorRole, ModernStyled, space, typography},
    },
    state::ViewState,
};
use crate::nsh::controller::editor::{
    DocumentView, Editor, EditorAction, EditorIntent, EditorView,
};

pub(crate) fn editor_panel(state: ViewState, layout: Layout) -> impl IntoElement + Styled {
    let snapshot = signal(EditorView::default());
    let owner = signal(None::<Editor>);
    let connection = state.connection.clone();
    let model = state.model;
    let refresh = move || {
        let workspace = model.with_untracked(|model| model.selected.clone());
        let editor = workspace
            .as_ref()
            .and_then(|workspace| connection.as_ref()?.editor(workspace));
        let next = editor.as_ref().map(Editor::view).unwrap_or_default();
        if snapshot.get_untracked() != next {
            snapshot.set(next);
        }
        owner.set(editor);
    };
    refresh();
    set_interval(Duration::from_millis(16), refresh);
    let visible = layout.editor_visible;
    let composing = state.file_composing;
    view().flex_col().flex_1().min_w(px(0.0)).min_h(px(0.0)).h_full()
        .p(px(space::SM)).gap(px(space::SM)).modern_pane()
        .style_when(move || !visible.get(), |style| style.hidden())
        .child(text(move || snapshot.with(|view| view.error.clone().unwrap_or_default()))
            .text_color(style::color(ColorRole::Danger)).modern_type(typography::SECONDARY))
        .child(when(move || snapshot.with(|view| view.documents.is_empty()), || {
            text("Open a file from Files. Editors stay with the workspace when you switch sessions.")
                .modern_secondary()
        }))
        .child(view().flex_row().flex_wrap().gap(px(space::XS)).child(each(
            move || snapshot.get().documents,
            |document| (document.workspace.clone(), document.file.clone(), document.incarnation),
            move |row, _| {
                let dispatch = dispatch(owner, snapshot, composing);
                command_button().accessibility_label(move || Some(format!("Activate {}", row.get().file).into()))
                    .selected(move || snapshot.with(|view| view.active.as_ref() == Some(&row.get().file)))
                    .disabled(move || composing.get() || snapshot.with(|view| view.scope.is_none()))
                    .on_press(move || dispatch(row.get(), EditorAction::Activate))
                    .child(text(move || { let row = row.get(); format!("{}{}", row.file, if row.dirty { " •" } else { "" }) }))
            },
        )))
        .child(each(
            move || snapshot.get().documents,
            |document| (document.workspace.clone(), document.file.clone(), document.incarnation),
            move |row, _| document_panel(row, owner, snapshot, composing),
        ))
}

type Dispatch = Rc<dyn Fn(DocumentView, EditorAction)>;
fn dispatch(
    owner: Signal<Option<Editor>>,
    snapshot: Signal<EditorView>,
    composing: Signal<bool>,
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
            .ok_or_else(|| "Workspace editor unavailable".to_owned())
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
fn document_panel(
    row: ReadSignal<DocumentView>,
    owner: Signal<Option<Editor>>,
    snapshot: Signal<EditorView>,
    composing: Signal<bool>,
) -> impl IntoElement {
    let local = signal(row.get_untracked().text);
    let pending = signal(None::<u64>);
    let error = signal(None::<String>);
    let owns_composition = signal(false);
    let preview_open = signal(false);
    let preview_kind = signal(PreviewKind::Plain);
    // Visibility is style-only: the native input and pending EditAck bridge
    // keep their owner, native selection and local text through preview changes.
    let showing_preview = computed(move || preview_open.get() && !composing.get());
    let current = move || {
        snapshot.with(|view| {
            view.active.as_ref() == Some(&row.get().file)
                && view
                    .scope
                    .as_ref()
                    .is_some_and(|scope| scope.workspace == row.get().workspace)
        })
    };
    let mode_button = move |label: &'static str, kind| {
        command_button()
            .accessibility_label(Some(label.into()))
            .selected(move || showing_preview.get() && preview_kind.get() == kind)
            .disabled(move || composing.get() || !current())
            .on_press(move || {
                if !composing.get_untracked() && current() {
                    preview_kind.set(kind);
                    preview_open.set(true);
                }
            })
            .child(text(label))
    };
    cleanup(move || {
        if owns_composition.get_untracked() {
            composing.set(false);
        }
    });
    effect(move || {
        let document = row.get();
        if !composing.get()
            && pending
                .get_untracked()
                .is_none_or(|version| document.edit_version >= version)
        {
            pending.set(None);
            if local.get_untracked() != document.text {
                local.set(document.text);
            }
        }
    });
    let button = move |label: &'static str, intent| {
        let action = dispatch(owner, snapshot, composing);
        command_button()
            .accessibility_label(Some(label.into()))
            .on_press(move || {
                if !composing.get_untracked() && current() {
                    action(row.get_untracked(), intent);
                }
            })
            .disabled(move || composing.get() || !current())
            .child(text(label))
    };
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .gap(px(space::XS))
        .style_when(
            move || snapshot.with(|view| view.active.as_ref() != Some(&row.get().file)),
            |style| style.hidden(),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(space::SM))
                .border_b(px(1.0))
                .border_color(style::color(ColorRole::SoftBorder))
                .pb(px(space::SM))
                .child(
                    command_button()
                        .accessibility_label(Some("Show source editor".into()))
                        .selected(move || !showing_preview.get())
                        .disabled(move || composing.get() || !current())
                        .on_press(move || {
                            if !composing.get_untracked() && current() {
                                preview_open.set(false);
                            }
                        })
                        .child(text("Source")),
                )
                .child(mode_button("Plain preview", PreviewKind::Plain))
                .child(mode_button("Markdown preview", PreviewKind::Markdown))
                .child(mode_button("Code preview", PreviewKind::Code))
                .child(button("Save file", EditorAction::Save).disabled(move || {
                    composing.get() || !row.get().dirty || row.get().saving || !current()
                }))
                .child(
                    button("Check disk", EditorAction::CheckDisk)
                        .disabled(move || composing.get() || row.get().saving || !current()),
                )
                .child(
                    button("Retry open", EditorAction::RetryLoad).disabled(move || {
                        composing.get() || row.get().editable || row.get().saving || !current()
                    }),
                )
                .child(
                    button("Close file", EditorAction::Close)
                        .disabled(move || composing.get() || !current()),
                ),
        )
        .child(
            text(move || error.get().or_else(|| row.get().error).unwrap_or_default())
                .modern_secondary()
                .text_color(style::color(ColorRole::Danger)),
        )
        .child(when(
            move || row.get().conflict,
            move || {
                view()
                    .flex_row()
                    .gap(px(space::SM))
                    .child(button("Reload from disk", EditorAction::ReloadConflict))
                    .child(button(
                        "Overwrite changed file",
                        EditorAction::OverwriteConflict,
                    ))
            },
        ))
        .child(when(
            move || row.get().deleted,
            move || button("Recreate deleted file", EditorAction::Recreate),
        ))
        .child(when(
            move || row.get().close_requested,
            move || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(space::SM))
                    .child(button("Save and close", EditorAction::SaveAndClose))
                    .child(button(
                        "Discard changes and close",
                        EditorAction::DiscardAndClose,
                    ))
                    .child(button("Keep file open", EditorAction::CancelClose))
            },
        ))
        .child(
            scroll()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .style_when(move || !showing_preview.get(), |style| style.hidden())
                .child(
                    view()
                        .items_center()
                        .w_full()
                        .min_w(px(0.0))
                        // Modern's --reading-width is 52rem; do not revive the
                        // old renderer's fixed reading-column geometry.
                        .child(
                            view()
                                .w_full()
                                .max_w(rems(52.0))
                                .p(px(space::LG))
                                .min_w(px(0.0))
                                .child(when(
                                    move || showing_preview.get(),
                                    move || preview::preview(local, preview_kind),
                                )),
                        ),
                ),
        )
        .child(
            input()
                .style_when(move || showing_preview.get(), |style| style.hidden())
                .on_composition_change(move |event: &Composition| {
                    owns_composition.set(event.composing);
                    composing.set(event.composing);
                })
                .label(move || format!("File contents {}", row.get().file))
                .value(move || local.get())
                .multiline(true)
                .readonly(move || !row.get().editable)
                .on_change(move |text: &str| {
                    let document = row.get_untracked();
                    let result = owner
                        .get_untracked()
                        .filter(|owner| owner.workspace() == &document.workspace)
                        .ok_or_else(|| "Workspace editor unavailable".to_owned())
                        .and_then(|owner| {
                            owner.edit(document.file, document.incarnation, text.to_owned())
                        });
                    // Never overwrite a user's text with an older worker snapshot.
                    local.set(text.to_owned());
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
                .modern_type(typography::CODE),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(space::SM))
                .border_t(px(1.0))
                .border_color(style::color(ColorRole::SoftBorder))
                .py(px(space::SM))
                .child(text(move || row.get().status).modern_secondary().flex_1())
                .child(
                    text(move || {
                        let document = row.get();
                        if document.conflict {
                            "Disk conflict"
                        } else if document.deleted {
                            "Deleted on disk"
                        } else if pending.get().is_some() || document.dirty {
                            "Unsaved changes"
                        } else {
                            "No unsaved changes"
                        }
                    })
                    .modern_secondary(),
                )
                .child(
                    text(move || {
                        if showing_preview.get() {
                            "Read-only preview · links inactive"
                        } else if row.get().editable {
                            "Editable source"
                        } else {
                            "Read-only source"
                        }
                    })
                    .modern_secondary(),
                ),
        )
}

fn command_button() -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .px(px(space::SM))
        .py(px(space::XS))
        .rounded(px(style::shape::CONTROL))
        .text_color(style::color(ColorRole::Muted))
        .modern_type(typography::UI)
        .hover(|style| style.bg(style::color(ColorRole::Raised)))
        .active(|style| style.bg(style::color(ColorRole::Inset)))
        .focus(|style| {
            style
                .border_1()
                .border_color(style::color(ColorRole::Focus))
        })
        .selected_style(|style| {
            style
                .bg(style::color(ColorRole::Inset))
                .text_color(style::color(ColorRole::Text))
        })
        .disabled_style(|style| style.opacity(0.45))
}
