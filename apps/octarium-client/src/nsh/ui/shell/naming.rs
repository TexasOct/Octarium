//! Window placement for the shared naming dialog.
use std::rc::Rc;

use nsh_core::prelude::*;
use octarium_i18n::message::MessageId;
use octarium_ui_surface::naming::{InlineNamingOptions, NamingForm, inline_naming, naming_dialog};
use octarium_ui_theme::style::ColorRole;

use crate::nsh::window::{
    ViewState,
    rename::{NameError, Phase, Target},
};

#[cfg(test)]
mod tests;

pub(crate) fn naming(
    state: ViewState,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let current = state.naming;
    // Presentation identity, not just visibility, owns callbacks. A batched
    // hide/resume must replace the old native subtree without losing custody.
    each(
        move || {
            current.with(|n| {
                n.as_ref()
                    .filter(|n| n.visible.get())
                    .map(|n| n.token.clone())
                    .into_iter()
                    .collect::<Vec<_>>()
            })
        },
        Rc::as_ptr,
        move |_, _| {
            let Some(naming) = current.get_untracked() else {
                return view().into_element();
            };
            let value = naming.value;
            let composing = naming.composing;
            let phase = naming.phase;
            let model = state.model;
            let target = naming.capture.clone();
            let title = match &target {
                Target::Project(_) => MessageId::NavigatorRenameProject,
                Target::Workspace(_) => MessageId::NavigatorRenameWorkspace,
                Target::Session(_) => MessageId::NavigatorRenameSession,
            };
            let current_target = target.clone();
            let available = computed(move || model.with(|m| current_target.current(m)));
            let validation =
                computed(move || model.with(|m| target.validate(m, value.get().trim())));
            let valid = computed(move || validation.get().is_ok());
            let submitted_invalid_name = signal(false);
            let busy = computed(move || {
                matches!(
                    phase.get(),
                    Some(Phase::Pending | Phase::Unknown(_) | Phase::Completed)
                )
            });
            let guarded = state.clone();
            let token = naming.token.clone();
            let enter = state.clone();
            let cancel = state.clone();
            let check = state.clone();
            let tr = move |id| copy.with(|i| i.borrow_mut().tr(id, &[]));
            naming_dialog(
                NamingForm {
                    value,
                    composing,
                    title: Rc::new(move || tr(title)),
                    confirm_label: Rc::new(move || tr(MessageId::NavigatorSave)),
                    dismiss_label: Rc::new(move || {
                        tr(if busy.get() {
                            MessageId::NoticeDismiss
                        } else {
                            MessageId::NavigatorCancel
                        })
                    }),
                    check_label: Rc::new(move || tr(MessageId::NavigatorRenameCheckResult)),
                    editable: computed(move || !busy.get() && available.get()),
                    confirmable: computed(move || {
                        !composing.get() && !busy.get() && valid.get() && available.get()
                    }),
                    cancellable: computed(move || !composing.get()),
                    check_visible: computed(move || matches!(phase.get(), Some(Phase::Unknown(_)))),
                    check_enabled: computed(move || !composing.get()),
                    current: Rc::new(move || guarded.name_is_current(&token)),
                    changed: Rc::new(move |text| {
                        batch(|| {
                            if value.get_untracked() != text {
                                submitted_invalid_name.set(false);
                            }
                            value.set(text);
                            if matches!(phase.get_untracked(), Some(Phase::Failed(_))) {
                                phase.set(None);
                            }
                        });
                    }),
                    confirm: Rc::new(move || {
                        if composing.get_untracked()
                            || busy.get_untracked()
                            || !available.get_untracked()
                        {
                            return;
                        }
                        if valid.get_untracked() {
                            enter.confirm_name();
                        } else {
                            submitted_invalid_name.set(true);
                        }
                    }),
                    dismiss: Rc::new(move || cancel.cancel_name()),
                    check: Rc::new(move || check.check_name()),
                    status: Rc::new(move || {
                        let (message, role) = match phase.get() {
                            Some(Phase::Pending) => {
                                (MessageId::NavigatorRenamePending, ColorRole::Muted)
                            }
                            Some(Phase::Unknown(_)) => {
                                (MessageId::NavigatorRenameUnknown, ColorRole::Warning)
                            }
                            _ if !available.get() => {
                                (MessageId::NavigatorRenameUnavailable, ColorRole::Muted)
                            }
                            Some(Phase::Failed(_)) => {
                                (MessageId::NavigatorRenameFailed, ColorRole::Danger)
                            }
                            _ if submitted_invalid_name.get() && !composing.get() => {
                                let message = match validation.get() {
                                    Ok(()) => return (String::new(), ColorRole::Muted),
                                    Err(NameError::Duplicate) => {
                                        MessageId::NavigatorRenameDuplicate
                                    }
                                    Err(NameError::Unavailable) => {
                                        MessageId::NavigatorRenameUnavailable
                                    }
                                    Err(NameError::Invalid) => {
                                        let value = value.get();
                                        let name = value.trim();
                                        if name.is_empty() {
                                            MessageId::NavigatorRenameEmpty
                                        } else if name.chars().any(char::is_control) {
                                            MessageId::NavigatorRenameInvalid
                                        } else {
                                            MessageId::NavigatorRenameTooLong
                                        }
                                    }
                                };
                                (message, ColorRole::Danger)
                            }
                            _ => return (String::new(), ColorRole::Muted),
                        };
                        (tr(message), role)
                    }),
                },
                move || tr(MessageId::NavigatorRenameNewName),
            )
            .into_element()
        },
    )
}

pub(crate) fn inline_file_create(
    state: ViewState,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> octarium_ui_files::view::files::InlineCreate {
    octarium_ui_files::view::files::InlineCreate(Rc::new(move |anchor| {
        use octarium_ui_files::{FilesTreePath, TreeProjectionKey};
        let files = state.file_naming;
        let create_state = state.clone();
        let model = state.model;
        let depth = anchor.as_ref().map_or(0, |(_, _, depth)| *depth);
        each(
            move || {
                files.with(|f| {
                    f.as_ref()
                        .filter(|f| {
                            if !f.visible.get() {
                                return false;
                            }
                            let (scope, key) = f.anchor();
                            if let Some((row_scope, row_key, _)) = &anchor {
                                return scope == row_scope && key == row_key;
                            }
                            // Root and retained results with no visible parent have a
                            // home above the tree rather than disappearing.
                            model.with(|m| {
                                fn contains(
                                    item: &octarium_ui_files::TreeProjectionItem,
                                    key: &TreeProjectionKey,
                                ) -> bool {
                                    &item.key == key
                                        || (item.expanded
                                            && item.children.iter().any(|c| contains(c, key)))
                                }
                                *key == TreeProjectionKey::Node(FilesTreePath::Root)
                                    || m.files.scope.as_ref() != Some(scope)
                                    || m.files.tree.as_ref().is_none_or(|root| {
                                        !root.children.iter().any(|item| contains(item, key))
                                    })
                            })
                        })
                        .map(|f| f.token.clone())
                        .into_iter()
                        .collect::<Vec<_>>()
                })
            },
            Rc::as_ptr,
            move |_, _| {
                let Some(file) = files.get_untracked() else {
                    return view().into_element();
                };
                file_form(create_state.clone(), file, depth, copy).into_element()
            },
        )
        .into_element()
    }))
}

fn file_form(
    state: ViewState,
    file: crate::nsh::window::files::create::Naming,
    depth: usize,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let composing = file.composing;
    let editable = file.editable();
    let value = file.value;
    let guarded = state.clone();
    let token = file.token.clone();
    let confirm = state.clone();
    let dismiss = state.clone();
    let check = state.clone();
    let check_visible = file.check_visible();
    let check_enabled = file.check_enabled();
    let status = file.clone();
    let directory = file.kind() == octarium_ui_files::view::files::FileCreateKind::Directory;
    let tr = move |id| copy.with(|i| i.borrow_mut().tr(id, &[]));
    let create_copy = octarium_ui_files::view::files::create_copy(file.kind());
    inline_naming(
        NamingForm {
            value,
            composing,
            title: Rc::new(move || tr(create_copy.title)),
            confirm_label: Rc::new(move || tr(MessageId::FileCreateConfirm)),
            dismiss_label: Rc::new(move || tr(MessageId::NoticeDismiss)),
            check_label: Rc::new(move || tr(MessageId::NavigatorRenameCheck)),
            editable,
            confirmable: computed(move || {
                octarium_ui_files::view::new_file::can_confirm(
                    editable.get(),
                    composing.get(),
                    &value.get(),
                )
            }),
            cancellable: computed(move || !composing.get()),
            check_visible,
            check_enabled,
            current: Rc::new(move || guarded.file_name_is_current(&token)),
            changed: Rc::new(move |text| value.set(text)),
            confirm: Rc::new(move || confirm.submit_inline_file_name()),
            dismiss: Rc::new(move || dismiss.dismiss_file_name()),
            check: Rc::new(move || check.check_file_receipt()),
            status: Rc::new(move || status.status(copy)),
        },
        move || tr(create_copy.placeholder),
        if directory {
            "folder-plus"
        } else {
            "file-plus"
        },
        InlineNamingOptions {
            depth,
            select_end: None,
        },
    )
}

pub(crate) fn inline_file_rename(
    state: ViewState,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> octarium_ui_files::view::files::InlineRename {
    use crate::nsh::window::files::mutate::FileMutation;

    let active_signal = state.file_mutation;
    let active = Rc::new(
        move |scope: &octarium_ui_files::browser::FilesScope,
              key: &octarium_ui_files::TreeProjectionKey| {
            active_signal.with(|mutation| {
                matches!(
                    mutation.as_ref(),
                    Some(FileMutation::Rename {
                        scope: target_scope,
                        key: target_key,
                        ..
                    }) if target_scope == scope && target_key == key
                )
            })
        },
    );
    let slot_state = state;
    let slot = Rc::new(
        move |scope: octarium_ui_files::browser::FilesScope,
              key: octarium_ui_files::TreeProjectionKey,
              depth: usize| {
            let current = slot_state.file_mutation;
            let form_state = slot_state.clone();
            each(
                move || {
                    current.with(|mutation| match mutation.as_ref() {
                        Some(FileMutation::Rename {
                            token,
                            scope: target_scope,
                            key: target_key,
                            ..
                        }) if target_scope == &scope && target_key == &key => {
                            vec![token.clone()]
                        }
                        _ => Vec::new(),
                    })
                },
                Rc::as_ptr,
                move |_, _| {
                    let Some(FileMutation::Rename {
                        token,
                        is_directory,
                        current_name,
                        value,
                        composing,
                        pending,
                        error,
                        ..
                    }) = current.get_untracked()
                    else {
                        return view().into_element();
                    };
                    let tr = move |id| copy.with(|i| i.borrow_mut().tr(id, &[]));
                    let guarded = form_state.clone();
                    let enter = form_state.clone();
                    let cancel = form_state.clone();
                    let unchanged_name = current_name.clone();
                    let valid = computed(move || {
                        octarium_ui_files::view::files::RenameDraft {
                            current: &unchanged_name,
                            candidate: &value.get(),
                        }
                        .confirmable()
                    });
                    let select_end = Some(octarium_ui_files::view::files::rename_caret_end(
                        &current_name,
                        is_directory,
                    ));
                    inline_naming(
                        NamingForm {
                            value,
                            composing,
                            title: Rc::new(move || tr(MessageId::FileResourceRename)),
                            confirm_label: Rc::new(move || tr(MessageId::NavigatorSave)),
                            dismiss_label: Rc::new(move || tr(MessageId::NoticeDismiss)),
                            check_label: Rc::new(move || tr(MessageId::NavigatorRenameCheck)),
                            editable: computed(move || !pending.get()),
                            confirmable: computed(move || {
                                !composing.get() && !pending.get() && valid.get()
                            }),
                            cancellable: computed(move || !composing.get() && !pending.get()),
                            check_visible: computed(|| false),
                            check_enabled: computed(|| false),
                            current: Rc::new(move || guarded.file_mutation_is_current(&token)),
                            changed: Rc::new(move |next| {
                                batch(|| {
                                    value.set(next);
                                    if error.get_untracked().is_some() {
                                        error.set(None);
                                    }
                                });
                            }),
                            confirm: Rc::new(move || enter.confirm_file_rename()),
                            dismiss: Rc::new(move || cancel.dismiss_file_mutation()),
                            check: Rc::new(|| {}),
                            status: Rc::new(move || {
                                let draft = octarium_ui_files::view::files::RenameDraft {
                                    current: &current_name,
                                    candidate: &value.get(),
                                };
                                match draft.status(pending.get(), error.get().as_deref()) {
                                    octarium_ui_files::view::files::RenameStatus::Pending => {
                                        (tr(MessageId::FileResourceRenamePending), ColorRole::Muted)
                                    }
                                    octarium_ui_files::view::files::RenameStatus::Failed(
                                        reason,
                                    ) => (
                                        copy.with(|i| {
                                            i.borrow_mut().tr(
                                                MessageId::FileResourceRenameFailed,
                                                &[(
                                                    "reason",
                                                    octarium_i18n::message::UiValue::Text(reason),
                                                )],
                                            )
                                        }),
                                        ColorRole::Danger,
                                    ),
                                    octarium_ui_files::view::files::RenameStatus::Invalid => {
                                        (tr(MessageId::FileCreateInvalid), ColorRole::Danger)
                                    }
                                    octarium_ui_files::view::files::RenameStatus::Idle => {
                                        (String::new(), ColorRole::Muted)
                                    }
                                }
                            }),
                        },
                        move || tr(MessageId::NavigatorRenameNewName),
                        if is_directory { "folder" } else { "file" },
                        InlineNamingOptions { depth, select_end },
                    )
                    .into_element()
                },
            )
            .into_element()
        },
    );
    octarium_ui_files::view::files::InlineRename { active, slot }
}

pub(crate) fn file_mutation_dialogs(
    state: ViewState,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    use crate::nsh::window::files::mutate::FileMutation;

    let current = state.file_mutation;
    each(
        move || {
            current.with(|mutation| match mutation.as_ref() {
                Some(FileMutation::Delete { token, .. }) => vec![token.clone()],
                _ => Vec::new(),
            })
        },
        Rc::as_ptr,
        move |_, _| {
            let Some(FileMutation::Delete {
                token,
                entry_name,
                is_directory,
                pending,
                error,
                ..
            }) = current.get_untracked()
            else {
                return view().into_element();
            };
            use octarium_ui_theme::style;

            let tr = move |id| copy.with(|i| i.borrow_mut().tr(id, &[]));
            let delete_copy = octarium_ui_files::view::files::delete_copy(is_directory);
            let title_id = delete_copy.title;
            let confirm_id = delete_copy.confirm;
            let guarded = state.clone();
            let dismiss_state = state.clone();
            let confirm_state = state.clone();
            let escape_state = state.clone();
            let escape_token = token.clone();
            effect(move || {
                if !pending.get() {
                    let escape_state = escape_state.clone();
                    let escape_token = escape_token.clone();
                    on_key_with(
                        "escape",
                        KeyOptions {
                            when: nsh_core::keymap::When::Always,
                            repeat: false,
                            pass_through: false,
                            ..Default::default()
                        },
                        move |_| {
                            if escape_state.file_mutation_is_current(&escape_token)
                                && !pending.get_untracked()
                            {
                                escape_state.dismiss_file_mutation();
                            }
                        },
                    );
                }
            });

            let status_line = when(
                move || pending.get() || error.get().is_some(),
                move || {
                    text(move || {
                        match octarium_ui_files::view::files::delete_status(
                            pending.get(),
                            error.get().as_deref(),
                        ) {
                            octarium_ui_files::view::files::DeleteStatus::Pending => {
                                tr(MessageId::FileResourceDeletePending)
                            }
                            octarium_ui_files::view::files::DeleteStatus::Failed(reason) => copy
                                .with(|i| {
                                    i.borrow_mut().tr(
                                        MessageId::FileResourceDeleteFailed,
                                        &[(
                                            "reason",
                                            octarium_i18n::message::UiValue::Text(reason),
                                        )],
                                    )
                                }),
                            octarium_ui_files::view::files::DeleteStatus::Idle => String::new(),
                        }
                    })
                    .text_color(style::color(if pending.get() {
                        ColorRole::Muted
                    } else {
                        ColorRole::Danger
                    }))
                },
            )
            .into_element();

            let cancel_token = token.clone();
            let on_cancel = Rc::new(move || {
                if guarded.file_mutation_is_current(&cancel_token) && !pending.get_untracked() {
                    dismiss_state.dismiss_file_mutation();
                }
            });
            let cancel_ref_cb = on_cancel.clone();
            octarium_ui_component::dialog::confirm_dialog(
                55,
                "file-delete-dialog",
                "trash",
                move || tr(title_id),
                {
                    let entry_name = entry_name.clone();
                    move || {
                        copy.with(|i| {
                            i.borrow_mut().tr(
                                confirm_id,
                                &[(
                                    "name",
                                    octarium_i18n::message::UiValue::Text(entry_name.clone()),
                                )],
                            )
                        })
                    }
                },
                move || tr(MessageId::NavigatorCancel),
                move || {
                    tr(if pending.get() {
                        MessageId::FileResourceDeletePending
                    } else {
                        MessageId::FileResourceDelete
                    })
                },
                Some("file-delete-confirm"),
                move || pending.get(),
                Some(status_line),
                move || cancel_ref_cb(),
                move || {
                    confirm_state.confirm_file_delete();
                },
            )
            .into_element()
        },
    )
}
