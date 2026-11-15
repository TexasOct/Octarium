//! App-owned navigation intent. Preparing a buffer never selects it. Only a
//! fresh admission followed by the actor's exact activation acknowledgement may
//! publish placement. Superseded, locked, retired or stale preparations are
//! discarded (not replayed); dropping them does not close shared buffers.
use octarium_api::WorkspaceKey;
use octarium_domain::workspace::WorkspaceFileId;
use octarium_i18n::message::{MessageId, UiText};
use octarium_ui_files::{
    browser::FilesScope,
    editor::{ActivationTicket, Editor, EditorAction, EditorIntent, OpenTicket, OpenedFile},
    view::files::Open,
};

use crate::nsh::{
    ui::dock::{
        pane::{Pane, PaneItem},
        tree::LeafId,
    },
    window::ViewState,
};

pub(super) struct Navigation {
    origin: LeafId,
    restoring: bool,
    revision: u64,
    scope: FilesScope,
    editor: Editor,
    stage: Stage,
}
enum Stage {
    Observed,
    Preparing(OpenTicket),
    Activating {
        ticket: ActivationTicket,
        target: LeafId,
        opened: OpenedFile,
    },
}
impl ViewState {
    pub(crate) fn file_editor(&self, workspace: &WorkspaceKey) -> Option<Editor> {
        #[cfg(test)]
        if let Some(editor) = self.fixture_editors.borrow().get(workspace) {
            return Some(editor.clone());
        }
        self.connection.as_ref()?.editor(workspace)
    }
    pub(crate) fn cancel_file_preparation(&self) {
        self.terminal_focus_request.set(None);
        if !self.file_activating.get_untracked() {
            self.file_navigation.borrow_mut().take();
        }
    }
    pub(crate) fn files_open_callback(&self) -> Open {
        let opening = self.clone();
        std::rc::Rc::new(move |scope, file| opening.active().open_file_intent(scope, file))
    }
    fn fresh_file_origin(&self, nav: &Navigation) -> bool {
        !self.navigation_blocked()
            && self.model.with_untracked(|m| {
                m.selected.as_ref() == Some(&nav.scope.workspace) && m.request == nav.scope.request
            })
            && self.topology.with_untracked(|t| {
                t.contains(nav.origin) && (nav.restoring || t.active == nav.origin)
            })
            && !self.for_leaf(nav.origin.0).leaf_close_locked()
            && self
                .for_leaf(nav.origin.0)
                .selection_revision
                .get_untracked()
                == nav.revision
            && nav.editor.view().scope.as_ref() == Some(&nav.scope)
    }
    fn file_error(&self, error: String) {
        self.model.update(|m| m.error = Some(error));
    }
    fn open_file_intent(&self, scope: FilesScope, file: WorkspaceFileId) -> Result<(), UiText> {
        if self.navigation_blocked() {
            return Err(UiText::message(MessageId::ShellFinishComposing));
        }
        if !self.model.with_untracked(|m| {
            m.selected.as_ref() == Some(&scope.workspace) && m.request == scope.request
        }) {
            return Err(UiText::message(MessageId::ShellFilesUnavailable));
        }
        // Pure custody admission occurs BEFORE even a prepare command. This
        // checks all same-workspace editor source owners, not its global RECT.
        if Pane::new(self)
            .plan_navigation(PaneItem::File(file.clone()))
            .is_none()
        {
            return Err(UiText::message(MessageId::ShellFilesUnavailable));
        }
        let editor = self
            .file_editor(&scope.workspace)
            .ok_or_else(|| UiText::message(MessageId::ShellEditorUnavailable))?;
        if editor.view().scope.as_ref() != Some(&scope) {
            return Err(UiText::message(MessageId::ShellFilesUnavailable));
        }
        let ticket = editor
            .prepare_open(scope.clone(), file)
            .map_err(UiText::verbatim)?;
        *self.file_navigation.borrow_mut() = Some(Navigation {
            origin: self.leaf_id(),
            restoring: false,
            revision: self.selection_revision.get_untracked(),
            scope,
            editor,
            stage: Stage::Preparing(ticket),
        });
        Ok(())
    }
    pub(crate) fn select_file(&self, file: WorkspaceFileId) {
        if Pane::new(self)
            .plan_navigation(PaneItem::File(file.clone()))
            .is_none()
        {
            return;
        }
        let Some(workspace) = self.model.with_untracked(|m| m.selected.clone()) else {
            return;
        };
        let Some(editor) = self.file_editor(&workspace) else {
            return;
        };
        let view = editor.view();
        let Some(scope) = view.scope else {
            return;
        };
        self.activate();
        let Some(document) = view.documents.iter().find(|d| d.file == file) else {
            // Restored tabs are logical until first selected. Preparing here uses
            // the same authority/activation transaction as opening from Files.
            let _ = self.open_file_intent(scope, file);
            return;
        };
        let mut nav = Navigation {
            origin: self.leaf_id(),
            restoring: false,
            revision: self.selection_revision.get_untracked(),
            scope,
            editor,
            // A completed observed document needs no resolution or alias guess.
            stage: Stage::Observed,
        };
        let opened = OpenedFile {
            file,
            incarnation: document.incarnation,
        };
        self.activate();
        if self.begin_file_activation(&mut nav, opened, false) {
            *self.file_navigation.borrow_mut() = Some(nav);
        }
    }
    /// Restore only a selected logical tab. The normal actor receipt and selection
    /// revision checks still apply, but mounting must not steal the active pane.
    pub(super) fn restore_selected_file(&self, scope: FilesScope, file: WorkspaceFileId) {
        if self.file_navigation.borrow().is_some() {
            return;
        }
        if self.open_file_intent(scope, file).is_ok()
            && let Some(nav) = self.file_navigation.borrow_mut().as_mut()
        {
            nav.restoring = true;
        }
    }
    fn begin_file_activation(
        &self,
        nav: &mut Navigation,
        opened: OpenedFile,
        focus_owner: bool,
    ) -> bool {
        if !self.fresh_file_origin(nav) {
            return false;
        }
        let target = if focus_owner && !nav.restoring {
            self.placements.with_untracked(|p| p.resources.iter().find_map(|(r, owner)| {
                (r.workspace == nav.scope.workspace && matches!(&r.identity,
                    crate::nsh::ui::dock::placement::ResourceIdentity::File { file, .. } if file == &opened.file)).then_some(*owner)
            })).unwrap_or(nav.origin)
        } else {
            nav.origin
        };
        let owner = self.for_leaf(target.0);
        if Pane::new(&owner)
            .plan_navigation(PaneItem::File(opened.file.clone()))
            .is_none()
        {
            return false;
        }
        let view = nav.editor.view();
        if !view
            .documents
            .iter()
            .any(|d| d.file == opened.file && d.incarnation == opened.incarnation)
        {
            return false;
        }
        match nav.editor.activate_observed(EditorIntent {
            scope: nav.scope.clone(),
            file: opened.file.clone(),
            incarnation: opened.incarnation,
            action: EditorAction::Activate,
        }) {
            Ok(ticket) => {
                // The short reservation prevents close/navigation/retirement
                // between actor admission and acknowledgement. No placement is
                // published from enqueue success alone.
                self.file_activating.set(true);
                nav.stage = Stage::Activating {
                    ticket,
                    target,
                    opened,
                };
                true
            }
            Err(error) => {
                self.file_error(error);
                false
            }
        }
    }
    pub(super) fn poll_file_navigation(&self) {
        let Some(mut nav) = self.file_navigation.borrow_mut().take() else {
            return;
        };
        match &nav.stage {
            Stage::Observed => (),
            Stage::Preparing(ticket) => {
                let Some(receipt) = ticket.receipt() else {
                    if self.fresh_file_origin(&nav) {
                        *self.file_navigation.borrow_mut() = Some(nav);
                    }
                    return;
                };
                if receipt.scope != nav.scope
                    || receipt.token != ticket.token
                    || receipt.requested != ticket.requested
                {
                    return;
                }
                match receipt.result {
                    Ok(opened) => {
                        if self.begin_file_activation(&mut nav, opened, true) {
                            *self.file_navigation.borrow_mut() = Some(nav);
                        }
                    }
                    Err(error) if self.fresh_file_origin(&nav) => self.file_error(error),
                    Err(_) => (),
                }
            }
            Stage::Activating {
                ticket,
                target,
                opened,
            } => {
                let Some(result) = ticket.result() else {
                    *self.file_navigation.borrow_mut() = Some(nav);
                    return;
                };
                self.file_activating.set(false);
                match result {
                    Ok(()) if self.fresh_file_origin(&nav) => {
                        let view = nav.editor.view();
                        if view.active.as_ref() == Some(&opened.file)
                            && view.documents.iter().any(|d| {
                                d.file == opened.file && d.incarnation == opened.incarnation
                            })
                        {
                            let owner = self.for_leaf(target.0);
                            if let Some(plan) = Pane::new(&owner)
                                .plan_navigation(PaneItem::File(opened.file.clone()))
                            {
                                if nav.restoring {
                                    nsh_core::prelude::batch(|| {
                                        self.placements.set(plan);
                                        owner.session_surface.set(false);
                                    });
                                } else {
                                    Pane::new(&owner).publish_navigation(plan);
                                }
                            }
                        }
                    }
                    Ok(()) => (),
                    Err(error) => self.file_error(error),
                }
            }
        }
    }
}
