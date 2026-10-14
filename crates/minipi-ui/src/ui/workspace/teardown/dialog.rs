//! Root modal for captured dirty files in an explicit removal operation.
use super::RemovalFileDecisionKey;
use crate::i18n::message::MessageId;
use crate::ui::app::AppView;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::{Context, ParentElement as _, Window};
use std::{cell::Cell, rc::Rc};

pub(in crate::ui) struct FileRemovalDialog {
    key: RemovalFileDecisionKey,
    accepted: Rc<Cell<bool>>,
}

impl AppView {
    fn cancel_file_removal_dialog(&mut self, key: &RemovalFileDecisionKey, cx: &mut Context<Self>) {
        if let Some(state) = self.workspace.workspace_teardown.as_mut()
            && !state.committed
            && state.revision == key.operation_revision
            && state.file_owners.iter().any(|(workspace, surface)| {
                *workspace == key.workspace && surface.entity_id() == key.surface
            })
        {
            state.cancelling = true;
            state.error = None;
            cx.notify();
        }
    }

    pub(in crate::ui) fn sync_workspace_removal_file_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace.removal_file_dialog.is_some() {
            if window.has_active_dialog(cx) {
                return;
            }
            let dialog = self
                .workspace
                .removal_file_dialog
                .take()
                .expect("captured modal");
            if !dialog.accepted.get() {
                // Root's programmatic close does not invoke on_close.
                self.cancel_file_removal_dialog(&dialog.key, cx);
                return;
            }
        }
        let Some(key) = self.removal_file_decision(cx) else {
            return;
        };
        if window.has_active_dialog(cx) {
            return;
        }
        let accepted = Rc::new(Cell::new(false));
        self.workspace.removal_file_dialog = Some(FileRemovalDialog {
            key: key.clone(),
            accepted: accepted.clone(),
        });
        let weak = cx.weak_entity();
        let title = self.locale.i18n.tr(MessageId::FileClose, &[]);
        let description = self.locale.i18n.tr(MessageId::FileClosePrompt, &[]);
        let save = self.locale.i18n.tr(MessageId::FileSaveAction, &[]);
        let discard = self.locale.i18n.tr(MessageId::FileDiscard, &[]);
        let cancel = self.locale.i18n.tr(MessageId::FileCancel, &[]);
        let file_path = crate::workspaces::service::registered_target(
            &key.workspace.workspace,
            &self.saved.metadata.workspaces,
            &self.saved.metadata.projects,
        )
        .map(|(_, project)| project.id.as_path().join(key.file.as_path()))
        .unwrap_or_else(|| key.file.as_path().to_path_buf());
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let save_key = key.clone();
            let save_weak = weak.clone();
            let save_accepted = accepted.clone();
            let discard_key = key.clone();
            let discard_weak = weak.clone();
            let discard_accepted = accepted.clone();
            let cancel_key = key.clone();
            let cancel_weak = weak.clone();
            let cancel_accepted = accepted.clone();
            let close_key = key.clone();
            let close_weak = weak.clone();
            let close_accepted = accepted.clone();
            dialog
                .confirm()
                .title(title.clone())
                .description(description.clone())
                .child(file_path.display().to_string())
                .child(
                    Button::new("workspace-removal-file-discard")
                        .danger()
                        .label(discard.clone())
                        .on_click(move |_, window, cx| {
                            if discard_accepted.get() {
                                return;
                            }
                            let applied = discard_weak
                                .update(cx, |view, cx| {
                                    view.decide_workspace_removal_file(
                                        &discard_key,
                                        crate::files::CloseDecision::Discard,
                                        window,
                                        cx,
                                    )
                                })
                                .unwrap_or(false);
                            if applied {
                                discard_accepted.set(true);
                                window.close_dialog(cx);
                            }
                        }),
                )
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(save.clone())
                        .cancel_text(cancel.clone())
                        .show_cancel(true),
                )
                .on_ok(move |_, window, cx| {
                    if save_accepted.get() {
                        return false;
                    }
                    let applied = save_weak
                        .update(cx, |view, cx| {
                            view.decide_workspace_removal_file(
                                &save_key,
                                crate::files::CloseDecision::Save,
                                window,
                                cx,
                            )
                        })
                        .unwrap_or(false);
                    if applied {
                        save_accepted.set(true);
                    }
                    applied
                })
                .on_cancel(move |_, _, cx| {
                    if !cancel_accepted.replace(true) {
                        let _ = cancel_weak.update(cx, |view, cx| {
                            view.cancel_file_removal_dialog(&cancel_key, cx)
                        });
                    }
                    true
                })
                .on_close(move |_, _, cx| {
                    if !close_accepted.replace(true) {
                        let _ = close_weak.update(cx, |view, cx| {
                            view.cancel_file_removal_dialog(&close_key, cx)
                        });
                    }
                })
        });
    }
}
