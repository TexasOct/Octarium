//! Temporary Files mounting boundary; Dock owns tabs and pane layout later.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[cfg(test)]
use gpui_kit::EntityInputHandler as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::dock::BasePanel as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div,
};

use super::copy::{FilesCopy, FilesText, english_copy};
use super::editor::{CloseRequest, FileEditorController};
use super::navigator::{ExpandedPathsChanged, FileOpenCommand, FilesNavigator};
use super::panel::FilePanel;
use crate::domain::workspace::{IdentityError, WorkspaceFileId};
use crate::files::CloseDecision;
use crate::files::WorkspaceService;
#[cfg(test)]
use crate::files::{FileIoExecutor, FileIoRequest};
use crate::persistence::{DraftStore, FileDraft};
use crate::theme::{self, MaterialTokens};
use crate::ui::components::pane_tabs::{pane_header, pane_tab, pane_tab_icon, pane_tabs};

/// Forwarded when the navigator's persisted directory expansion set changes.
#[derive(Clone, Debug)]
pub(crate) struct FilesExpansionChanged;

#[derive(Clone, Debug)]
pub(crate) struct FilesPanelOpened {
    pub(crate) file_id: WorkspaceFileId,
    pub(crate) explicit: bool,
}

type AdjacentPanelAction = Rc<dyn Fn(&mut Window, &mut App)>;
struct AdjacentPanelTab {
    key: String,
    label: gpui_kit::SharedString,
    activate: AdjacentPanelAction,
}

pub(crate) struct FilesSurface {
    copy: FilesCopy,
    controller: Entity<FileEditorController>,
    navigator: Entity<FilesNavigator>,
    panels: BTreeMap<WorkspaceFileId, Entity<FilePanel>>,
    restoring: BTreeSet<WorkspaceFileId>,
    cancelled_restores: BTreeSet<WorkspaceFileId>,
    selected: Option<WorkspaceFileId>,
    _expansion_subscription: Subscription,
    _controller_observer: Subscription,
    closed: bool,
    adjacent_tab: Option<AdjacentPanelTab>,
}

impl FilesSurface {
    pub(in crate::ui) fn set_language_command(
        &mut self,
        command: super::editor::LanguageCommand,
        cx: &mut Context<Self>,
    ) {
        self.controller
            .update(cx, |controller, _| controller.set_language_command(command));
    }
    pub(in crate::ui) fn configure_syntax(
        &mut self,
        registry: crate::ui::syntax::ResourceRegistry,
        appearance: crate::ui::syntax::SyntaxAppearance,
        overrides: crate::domain::settings::syntax::FileLanguageOverrides,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.controller.update(cx, |controller, cx| {
            controller.configure_syntax(registry, appearance, overrides, window, cx)
        });
    }
    /// Call once at application startup; only the active file panel handles
    /// the action when it is rendered.
    pub(crate) fn init_keybindings(cx: &mut App) {
        super::editor::init_file_editor_keybindings(cx);
    }

    pub(crate) fn new(
        service: WorkspaceService,
        root_label: impl Into<String>,
        restored_expanded_paths: impl IntoIterator<Item = WorkspaceFileId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self, IdentityError> {
        Self::build(
            service,
            root_label,
            restored_expanded_paths,
            false,
            window,
            cx,
        )
    }

    #[cfg(test)]
    pub(crate) fn new_manual(
        service: WorkspaceService,
        root_label: impl Into<String>,
        restored_expanded_paths: impl IntoIterator<Item = WorkspaceFileId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self, IdentityError> {
        Self::build(
            service,
            root_label,
            restored_expanded_paths,
            true,
            window,
            cx,
        )
    }

    fn build(
        service: WorkspaceService,
        root_label: impl Into<String>,
        restored_expanded_paths: impl IntoIterator<Item = WorkspaceFileId>,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self, IdentityError> {
        service.workspace_id()?;
        let controller = cx.new(|_| {
            #[cfg(test)]
            if manual {
                return FileEditorController::new_manual(service.clone()).expect("valid workspace");
            }
            FileEditorController::new(service.clone()).expect("valid workspace")
        });
        let surface_weak = cx.weak_entity();
        let open_file: FileOpenCommand = Rc::new(move |file_id, window, cx| {
            if let Some(surface) = surface_weak.upgrade() {
                surface.update(cx, |surface, cx| {
                    surface.open_file(file_id, window, cx);
                });
            }
        });
        // The tree already validates workspace identity; there is no filesystem
        // work on the GPUI thread when it dispatches directory loads.
        let navigator = cx.new(|cx| {
            #[cfg(test)]
            if manual {
                return FilesNavigator::new_manual(
                    service,
                    root_label,
                    restored_expanded_paths,
                    open_file,
                    window,
                    cx,
                )
                .expect("valid workspace");
            }
            FilesNavigator::new(
                service,
                root_label,
                restored_expanded_paths,
                open_file,
                window,
                cx,
            )
            .expect("valid workspace")
        });
        let subscription = cx.subscribe(&navigator, |surface, _, _: &ExpandedPathsChanged, cx| {
            if !surface.closed {
                cx.emit(FilesExpansionChanged);
            }
        });
        let controller_observer = cx.observe_in(&controller, window, |surface, _, _, cx| {
            if !surface.closed {
                cx.notify();
            }
        });

        let request_surface = cx.weak_entity();
        let closed_surface = cx.weak_entity();
        controller.update(cx, |controller, _| {
            controller.set_panel_commands(
                Rc::new(move |file_id, window, cx| {
                    let file_id = file_id.clone();
                    let surface = request_surface.clone();
                    // The controller calls this while mutably borrowed. Defer
                    // the resource lookup until its update has finished.
                    window.defer(cx, move |window, cx| {
                        if let Some(surface) = surface.upgrade() {
                            surface
                                .update(cx, |surface, cx| surface.show_file(&file_id, window, cx));
                        }
                    });
                }),
                Rc::new(move |file_id, window, cx| {
                    if let Some(surface) = closed_surface.upgrade() {
                        surface.update(cx, |surface, cx| surface.remove_file(file_id, window, cx));
                    }
                }),
            );
        });
        if !manual {
            controller.update(cx, |controller, cx| {
                controller.start_external_check_loop(window, cx)
            });
        }

        Ok(Self {
            copy: english_copy(),
            controller,
            navigator,
            panels: BTreeMap::new(),
            restoring: BTreeSet::new(),
            cancelled_restores: BTreeSet::new(),
            selected: None,
            _expansion_subscription: subscription,
            _controller_observer: controller_observer,
            closed: false,
            adjacent_tab: None,
        })
    }

    pub(crate) fn expanded_paths(&self, cx: &App) -> Vec<WorkspaceFileId> {
        self.navigator.read(cx).expanded_paths()
    }

    /// Install the window's presentation resolver after a locale change.
    /// Reuses the tree, panels, resources and editor buffers in place.
    pub(crate) fn set_copy(&mut self, copy: FilesCopy, cx: &mut Context<Self>) {
        self.copy = copy.clone();
        self.navigator
            .update(cx, |navigator, cx| navigator.set_copy(copy.clone(), cx));
        for panel in self.panels.values() {
            panel.update(cx, |panel, cx| panel.set_copy(copy.clone(), cx));
        }
        cx.notify();
    }

    /// The shell supplies an adjacent capability without rebuilding the Files tree.
    pub(in crate::ui) fn set_adjacent_tab(
        &mut self,
        key: Option<String>,
        label: String,
        activate: AdjacentPanelAction,
        cx: &mut Context<Self>,
    ) {
        if self.adjacent_tab.as_ref().map(|tab| tab.key.as_str()) == key.as_deref()
            && self
                .adjacent_tab
                .as_ref()
                .is_none_or(|tab| tab.label.as_ref() == label)
        {
            return;
        }
        self.adjacent_tab = key.map(|key| AdjacentPanelTab {
            key,
            label: label.into(),
            activate,
        });
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn active_file(&self) -> Option<&WorkspaceFileId> {
        self.selected.as_ref()
    }

    /// The retained file panel for DockArea registration. The FilesSurface
    /// keeps ownership so opening or focusing a tab never recreates its buffer.
    pub(crate) fn panel(&self, file_id: &WorkspaceFileId) -> Option<Entity<FilePanel>> {
        self.panels.get(file_id).cloned()
    }

    pub(crate) fn restore_file(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let opened = self.open_file(file_id, window, cx) != 0;
        if opened {
            self.restoring.insert(file_id.clone());
        }
        opened
    }

    pub(crate) fn cancel_restored_file(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.restoring.remove(file_id) {
            self.cancelled_restores.insert(file_id.clone());
        }
        if self.controller.read(cx).is_open(file_id) {
            self.controller.update(cx, |controller, cx| {
                controller.request_close(file_id, window, cx);
            });
        }
    }

    pub(crate) fn close_pending_panel(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<FilePanel>> {
        if self.closed || !self.controller.read(cx).is_open(file_id) {
            return None;
        }
        self.show_file(file_id, window, cx);
        let panel = self.panels.get(file_id)?.clone();
        panel.update(cx, |panel, cx| panel.activate_pending_close(window, cx));
        Some(panel)
    }

    pub(crate) fn is_open(&self, file_id: &WorkspaceFileId, cx: &App) -> bool {
        self.controller.read(cx).is_open(file_id)
    }

    /// Restore or focus a file without touching the filesystem on the UI thread.
    /// The canonical identity and load are resolved through FileEditorController.
    pub(crate) fn open_file(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        if self.closed {
            return 0;
        }
        self.restoring.remove(file_id);
        self.cancelled_restores.remove(file_id);
        self.controller.update(cx, |controller, cx| {
            controller.open_or_focus(file_id, window, cx)
        })
    }

    pub(crate) fn handle_window_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.closed {
            self.controller.update(cx, |controller, cx| {
                controller.handle_window_activation(window, cx)
            });
        }
    }

    pub(crate) fn set_draft_store(&mut self, store: DraftStore, cx: &mut Context<Self>) {
        self.controller
            .update(cx, |controller, _| controller.set_draft_store(store));
    }

    pub(crate) fn editor_revisions(&self, cx: &App) -> Vec<(WorkspaceFileId, u64)> {
        self.controller.read(cx).editor_revisions(cx)
    }

    /// The original captured release clears both editors and panels and closes
    /// this surface. Mere emptiness on a fresh replacement is not retirement.
    pub(in crate::ui) fn captured_release_complete(&self, cx: &App) -> bool {
        self.closed && self.panels.is_empty() && self.editor_revisions(cx).is_empty()
    }

    pub(crate) fn snapshot_drafts(&self, cx: &App) -> Result<Vec<FileDraft>, String> {
        self.controller.read(cx).snapshot_drafts(cx)
    }

    pub(crate) fn validate_draft_capture(
        &self,
        captured: &[(WorkspaceFileId, u64)],
        cx: &App,
    ) -> Result<(), String> {
        self.controller
            .read(cx)
            .validate_draft_capture(captured, cx)
    }

    pub(crate) fn release_captured_drafts(
        &mut self,
        captured: &[(WorkspaceFileId, u64)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.controller.update(cx, |controller, cx| {
            controller.release_captured_drafts(captured, cx)
        })?;
        self.closed = true;
        self.navigator
            .update(cx, |navigator, cx| navigator.teardown(cx));
        for panel in self.panels.values() {
            panel.update(cx, |panel, cx| panel.on_removed(window, cx));
        }
        self.panels.clear();
        self.selected = None;
        cx.notify();
        Ok(())
    }

    pub(crate) fn restore_drafts(
        &mut self,
        drafts: Vec<FileDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.controller.update(cx, |controller, cx| {
            controller.restore_drafts(drafts, window, cx)
        });
    }

    pub(crate) fn pending_close_files(&self, cx: &App) -> Vec<WorkspaceFileId> {
        self.controller.read(cx).pending_close_files(cx)
    }

    pub(crate) fn begin_close_batch(&mut self, cx: &mut Context<Self>) {
        self.controller
            .update(cx, |controller, cx| controller.begin_close_batch(cx));
        cx.notify();
    }

    pub(crate) fn next_batch_close(&self, cx: &App) -> Option<WorkspaceFileId> {
        self.controller.read(cx).next_batch_close(cx)
    }

    pub(crate) fn close_batch_cancelled(&self, cx: &App) -> bool {
        self.controller.read(cx).close_batch_cancelled()
    }

    pub(crate) fn close_write_pending(&self, file: &WorkspaceFileId, cx: &App) -> bool {
        self.controller
            .read(cx)
            .resource(file)
            .is_some_and(|resource| {
                matches!(
                    resource.read(cx).state(),
                    crate::files::FileResourceState::Saving { .. }
                )
            })
    }

    #[cfg(test)]
    pub(crate) fn batch_close_approved(&self, id: &WorkspaceFileId, cx: &App) -> bool {
        self.controller.read(cx).batch_close_approved(id, cx)
    }

    pub(crate) fn cancel_close_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.controller
            .update(cx, |controller, cx| controller.cancel_close_batch(cx));
        for panel in self.panels.values() {
            panel.update(cx, |panel, cx| panel.cancel_batch_ui(cx));
        }
        let _ = window;
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn commit_close_batch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Vec<WorkspaceFileId>> {
        self.controller.update(cx, |controller, cx| {
            controller.commit_close_batch(window, cx)
        })
    }

    pub(crate) fn has_pending_close_decision(&self, file_id: &WorkspaceFileId, cx: &App) -> bool {
        self.controller.read(cx).has_pending_close_decision(file_id)
    }

    pub(crate) fn files_needing_decision(&self, cx: &App) -> Vec<WorkspaceFileId> {
        self.controller.read(cx).files_needing_decision(cx)
    }

    pub(crate) fn request_close(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CloseRequest {
        if self.closed || !self.controller.read(cx).is_open(file_id) {
            return CloseRequest::Ready;
        }
        let result = if let Some(panel) = self.panels.get(file_id).cloned() {
            panel.update(cx, |panel, cx| panel.request_close(window, cx))
        } else {
            self.controller.update(cx, |controller, cx| {
                controller.request_close(file_id, window, cx)
            })
        };
        if result != CloseRequest::Ready {
            self.show_file(file_id, window, cx);
        }
        result
    }

    /// Resolve a captured workspace decision through this surface's own owner.
    pub(crate) fn resolve_close(
        &mut self,
        file_id: &WorkspaceFileId,
        decision: CloseDecision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CloseRequest {
        if let Some(panel) = self.panels.get(file_id).cloned() {
            panel.update(cx, |panel, cx| panel.resolve_close(decision, window, cx))
        } else {
            self.controller.update(cx, |controller, cx| {
                controller.resolve_close(file_id, decision, window, cx)
            })
        }
    }

    pub(crate) fn validate_close_batch(&self, cx: &App) -> Result<(), Vec<WorkspaceFileId>> {
        self.controller.read(cx).validate_close_batch(cx)
    }

    /// Refuses teardown while any buffer or write needs a decision. The caller
    /// must finish close coordination before dropping the workspace entity.
    pub(crate) fn teardown(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Vec<WorkspaceFileId>> {
        if self.closed {
            return Ok(());
        }
        self.controller
            .update(cx, |controller, cx| controller.shutdown(cx))?;
        self.closed = true;
        self.navigator
            .update(cx, |navigator, cx| navigator.teardown(cx));
        for panel in self.panels.values() {
            panel.update(cx, |panel, cx| panel.on_removed(window, cx));
        }
        self.panels.clear();
        self.selected = None;
        cx.notify();
        Ok(())
    }

    fn show_file(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed {
            return;
        }
        let explicit = !self.restoring.remove(file_id);
        if self.cancelled_restores.remove(file_id) {
            self.controller.update(cx, |controller, cx| {
                controller.request_close(file_id, window, cx);
            });
            return;
        }
        let Some(resource) = self.controller.read(cx).resource(file_id).cloned() else {
            return;
        };
        let replace_panel = self
            .panels
            .get(file_id)
            .is_some_and(|panel| !panel.read(cx).matches_resource(&resource));
        if replace_panel && let Some(panel) = self.panels.remove(file_id) {
            panel.update(cx, |panel, cx| panel.deactivate_for_replacement(cx));
        }
        self.panels.entry(file_id.clone()).or_insert_with(|| {
            let copy = self.copy.clone();
            cx.new(|cx| {
                FilePanel::new(
                    file_id.clone(),
                    resource,
                    self.controller.downgrade(),
                    window,
                    cx,
                )
                .with_copy(copy)
            })
        });
        self.select_file(Some(file_id.clone()), window, cx);
        cx.emit(FilesPanelOpened {
            file_id: file_id.clone(),
            explicit,
        });
    }

    fn remove_file(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed || self.controller.read(cx).is_open(file_id) {
            return;
        }
        if let Some(panel) = self.panels.remove(file_id) {
            panel.update(cx, |panel, cx| panel.set_active(false, window, cx));
        }
        if self.selected.as_ref() == Some(file_id) {
            self.select_file(self.panels.keys().next().cloned(), window, cx);
        }
    }

    fn select_file(
        &mut self,
        next: Option<WorkspaceFileId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected == next {
            if let Some(panel) = self.selected.as_ref().and_then(|id| self.panels.get(id)) {
                panel.update(cx, |panel, cx| panel.set_active(true, window, cx));
            } else {
                self.controller
                    .update(cx, |controller, cx| controller.set_active_file(None, cx));
            }
            return;
        }
        if let Some(previous) = self.selected.as_ref().and_then(|id| self.panels.get(id)) {
            previous.update(cx, |panel, cx| panel.set_active(false, window, cx));
        }
        self.selected = next;
        if let Some(panel) = self.selected.as_ref().and_then(|id| self.panels.get(id)) {
            panel.update(cx, |panel, cx| panel.set_active(true, window, cx));
        } else {
            self.controller
                .update(cx, |controller, cx| controller.set_active_file(None, cx));
        }
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn complete_manual_io(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let executor = FileIoExecutor::new(self.controller.read(cx).service().clone());
        loop {
            let requests = self
                .controller
                .read(cx)
                .take_manual_requests()
                .into_iter()
                .filter(|request| !matches!(request, FileIoRequest::Stat(_)))
                .collect::<Vec<_>>();
            if requests.is_empty() {
                break;
            }
            for request in requests {
                let outcome = executor.run(request);
                self.controller.update(cx, |controller, cx| {
                    controller.apply_outcome(outcome, window, cx)
                });
            }
        }
    }

    #[cfg(test)]
    pub(in crate::ui) fn resource_for_test(
        &self,
        file: &WorkspaceFileId,
        cx: &App,
    ) -> Option<Entity<super::editor::FileEditorResource>> {
        // The test reads the actual canonical controller owner.
        self.controller.read(cx).resource(file).cloned()
    }

    #[cfg(test)]
    pub(crate) fn edit_for_test(
        &mut self,
        file_id: &WorkspaceFileId,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self
            .controller
            .read(cx)
            .resource(file_id)
            .and_then(|resource| resource.read(cx).editor().cloned())
            .expect("test file has a loaded editor");
        editor.update(cx, |editor, cx| {
            editor.set_selected_range(0..0, cx);
            editor.replace_text_in_range(None, text, window, cx);
        });
    }

    #[cfg(test)]
    pub(crate) fn save_for_test(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.controller.update(cx, |controller, cx| {
            controller.save_file(file_id, window, cx)
        });
    }
}

impl EventEmitter<FilesExpansionChanged> for FilesSurface {}
impl EventEmitter<FilesPanelOpened> for FilesSurface {}

impl Render for FilesSurface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let navigator = self.navigator.clone();
        let tokens = MaterialTokens::current(cx);
        let heading = (self.copy)(FilesText::PanelHeading);
        let adjacent = self.adjacent_tab.as_ref().map(|tab| {
            let activate = tab.activate.clone();
            pane_tab("sidebar-subagents-tab", tab.label.clone(), cx)
                .set_position(2, 2)
                .on_click(move |_, window, cx| activate(window, cx))
                .child(pane_tab_icon(gpui_kit::assets::IconName::Bot))
                .child(tab.label.clone())
        });
        let tab_count = if adjacent.is_some() { 2 } else { 1 };
        let open_error = self
            .controller
            .read(cx)
            .latest_open_error()
            .map(|(file, error)| {
                (self.copy)(FilesText::CannotOpen {
                    path: file.to_string(),
                    error: error.clone(),
                })
            });
        div()
            .id("files-tree-panel")
            .test_support()
            .size_full()
            .min_w_0()
            .min_h_0()
            .v_flex()
            .p(theme::spacing::SM)
            .gap(theme::spacing::SM)
            .bg(tokens.outer_canvas)
            .child(
                pane_header("files-panel-heading")
                    .test_support()
                    // The top inset plus this menu matches the shell title row.
                    // The gap below aligns the tree with the center dock card.
                    .h(theme::sizing::PANE_HEADER_HEIGHT - theme::spacing::SM)
                    .py_0()
                    .rounded(theme::shape::PANEL)
                    .bg(tokens.surface_container_low)
                    .child(
                        pane_tabs("files-panel-actions")
                            .child(
                                pane_tab("files-panel-files", heading.clone(), cx)
                                    .selected(true)
                                    .set_position(1, tab_count)
                                    .child(pane_tab_icon(gpui_kit::assets::IconName::Files))
                                    .child(heading),
                            )
                            .when_some(adjacent, |tabs, tab| tabs.child(tab)),
                    ),
            )
            .child(
                div()
                    .id("files-tree-navigator")
                    .test_support()
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .rounded(theme::shape::PANEL)
                    .overflow_hidden()
                    .bg(tokens.surface_container_low)
                    .v_flex()
                    .child(div().flex_1().min_w_0().min_h_0().child(navigator)),
            )
            .when_some(open_error, |surface, message| {
                surface.child(
                    div()
                        .id("file-open-error")
                        .test_support()
                        .role(Role::Alert)
                        .aria_label(message.clone())
                        .absolute()
                        .top(theme::spacing::SM)
                        .left(theme::spacing::SM)
                        .right(theme::spacing::SM)
                        .min_w_0()
                        .overflow_hidden()
                        .px(theme::spacing::SM)
                        .py(theme::spacing::XS)
                        .text_size(theme::typography::BODY_SMALL.size)
                        .text_color(tokens.error)
                        .child(message),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, EntityInputHandler as _, IntoElement, ParentElement as _,
        Render, Styled as _, Subscription, TestAppContext, VisualTestContext, Window, div,
    };

    use super::{CloseRequest, FilesExpansionChanged, FilesSurface};
    use crate::domain::workspace::WorkspaceFileId;
    use crate::files::CloseDecision;
    use crate::files::WorkspaceService;
    use crate::files::{FileIoExecutor, FileIoOutcome, FileIoRequest};
    use crate::ui::files::FilePanel;
    use crate::ui::files::FilesText;

    struct Harness {
        surface: Entity<FilesSurface>,
        _expansions: Subscription,
    }

    struct FilePanelHarness(Entity<FilePanel>);

    impl Render for FilePanelHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone())
        }
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.surface.clone())
        }
    }

    fn setup(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        WorkspaceService,
        Entity<FilesSurface>,
        Rc<Cell<usize>>,
        &mut VisualTestContext,
    ) {
        cx.update(gpui_kit::init);
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("alpha.rs"), "alpha\n").unwrap();
        std::fs::write(directory.path().join("beta.rs"), "beta\n").unwrap();
        std::fs::create_dir(directory.path().join("src")).unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let events = Rc::new(Cell::new(0));
        let events_for_subscription = events.clone();
        let (root, cx) = cx.add_window_view(|window, cx| {
            let surface = cx.new(|cx| {
                FilesSurface::new_manual(service.clone(), "workspace", [], window, cx).unwrap()
            });
            let subscription = cx.subscribe(&surface, move |_, _, _: &FilesExpansionChanged, _| {
                events_for_subscription.set(events_for_subscription.get() + 1);
            });
            Harness {
                surface,
                _expansions: subscription,
            }
        });
        let surface = root.read_with(cx, |root, _| root.surface.clone());
        let navigator = surface.read_with(cx, |surface, _| surface.navigator.clone());
        let [request] = navigator
            .read_with(cx, |navigator, _| navigator.take_manual_requests())
            .try_into()
            .unwrap();
        let nodes = service.list_dir("").unwrap();
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.complete_manual(request, Ok(nodes), window, cx)
        });
        (directory, service, surface, events, cx)
    }

    fn finish_open(
        surface: &Entity<FilesSurface>,
        service: &WorkspaceService,
        cx: &mut VisualTestContext,
    ) {
        let controller = surface.read_with(cx, |surface, _| surface.controller.clone());
        let executor = FileIoExecutor::new(service.clone());
        let requests = controller.read_with(cx, |controller, _| controller.take_manual_requests());
        let [FileIoRequest::ResolveOpen(_)] = requests.as_slice() else {
            panic!("expected one resolve request")
        };
        let outcome = executor.run(requests.into_iter().next().unwrap());
        controller.update_in(cx, |controller, window, cx| {
            controller.apply_outcome(outcome, window, cx)
        });
        cx.run_until_parked();
        let requests = controller.read_with(cx, |controller, _| controller.take_manual_requests());
        let mut loads = 0;
        for request in requests {
            match &request {
                FileIoRequest::Load(_) => loads += 1,
                FileIoRequest::Stat(_) => {}
                _ => panic!("only load and visibility stat may follow a resolved open"),
            }
            let outcome = executor.run(request);
            controller.update_in(cx, |controller, window, cx| {
                controller.apply_outcome(outcome, window, cx)
            });
        }
        assert!(loads <= 1);
    }

    fn open(
        surface: &Entity<FilesSurface>,
        service: &WorkspaceService,
        name: &str,
        cx: &mut VisualTestContext,
    ) {
        let file_id = WorkspaceFileId::new(name).unwrap();
        let navigator = surface.read_with(cx, |surface, _| surface.navigator.clone());
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.open_manual(&file_id, window, cx)
        });
        finish_open(surface, service, cx);
    }

    #[gpui_kit::test]
    fn copy_change_keeps_tree_panel_and_editor_entities(cx: &mut TestAppContext) {
        let (_directory, service, surface, _, cx) = setup(cx);
        open(&surface, &service, "alpha.rs", cx);
        let file = WorkspaceFileId::new("alpha.rs").unwrap();
        let (navigator_id, panel_id, editor_id) = surface.read_with(cx, |surface, cx| {
            let panel = surface.panel(&file).unwrap();
            let editor = surface
                .controller
                .read(cx)
                .resource(&file)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .entity_id();
            (surface.navigator.entity_id(), panel.entity_id(), editor)
        });
        let requests = Rc::new(RefCell::new(Vec::new()));
        let observed = requests.clone();
        surface.update_in(cx, |surface, _, cx| {
            surface.set_copy(
                Rc::new(move |text| {
                    observed.borrow_mut().push(text.clone());
                    match text {
                        FilesText::SaveFile => "localized-save-file".into(),
                        FilesText::StatusSaved => "localized-saved".into(),
                        FilesText::EmptyFolder => "localized-empty".into(),
                        _ => "localized-other".into(),
                    }
                }),
                cx,
            );
        });
        surface.read_with(cx, |surface, cx| {
            assert_eq!(surface.navigator.entity_id(), navigator_id);
            let panel = surface.panel(&file).unwrap();
            assert_eq!(panel.entity_id(), panel_id);
            assert_eq!(
                surface
                    .controller
                    .read(cx)
                    .resource(&file)
                    .unwrap()
                    .read(cx)
                    .editor()
                    .unwrap()
                    .entity_id(),
                editor_id
            );
        });
        let panel = surface.read_with(cx, |surface, _| surface.panel(&file).unwrap());
        cx.update(|window, cx| {
            window.replace_root(cx, move |_, _| FilePanelHarness(panel.clone()));
        });
        cx.update(|window, cx| window.render_frame(cx));
        assert!(requests.borrow().contains(&FilesText::SaveFile));

        // A panel first opened after the update inherits the same resolver.
        requests.borrow_mut().clear();
        open(&surface, &service, "beta.rs", cx);
        let beta = WorkspaceFileId::new("beta.rs").unwrap();
        let panel = surface.read_with(cx, |surface, _| surface.panel(&beta).unwrap());
        cx.update(|window, cx| {
            window.replace_root(cx, move |_, _| FilePanelHarness(panel.clone()));
        });
        cx.update(|window, cx| window.render_frame(cx));
        assert!(requests.borrow().contains(&FilesText::StatusSaved));
    }

    #[gpui_kit::test]
    fn restored_draft_keeps_source_unchanged_until_explicit_save(cx: &mut TestAppContext) {
        let (directory, service, surface, _, cx) = setup(cx);
        open(&surface, &service, "alpha.rs", cx);
        let file = WorkspaceFileId::new("alpha.rs").unwrap();
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(&file, "draft ", window, cx)
        });
        let drafts = surface.read_with(cx, |surface, cx| surface.snapshot_drafts(cx).unwrap());
        assert_eq!(drafts.len(), 1);
        let revision = drafts[0].revision;
        let store = crate::persistence::DraftStore::new(directory.path().join("draft-storage"));
        store.save(&drafts[0]).unwrap();
        surface.update_in(cx, |surface, _, cx| {
            surface.set_draft_store(store.clone(), cx)
        });
        surface.update_in(cx, |surface, window, cx| {
            surface
                .release_captured_drafts(&[(file.clone(), revision)], window, cx)
                .unwrap()
        });
        let restored = cx.update(|window, cx| {
            cx.new(|cx| {
                FilesSurface::new_manual(service.clone(), "workspace", [], window, cx).unwrap()
            })
        });
        restored.update_in(cx, |surface, window, cx| {
            surface.set_draft_store(store.clone(), cx);
            surface.restore_drafts(
                store.load_workspace(&service.workspace_id().unwrap()).0,
                window,
                cx,
            );
        });
        cx.run_until_parked();
        restored.read_with(cx, |surface, cx| {
            assert_eq!(
                surface.snapshot_drafts(cx).unwrap()[0].text,
                "draft alpha\n"
            );
            assert!(
                surface
                    .controller
                    .read(cx)
                    .resource(&file)
                    .unwrap()
                    .read(cx)
                    .draft_revision()
                    .is_some()
            );
        });
        assert_eq!(
            std::fs::read_to_string(directory.path().join("alpha.rs")).unwrap(),
            "alpha\n"
        );
        restored.update_in(cx, |surface, window, cx| {
            surface.save_for_test(&file, window, cx);
            surface.complete_manual_io(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            std::fs::read_to_string(directory.path().join("alpha.rs")).unwrap(),
            "draft alpha\n"
        );
        assert!(restored.read_with(cx, |surface, cx| {
            surface
                .controller
                .read(cx)
                .resource(&file)
                .unwrap()
                .read(cx)
                .draft_revision()
                .is_none()
        }));
        // Cleanup runs on the background executor after the matching save.
        cx.run_until_parked();
        assert!(
            store
                .load(&service.workspace_id().unwrap(), &file)
                .unwrap()
                .is_none()
        );
    }

    #[gpui_kit::test]
    fn revision_race_rejects_release_and_preserves_live_buffer(cx: &mut TestAppContext) {
        let (_directory, service, surface, _, cx) = setup(cx);
        open(&surface, &service, "alpha.rs", cx);
        let file = WorkspaceFileId::new("alpha.rs").unwrap();
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(&file, "first ", window, cx)
        });
        let revision = surface.read_with(cx, |surface, cx| {
            surface.snapshot_drafts(cx).unwrap()[0].revision
        });
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(&file, "second ", window, cx)
        });
        let result = surface.update_in(cx, |surface, window, cx| {
            surface.release_captured_drafts(&[(file.clone(), revision)], window, cx)
        });
        assert!(result.is_err());
        assert!(surface.read_with(cx, |surface, cx| surface.is_open(&file, cx)));
        assert_eq!(
            std::fs::read_to_string(service.root().join("alpha.rs")).unwrap(),
            "alpha\n"
        );
    }

    #[gpui_kit::test]
    fn click_reuses_canonical_panel_and_switch_preserves_editor(cx: &mut TestAppContext) {
        let (directory, service, surface, _, cx) = setup(cx);
        // The root is row 0, src is row 1, and alpha.rs is row 2.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(2usize, cx);
        });
        finish_open(&surface, &service, cx);
        let alpha = WorkspaceFileId::new("alpha.rs").unwrap();
        let beta = WorkspaceFileId::new("beta.rs").unwrap();
        let (panel_id, editor_id) = surface.read_with(cx, |surface, cx| {
            let editor = surface
                .controller
                .read(cx)
                .resource(&alpha)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .entity_id();
            (surface.panels[&alpha].entity_id(), editor)
        });
        open(&surface, &service, "beta.rs", cx);
        assert_eq!(
            surface.read_with(cx, |surface, _| surface.active_file().cloned()),
            Some(beta)
        );
        open(&surface, &service, "alpha.rs", cx);
        surface.read_with(cx, |surface, cx| {
            assert_eq!(surface.panels.len(), 2);
            assert_eq!(surface.panels[&alpha].entity_id(), panel_id);
            assert_eq!(
                surface
                    .controller
                    .read(cx)
                    .resource(&alpha)
                    .unwrap()
                    .read(cx)
                    .editor()
                    .unwrap()
                    .entity_id(),
                editor_id
            );
            assert_eq!(surface.active_file(), Some(&alpha));
        });
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("alpha.rs", directory.path().join("alias.rs")).unwrap();
            let alias = WorkspaceFileId::new("alias.rs").unwrap();
            surface.update_in(cx, |surface, window, cx| {
                surface.open_file(&alias, window, cx);
            });
            finish_open(&surface, &service, cx);
            surface.read_with(cx, |surface, cx| {
                assert_eq!(surface.panels.len(), 2);
                assert_eq!(surface.panels[&alpha].entity_id(), panel_id);
                assert_eq!(surface.active_file(), Some(&alpha));
                assert_eq!(surface.controller.read(cx).open_file_count(), 2);
            });
        }
    }

    #[gpui_kit::test]
    fn close_and_reopen_replaces_stale_panel_before_deferred_close_callback(
        cx: &mut TestAppContext,
    ) {
        let (_directory, service, surface, _, cx) = setup(cx);
        open(&surface, &service, "alpha.rs", cx);
        let file_id = WorkspaceFileId::new("alpha.rs").unwrap();
        let controller = surface.read_with(cx, |surface, _| surface.controller.clone());
        let (old_panel_id, old_resource_id, old_editor_id) =
            surface.read_with(cx, |surface, cx| {
                let resource = surface.controller.read(cx).resource(&file_id).unwrap();
                (
                    surface.panels[&file_id].entity_id(),
                    resource.entity_id(),
                    resource.read(cx).editor().unwrap().entity_id(),
                )
            });

        surface.update_in(cx, |surface, window, cx| {
            assert_eq!(
                surface.request_close(&file_id, window, cx),
                CloseRequest::Ready
            );
            surface.open_file(&file_id, window, cx);
        });
        let requests = controller.read_with(cx, |controller, _| controller.take_manual_requests());
        let [FileIoRequest::ResolveOpen(_)] = requests.as_slice() else {
            panic!("expected the reopen resolve request")
        };
        let executor = FileIoExecutor::new(service.clone());
        let outcome = executor.run(requests.into_iter().next().unwrap());
        controller.update_in(cx, |controller, window, cx| {
            controller.apply_outcome(outcome, window, cx)
        });
        let new_resource = controller.read_with(cx, |controller, _| {
            controller.resource(&file_id).unwrap().clone()
        });
        assert_ne!(new_resource.entity_id(), old_resource_id);

        cx.run_until_parked();
        surface.update_in(cx, |surface, window, cx| {
            surface.complete_manual_io(window, cx)
        });
        cx.run_until_parked();

        let new_editor_id = surface.read_with(cx, |surface, cx| {
            let panel = &surface.panels[&file_id];
            assert_ne!(panel.entity_id(), old_panel_id);
            assert!(panel.read(cx).matches_resource(&new_resource));
            assert_eq!(surface.active_file(), Some(&file_id));
            new_resource.read(cx).editor().unwrap().entity_id()
        });
        assert_ne!(new_editor_id, old_editor_id);

        // A user edit and a save arrive as separate updates: `Context::emit`
        // queues its subscriber notification until the enclosing `App::update`
        // returns, so the dirty mark is visible only from the next turn.
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(&file_id, "reopened ", window, cx);
        });
        surface.update_in(cx, |surface, window, cx| {
            surface.save_for_test(&file_id, window, cx);
        });
        let requests = controller.read_with(cx, |controller, _| controller.take_manual_requests());
        let save = requests
            .into_iter()
            .find_map(|request| match request {
                FileIoRequest::Save(request) => Some(request),
                FileIoRequest::Stat(_) => None,
                _ => panic!("only save and visibility stat may follow the edit"),
            })
            .expect("the replacement editor must issue the save");
        assert_eq!(save.file_id, file_id);
        assert_eq!(save.text.as_str(), "reopened alpha\n");
        let outcome = executor.run(FileIoRequest::Save(save));
        controller.update_in(cx, |controller, window, cx| {
            controller.apply_outcome(outcome, window, cx)
        });
        assert_eq!(
            std::fs::read_to_string(service.root().join("alpha.rs")).unwrap(),
            "reopened alpha\n"
        );
    }

    #[gpui_kit::test]
    fn dirty_close_requires_confirmation_and_removes_only_confirmed_file(cx: &mut TestAppContext) {
        let (_directory, service, surface, _, cx) = setup(cx);
        open(&surface, &service, "alpha.rs", cx);
        open(&surface, &service, "beta.rs", cx);
        let beta = WorkspaceFileId::new("beta.rs").unwrap();
        let alpha = WorkspaceFileId::new("alpha.rs").unwrap();
        let editor = surface.read_with(cx, |surface, cx| {
            surface
                .controller
                .read(cx)
                .resource(&beta)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |editor, window, cx| {
            editor.set_selected_range(0..0, cx);
            editor.replace_text_in_range(None, "changed ", window, cx);
        });
        assert_eq!(
            surface.update_in(cx, |surface, window, cx| surface
                .request_close(&beta, window, cx)),
            CloseRequest::DecisionRequired
        );
        assert_eq!(
            surface.read_with(cx, |surface, cx| surface.pending_close_files(cx)),
            vec![beta.clone()]
        );
        assert!(
            surface
                .update_in(cx, |surface, window, cx| surface.teardown(window, cx))
                .is_err()
        );
        assert_eq!(
            surface.read_with(cx, |surface, cx| surface
                .controller
                .read(cx)
                .resource(&beta)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .entity_id()),
            editor.entity_id()
        );
        assert_eq!(
            surface.update_in(cx, |surface, window, cx| surface.resolve_close(
                &beta,
                CloseDecision::Cancel,
                window,
                cx
            )),
            CloseRequest::Cancelled
        );
        assert_eq!(
            surface.update_in(cx, |surface, window, cx| surface
                .request_close(&beta, window, cx)),
            CloseRequest::DecisionRequired
        );
        assert_eq!(
            surface.update_in(cx, |surface, window, cx| surface.resolve_close(
                &beta,
                CloseDecision::Discard,
                window,
                cx
            )),
            CloseRequest::Ready
        );
        cx.run_until_parked();
        surface.read_with(cx, |surface, cx| {
            assert!(!surface.panels.contains_key(&beta));
            assert!(surface.panels.contains_key(&alpha));
            assert_eq!(surface.active_file(), Some(&alpha));
            assert_eq!(surface.controller.read(cx).open_file_count(), 1);
        });
    }

    #[gpui_kit::test]
    fn batch_discard_then_cancel_keeps_both_buffers(cx: &mut TestAppContext) {
        let (_directory, service, surface, _, cx) = setup(cx);
        let alpha = WorkspaceFileId::new("alpha.rs").unwrap();
        let beta = WorkspaceFileId::new("beta.rs").unwrap();
        open(&surface, &service, "alpha.rs", cx);
        open(&surface, &service, "beta.rs", cx);
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(&alpha, "unsaved alpha ", window, cx);
            surface.edit_for_test(&beta, "unsaved beta ", window, cx);
        });
        let identities = surface.read_with(cx, |surface, cx| {
            [&alpha, &beta].map(|id| {
                surface
                    .controller
                    .read(cx)
                    .resource(id)
                    .unwrap()
                    .entity_id()
            })
        });
        surface.update(cx, |surface, cx| surface.begin_close_batch(cx));
        surface.update_in(cx, |surface, window, cx| {
            assert_eq!(
                surface.request_close(&alpha, window, cx),
                CloseRequest::DecisionRequired
            );
            assert_eq!(
                surface.resolve_close(&alpha, CloseDecision::Discard, window, cx),
                CloseRequest::Ready
            );
            assert!(surface.batch_close_approved(&alpha, cx));
            assert!(surface.is_open(&alpha, cx));
            assert_eq!(surface.next_batch_close(cx), Some(beta.clone()));
            assert_eq!(
                surface.request_close(&beta, window, cx),
                CloseRequest::DecisionRequired
            );
            assert_eq!(
                surface.resolve_close(&beta, CloseDecision::Cancel, window, cx),
                CloseRequest::Cancelled
            );
            surface.cancel_close_batch(window, cx);
        });
        surface.read_with(cx, |surface, cx| {
            for (index, id) in [&alpha, &beta].into_iter().enumerate() {
                let resource = surface.controller.read(cx).resource(id).unwrap();
                assert_eq!(resource.entity_id(), identities[index]);
                assert!(resource.read(cx).is_dirty());
                assert!(
                    resource
                        .read(cx)
                        .editor()
                        .unwrap()
                        .read(cx)
                        .text()
                        .to_string()
                        .starts_with("unsaved")
                );
            }
        });
    }

    #[gpui_kit::test]
    fn batch_approval_is_invalidated_by_another_edit(cx: &mut TestAppContext) {
        let (_directory, service, surface, _, cx) = setup(cx);
        let alpha = WorkspaceFileId::new("alpha.rs").unwrap();
        open(&surface, &service, "alpha.rs", cx);
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(&alpha, "first ", window, cx)
        });
        surface.update(cx, |surface, cx| surface.begin_close_batch(cx));
        surface.update_in(cx, |surface, window, cx| {
            surface.request_close(&alpha, window, cx);
            surface.resolve_close(&alpha, CloseDecision::Discard, window, cx);
            assert!(surface.batch_close_approved(&alpha, cx));
            surface.edit_for_test(&alpha, "later ", window, cx);
        });
        surface.update_in(cx, |surface, window, cx| {
            assert!(!surface.batch_close_approved(&alpha, cx));
            assert!(surface.commit_close_batch(window, cx).is_err());
            assert!(surface.is_open(&alpha, cx));
            surface.cancel_close_batch(window, cx);
        });
    }

    #[gpui_kit::test]
    fn batch_save_completion_retains_buffer_until_batch_commit(cx: &mut TestAppContext) {
        let (_directory, service, surface, _, cx) = setup(cx);
        let alpha = WorkspaceFileId::new("alpha.rs").unwrap();
        open(&surface, &service, "alpha.rs", cx);
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(&alpha, "saved ", window, cx)
        });
        surface.update(cx, |surface, cx| surface.begin_close_batch(cx));
        surface.update_in(cx, |surface, window, cx| {
            surface.request_close(&alpha, window, cx);
            assert_eq!(
                surface.resolve_close(&alpha, CloseDecision::Save, window, cx),
                CloseRequest::Deferred
            );
        });
        surface.update_in(cx, |surface, window, cx| {
            surface.complete_manual_io(window, cx)
        });
        surface.update_in(cx, |surface, window, cx| {
            assert!(surface.is_open(&alpha, cx));
            assert!(surface.batch_close_approved(&alpha, cx));
            surface.commit_close_batch(window, cx).unwrap();
            assert!(!surface.is_open(&alpha, cx));
        });
    }

    #[gpui_kit::test]
    fn navigator_fills_surface_without_a_lower_editor_placeholder(cx: &mut TestAppContext) {
        let (_directory, _service, surface, _, cx) = setup(cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("file-panel-body").is_none());
            assert!(window.try_find("file-editor-viewport").is_none());
            let panel = window.find("files-tree-panel").bounds();
            let tree = window.find("files-tree-navigator").bounds();
            let menu = window.find("files-panel-heading").bounds();
            let inset = crate::theme::spacing::SM;
            assert_eq!(tree.left() - panel.left(), inset);
            assert_eq!(panel.right() - tree.right(), inset);
            assert_eq!(menu.left(), tree.left());
            assert_eq!(menu.right(), tree.right());
            assert_eq!(menu.top() - panel.top(), inset);
            assert_eq!(tree.top() - menu.bottom(), inset);
            assert_eq!(
                tree.top() - panel.top(),
                crate::theme::sizing::PANE_HEADER_HEIGHT + inset
            );
            assert_eq!(panel.bottom() - tree.bottom(), inset);
            assert!(tree.size.width > gpui_kit::px(0.));
            assert!(tree.size.height > gpui_kit::px(0.));
        });
        assert!(
            surface.read_with(cx, |surface, _| surface.selected.is_none()),
            "the sidebar only owns the tree; file editing stays in the center dock"
        );
    }

    #[gpui_kit::test]
    fn closing_hidden_dirty_file_selects_it_and_cancel_restores_editor_focus(
        cx: &mut TestAppContext,
    ) {
        let (_directory, service, surface, _, cx) = setup(cx);
        open(&surface, &service, "alpha.rs", cx);
        let alpha = WorkspaceFileId::new("alpha.rs").unwrap();
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(&alpha, "changed ", window, cx);
        });
        open(&surface, &service, "beta.rs", cx);
        assert_ne!(
            surface.read_with(cx, |surface, _| surface.active_file().cloned()),
            Some(alpha.clone())
        );

        assert_eq!(
            surface.update_in(cx, |surface, window, cx| surface
                .request_close(&alpha, window, cx)),
            CloseRequest::DecisionRequired
        );
        assert_eq!(
            surface.read_with(cx, |surface, _| surface.active_file().cloned()),
            Some(alpha.clone())
        );
        // FilesSurface now renders only the tree sidebar. File decisions belong
        // to the retained center-dock panel, so mount that panel in the test
        // host rather than expecting an editor prompt in the sidebar tree.
        let panel = surface.read_with(cx, |surface, _| surface.panel(&alpha).unwrap());
        cx.update(|window, cx| {
            window.replace_root(cx, move |_, _| FilePanelHarness(panel.clone()));
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("file-decision").is_some());
        });

        assert_eq!(
            surface.update_in(cx, |surface, window, cx| surface.resolve_close(
                &alpha,
                CloseDecision::Cancel,
                window,
                cx
            )),
            CloseRequest::Cancelled
        );
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("file-decision").is_none());
            window.input(" typed", cx);
        });
        surface.read_with(cx, |surface, cx| {
            assert!(surface.is_open(&alpha, cx));
            assert!(
                surface
                    .controller
                    .read(cx)
                    .resource(&alpha)
                    .unwrap()
                    .read(cx)
                    .editor()
                    .unwrap()
                    .read(cx)
                    .text()
                    .to_string()
                    .contains(" typed")
            );
        });
    }

    #[gpui_kit::test]
    fn external_check_loop_starts_once_and_manual_visibility_gates_stat(cx: &mut TestAppContext) {
        let (_directory, service, surface, _, cx) = setup(cx);
        let controller = surface.read_with(cx, |surface, _| surface.controller.clone());
        assert_eq!(
            controller.read_with(cx, |controller, _| controller.external_check_loop_starts()),
            0,
            "manual surfaces do not start timer-driven work"
        );
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
        });
        surface.update_in(cx, |surface, window, cx| {
            surface.handle_window_activation(window, cx);
            surface.handle_window_activation(window, cx);
        });
        assert_eq!(
            controller.read_with(cx, |controller, _| controller.external_check_loop_starts()),
            0,
            "rendering and activation do not mount another interval"
        );

        open(&surface, &service, "alpha.rs", cx);
        let file_id = WorkspaceFileId::new("alpha.rs").unwrap();
        controller.update_in(cx, |controller, _, cx| {
            drop(controller.take_manual_requests());
            controller.set_file_visible(&file_id, false, cx);
        });
        controller.update_in(cx, |controller, window, cx| {
            controller.check_visible_external_changes(window, cx)
        });
        assert!(controller.read_with(cx, |controller, _| {
            controller.take_manual_requests().is_empty()
        }));
        controller.update_in(cx, |controller, window, cx| {
            controller.set_file_visible(&file_id, true, cx);
            controller.check_visible_external_changes(window, cx);
        });
        let requests = controller.read_with(cx, |controller, _| controller.take_manual_requests());
        assert_eq!(requests.len(), 1);
        assert!(matches!(&requests[0], FileIoRequest::Stat(request) if request.file_id == file_id));

        controller.update_in(cx, |controller, window, cx| {
            controller.start_external_check_loop(window, cx);
            controller.start_external_check_loop(window, cx);
        });
        controller.read_with(cx, |controller, _| {
            assert_eq!(controller.external_check_loop_starts(), 1);
            assert!(controller.external_check_loop_running());
        });
        surface.update_in(cx, |surface, window, cx| {
            surface.teardown(window, cx).unwrap()
        });
        assert!(
            !controller.read_with(cx, |controller, _| controller.external_check_loop_running())
        );
    }

    #[gpui_kit::test]
    fn teardown_rejects_late_open_and_expansion_event_reaches_owner(cx: &mut TestAppContext) {
        let (_directory, service, surface, events, cx) = setup(cx);
        let src = WorkspaceFileId::new("src").unwrap();
        let navigator = surface.read_with(cx, |surface, _| surface.navigator.clone());
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.expand_manual(&src, window, cx)
        });
        cx.run_until_parked();
        assert_eq!(events.get(), 1);
        assert_eq!(
            surface.read_with(cx, |surface, cx| surface.expanded_paths(cx)),
            vec![src]
        );
        let file_id = WorkspaceFileId::new("alpha.rs").unwrap();
        let [late_directory] = navigator
            .read_with(cx, |navigator, _| navigator.take_manual_requests())
            .try_into()
            .unwrap();
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.open_manual(&file_id, window, cx)
        });
        let controller = surface.read_with(cx, |surface, _| surface.controller.clone());
        let requests = controller.read_with(cx, |controller, _| controller.take_manual_requests());
        let [FileIoRequest::ResolveOpen(_)] = requests.as_slice() else {
            panic!("expected resolve")
        };
        let late = FileIoExecutor::new(service).run(requests.into_iter().next().unwrap());
        assert!(matches!(late, FileIoOutcome::OpenResolved { .. }));
        surface.update_in(cx, |surface, window, cx| {
            surface.teardown(window, cx).unwrap()
        });
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.complete_manual(late_directory, Ok(Vec::new()), window, cx)
        });
        controller.update_in(cx, |controller, window, cx| {
            controller.apply_outcome(late, window, cx)
        });
        assert!(surface.read_with(cx, |surface, _| surface.panels.is_empty()
            && surface.active_file().is_none()));
        assert_eq!(
            controller.read_with(cx, |controller, _| controller.open_file_count()),
            0
        );
    }
}
