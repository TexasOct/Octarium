//! Dock presentation over the original Files owner and retained editor.
use crate::{
    FilesResourceIdentity, FilesSurface,
    client::{CloseState, FileIntent},
    editor::RetainedEditor,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent, PanelState};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    Render, Window,
};
use minipi_domain::workspace::{FILE_PANEL_NAME, WorkspaceFileId, WorkspacePanelPayload};

/// A view of one exact editor incarnation. It never binds a second file policy.
pub struct FilePanel {
    surface: FilesSurface,
    file: WorkspaceFileId,
    editor: Entity<RetainedEditor>,
    loading_focus: FocusHandle,
    _observation: gpui_kit::Subscription,
}
impl FilePanel {
    /// The caller acquires/restores the file through FilesSurface first.
    pub fn new(
        surface: FilesSurface,
        file: WorkspaceFileId,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Entity<Self>, String> {
        let editor = surface
            .retained_editor(&file, cx)
            .ok_or("File editor is not available")?;
        Ok(cx.new(|cx: &mut Context<Self>| {
            let observation = cx.observe_in(&editor, window, |panel, _, window, cx| {
                if panel.loading_focus.is_focused(window) {
                    panel
                        .editor
                        .update(cx, |editor, cx| editor.focus(window, cx));
                }
                cx.notify();
            });
            Self {
                surface,
                file,
                editor,
                loading_focus: cx.focus_handle(),
                _observation: observation,
            }
        }))
    }
    pub fn file(&self) -> &WorkspaceFileId {
        &self.file
    }
    pub fn resource_identity(&self) -> FilesResourceIdentity {
        FilesResourceIdentity::from_editor(&self.editor)
    }
    /// The same entity rendered by FilesSurface::panel, including its buffer,
    /// undo history, search, dirty policy and outstanding operation tokens.
    pub fn editor(&self) -> &Entity<RetainedEditor> {
        &self.editor
    }
    pub fn is_current(&self, cx: &App) -> bool {
        self.surface.resource_identity(&self.file, cx) == Some(self.resource_identity())
    }
    /// Read the captured resource after async settlement, even after the owner
    /// removed it. This does not address a reopened file with the same path.
    pub fn close_state(&self, cx: &App) -> Option<CloseState> {
        self.editor.read(cx).close_state().cloned()
    }
    pub fn request_close(&self, window: &mut Window, cx: &mut App) -> CloseState {
        if !self.is_current(cx) {
            return CloseState::Blocked("File editor was replaced or closed".into());
        }
        self.surface.request_close(&self.file, window, cx)
    }
    pub fn resolve_close(
        &self,
        intent: FileIntent,
        window: &mut Window,
        cx: &mut App,
    ) -> CloseState {
        if !self.is_current(cx) {
            return CloseState::Blocked("File editor was replaced or closed".into());
        }
        self.surface.resolve_close(&self.file, intent, window, cx)
    }
}
impl EventEmitter<PanelEvent> for FilePanel {}
impl Focusable for FilePanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor
            .read(cx)
            .editor()
            .map(|editor| editor.focus_handle(cx))
            .unwrap_or_else(|| self.loading_focus.clone())
    }
}
impl BasePanel for FilePanel {
    fn panel_name(&self) -> &'static str {
        FILE_PANEL_NAME
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
    fn set_active(&mut self, active: bool, _: &mut Window, cx: &mut Context<Self>) {
        if !active {
            self.editor
                .update(cx, |editor, _| editor.cancel_pending_focus());
        }
    }
    fn dump(&self, _: &App) -> PanelState {
        minipi_ui::panel::encode_panel_state(&WorkspacePanelPayload::File(self.file.clone()))
    }
}
impl Panel for FilePanel {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = self
            .file
            .as_path()
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("File");
        format!(
            "{label}{}",
            if self.editor.read(cx).status().dirty {
                " *"
            } else {
                ""
            }
        )
    }
}
impl Render for FilePanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.editor.clone()
    }
}
