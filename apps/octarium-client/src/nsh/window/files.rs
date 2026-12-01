//! App-owned file navigation, create and recovery custody.
//!
//! Navigation intent: preparing a buffer never selects it. Only a
//! fresh admission followed by the actor's exact activation acknowledgement may
//! publish placement. Superseded, locked, retired or stale preparations are
//! discarded (not replayed); dropping them does not close shared buffers.
pub(crate) mod create;
pub(crate) mod mutate;

use octarium_api::WorkspaceKey;
use octarium_domain::workspace::WorkspaceFileId;
use octarium_i18n::message::{MessageId, UiText, UiValue};
use octarium_ui_files::{
    browser::FilesScope,
    editor::{ActivationTicket, Editor, EditorAction, EditorIntent, OpenTicket, OpenedFile},
    view::{
        editor::{DocumentKey, DocumentLineJump},
        files::Open,
    },
};
use octarium_ui_surface::dock::tiling::LeafId;
use octarium_ui_text::{
    image::ImageRequest,
    markdown::{FileTarget, ImageLoadSink, ImageSourceHost, parse_file_link},
};
use octarium_ui_theme::design::FeedbackLevel;

use crate::nsh::window::{ViewState, pane::item::PaneItem};

pub(super) struct Navigation {
    origin: LeafId,
    restoring: bool,
    link_feedback: Option<super::LinkFeedback>,
    line: Option<usize>,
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
    pub(crate) fn image_source_host(&self, workspace: &WorkspaceKey) -> ImageSourceHost {
        let target = workspace.clone();
        ImageSourceHost::new(
            workspace_image_scope(workspace),
            self.image_load_sink(move || Some(target.clone())),
        )
    }

    pub(crate) fn image_source_host_dynamic(
        &self,
        resolve_workspace: impl Fn() -> Option<WorkspaceKey> + 'static,
    ) -> ImageSourceHost {
        let resolve = std::rc::Rc::new(resolve_workspace);
        let scope_resolve = resolve.clone();
        ImageSourceHost::with_dynamic_scope(
            "",
            std::rc::Rc::new(move || {
                scope_resolve()
                    .as_ref()
                    .map(workspace_image_scope)
                    .unwrap_or_default()
            }),
            self.image_load_sink(move || resolve()),
        )
    }

    fn image_load_sink(
        &self,
        resolve_workspace: impl Fn() -> Option<WorkspaceKey> + 'static,
    ) -> ImageLoadSink {
        let connection = self.connection.clone();
        let model = self.model;
        std::rc::Rc::new(move |src, alt| {
            let connection = connection.clone();
            let workspace = resolve_workspace();
            let src = src.to_owned();
            let alt = alt.to_owned();
            let root = workspace.as_ref().and_then(|workspace| {
                model.with_untracked(|m| {
                    m.workspaces
                        .iter()
                        .find(|row| &row.key == workspace)
                        .map(|row| row.root().to_path_buf())
                })
            });
            Box::pin(async move {
                let Some(connection) = connection else {
                    return Err("Daemon connection is unavailable".to_owned());
                };
                let Some(workspace) = workspace else {
                    return Err("Workspace is unavailable".to_owned());
                };
                let target = parse_file_link(&src)
                    .filter(|target| target.line.is_none() && target.column.is_none())
                    .ok_or_else(|| "Invalid image path".to_owned())?;
                let file = resolve_image_file_id(&target.path, root.as_deref())?;
                let loaded = connection
                    .load_workspace_image(&workspace, &file)
                    .await
                    .map_err(|error| error.to_string())?;
                let label = if alt.trim().is_empty() {
                    loaded
                        .file_id()
                        .as_path()
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default()
                        .to_owned()
                } else {
                    alt
                };
                let mime = mime_for_image_path(loaded.file_id().as_path());
                Ok(ImageRequest::new(loaded.bytes(), mime, label))
            })
        })
    }

    pub(crate) fn file_editor(&self, workspace: &WorkspaceKey) -> Option<Editor> {
        #[cfg(test)]
        if let Some(editor) = self.fixture_editors.borrow().get(workspace) {
            return Some(editor.clone());
        }
        self.connection.as_ref()?.editor(workspace)
    }
    pub(crate) fn cancel_file_preparation(&self) {
        self.terminal_focus_request.set(None);
        self.file_line_jump.set(None);
        if !self.file_activating.get_untracked() {
            self.file_navigation.borrow_mut().take();
        }
    }
    pub(crate) fn files_open_callback(&self) -> Open {
        let opening = self.clone();
        std::rc::Rc::new(move |scope, file| opening.active_content().open_file_intent(scope, file))
    }
    /// Submit from the owning leaf, never whichever window or pane last had focus.
    /// Resolve relative links on the daemon's project root, not the client CWD.
    pub(crate) fn open_file_link(
        &self,
        workspace: &WorkspaceKey,
        target: &FileTarget,
        feedback: Option<super::LinkFeedback>,
    ) -> bool {
        let result = (|| {
            let unavailable = || UiText::message(MessageId::ShellFilesUnavailable);
            if self.navigation_blocked() {
                return Err(UiText::message(MessageId::ShellFinishComposing));
            }
            let path = self
                .model
                .with_untracked(|m| {
                    if m.selected.as_ref() != Some(workspace)
                        || !matches!(m.status, crate::nsh::window::model::Status::Observing)
                    {
                        return None;
                    }
                    if target.path.is_absolute() {
                        return Some(target.path.clone());
                    }
                    let row = m.workspaces.iter().find(|row| &row.key == workspace)?;
                    Some(row.root().join(&target.path))
                })
                .ok_or_else(unavailable)?;
            let file = WorkspaceFileId::from_absolute_path(path).map_err(|_| unavailable())?;
            let scope = self
                .file_editor(workspace)
                .and_then(|editor| editor.view().scope)
                .ok_or_else(unavailable)?;
            self.activate();
            self.open_file_intent(scope, file)?;
            if let Some(nav) = self.file_navigation.borrow_mut().as_mut() {
                nav.link_feedback = feedback.clone();
                nav.line = target.line;
            }
            Ok::<_, UiText>(())
        })();
        if let Err(message) = result
            && let Some(feedback) = feedback
        {
            (feedback)(message, FeedbackLevel::Error);
        }
        // This was a valid file action. Errors never fall through to the clipboard.
        true
    }
    fn fresh_file_origin(&self, nav: &Navigation) -> bool {
        !self.navigation_blocked()
            && self.model.with_untracked(|m| {
                m.selected.as_ref() == Some(&nav.scope.workspace) && m.request == nav.scope.request
            })
            && self.topology.with_untracked(|t| {
                t.contains(nav.origin) && (nav.restoring || t.active() == nav.origin)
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
        if self
            .plan_pane_navigation(PaneItem::File(file.clone()))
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
        self.file_line_jump.set(None);
        *self.file_navigation.borrow_mut() = Some(Navigation {
            origin: self.leaf_id(),
            restoring: false,
            revision: self.selection_revision.get_untracked(),
            scope,
            editor,
            link_feedback: None,
            line: None,
            stage: Stage::Preparing(ticket),
        });
        Ok(())
    }
    pub(crate) fn select_file(&self, file: WorkspaceFileId) {
        if self
            .plan_pane_navigation(PaneItem::File(file.clone()))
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
            link_feedback: None,
            line: None,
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
                    crate::nsh::window::pane::placement::ResourceIdentity::File { file, .. } if file == &opened.file)).then_some(*owner)
            })).unwrap_or(nav.origin)
        } else {
            nav.origin
        };
        let owner = self.for_leaf(target.0);
        if owner
            .plan_pane_navigation(PaneItem::File(opened.file.clone()))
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
                            if let Some(plan) =
                                owner.plan_pane_navigation(PaneItem::File(opened.file.clone()))
                            {
                                if nav.restoring {
                                    nsh_core::prelude::batch(|| {
                                        self.placements.set(plan);
                                        owner.session_surface.set(false);
                                    });
                                } else {
                                    nsh_core::prelude::batch(|| {
                                        owner.publish_pane_navigation(plan);
                                        self.file_opened.update(|seq| *seq += 1);
                                        if let Some(line) = nav.line {
                                            self.file_line_jump.set(Some(DocumentLineJump {
                                                key: DocumentKey {
                                                    workspace: nav.scope.workspace.clone(),
                                                    file: opened.file.clone(),
                                                    incarnation: opened.incarnation,
                                                },
                                                editor: nav.editor.clone(),
                                                scope: nav.scope.clone(),
                                                line,
                                            }));
                                        }
                                    });
                                    if let Some(feedback) = nav.link_feedback
                                        && opened.file.as_path().is_absolute()
                                    {
                                        feedback(
                                            UiText::message(MessageId::FileOutsideWorkspace)
                                                .with_arg(
                                                    "path",
                                                    UiValue::Text(
                                                        opened.file.as_path().display().to_string(),
                                                    ),
                                                ),
                                            FeedbackLevel::Info,
                                        );
                                    }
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

fn workspace_image_scope(workspace: &WorkspaceKey) -> nsh_core::element::SharedString {
    format!(
        "{}:{}",
        workspace.backend.as_str(),
        workspace.workspace.as_str()
    )
    .into()
}

pub(super) fn resolve_image_file_id(
    path: &std::path::Path,
    workspace_root: Option<&std::path::Path>,
) -> Result<WorkspaceFileId, String> {
    if path.is_absolute() {
        return WorkspaceFileId::from_absolute_path(path).map_err(|error| error.to_string());
    }
    if let Ok(relative) = WorkspaceFileId::new(path) {
        return Ok(relative);
    }
    let root = workspace_root.ok_or_else(|| "Workspace root is unavailable".to_owned())?;
    let mut normalized = std::path::PathBuf::new();
    for component in root.join(path).components() {
        match component {
            std::path::Component::ParentDir => {
                if !normalized.pop() {
                    return Err("Invalid image path".to_owned());
                }
            }
            std::path::Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    WorkspaceFileId::from_absolute_path(normalized).map_err(|error| error.to_string())
}

fn mime_for_image_path(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("tif" | "tiff") => "image/tiff",
        _ => "application/octet-stream",
    }
}
