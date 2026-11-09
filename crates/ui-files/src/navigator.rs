//! Retained, lazy Files tree for one workspace.

mod icons;
mod model;
mod projection;
mod watch;
#[cfg(test)]
use std::cell::RefCell;
use std::{collections::BTreeMap, rc::Rc};

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, TestSupportExt as _, Window,
    base::actions::{SelectLeft, SelectRight},
    component::{
        StyledExt as _,
        list::ListItem,
        tree::{Tree, TreeEntry, TreeEvent, TreeItem, TreeState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use icons::{FileTreeIcon, image as icon_image};
pub use model::*;
use octarium_domain::workspace::{IdentityError, WorkspaceFileId, WorkspaceId};
use octarium_ui_theme::MaterialTokens;
pub use projection::{
    TreeProjectionItem, TreeProjectionKey, TreeProjectionKind, TreeProjectionModel,
};

use super::copy::{FilesCopy, FilesText, english_copy};
use crate::{WorkspaceError, WorkspaceNode, WorkspaceService};

/// The card's outer gutter, matching the panes' `8px` inset in the preview.
const CARD_GUTTER: gpui_kit::Pixels = px(0.);
/// Tree rows share the panel's compact content inset.
const ROW_INSET: gpui_kit::Pixels = octarium_ui_theme::spacing::SM;
const ROW_RADIUS: gpui_kit::Pixels = octarium_ui_theme::shape::ROW;

/// Pane placement belongs to the controller's injected panel command.
pub type FileOpenCommand = Rc<dyn Fn(&WorkspaceFileId, &mut Window, &mut App)>;

/// A directory expansion changed; observers may snapshot expanded paths once.
#[derive(Clone, Debug)]
pub struct ExpandedPathsChanged;

struct DirectoryOutcome {
    request: TreeLoadRequest,
    result: Result<Vec<WorkspaceNode>, WorkspaceError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GitDecoration {
    pub marker: SharedString,
    pub conflict: bool,
    pub tone: Option<crate::git::model::GitTone>,
}

pub struct FilesNavigator {
    git: Rc<BTreeMap<WorkspaceFileId, GitDecoration>>,
    git_rows: Rc<BTreeMap<SharedString, GitDecoration>>,
    copy: FilesCopy,
    model: FilesTreeModel,
    tree: Entity<TreeState>,
    service: WorkspaceService,
    open_file: FileOpenCommand,
    paths_by_id: BTreeMap<SharedString, FilesTreePath>,
    rows_by_id: Rc<BTreeMap<SharedString, (TreeProjectionKind, bool)>>,
    tasks: BTreeMap<FilesTreePath, (u64, Task<()>)>,
    subscription: Option<Subscription>,
    closed: bool,
    watching: bool,
    watch_generation: u64,
    watch_task: Option<Task<()>>,
    watch: Option<Box<dyn crate::DirectoryWatch>>,
    watch_error: Option<String>,
    watch_pending: Option<crate::DirectoryChanges>,
    visible: bool,
    queued: BTreeMap<FilesTreePath, TreeLoadRequest>,
    projected_revision: Option<u64>,
    watched_directories: Vec<std::path::PathBuf>,
    #[cfg(test)]
    projection_commits: usize,
    #[cfg(test)]
    manual_requests: Option<RefCell<Vec<TreeLoadRequest>>>,
    #[cfg(test)]
    held_outcomes: Option<RefCell<Vec<DirectoryOutcome>>>,
}

impl FilesNavigator {
    pub(crate) fn set_git(
        &mut self,
        git: BTreeMap<WorkspaceFileId, GitDecoration>,
        cx: &mut Context<Self>,
    ) {
        if *self.git != git {
            self.git = Rc::new(git);
            self.sync_git_rows();
            cx.notify();
        }
    }
    fn sync_git_rows(&mut self) {
        self.git_rows = Rc::new(
            self.paths_by_id
                .iter()
                .filter_map(|(id, path)| match path {
                    FilesTreePath::Entry(file) => {
                        self.git.get(file).cloned().map(|badge| (id.clone(), badge))
                    }
                    _ => None,
                })
                .collect(),
        );
    }
    pub fn new(
        service: WorkspaceService,
        root_name: impl Into<String>,
        restored_expanded_paths: impl IntoIterator<Item = WorkspaceFileId>,
        open_file: FileOpenCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self, IdentityError> {
        let mut navigator = Self::build(
            service,
            root_name,
            restored_expanded_paths,
            open_file,
            false,
            window,
            cx,
        )?;
        navigator.set_active(true, window, cx);
        Ok(navigator)
    }

    pub(crate) fn new_inactive(
        service: WorkspaceService,
        root_name: impl Into<String>,
        restored_expanded_paths: impl IntoIterator<Item = WorkspaceFileId>,
        open_file: FileOpenCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self, IdentityError> {
        Self::build(
            service,
            root_name,
            restored_expanded_paths,
            open_file,
            false,
            window,
            cx,
        )
    }

    #[cfg(test)]
    pub fn new_manual(
        service: WorkspaceService,
        root_name: impl Into<String>,
        restored_expanded_paths: impl IntoIterator<Item = WorkspaceFileId>,
        open_file: FileOpenCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self, IdentityError> {
        Self::build(
            service,
            root_name,
            restored_expanded_paths,
            open_file,
            true,
            window,
            cx,
        )
    }

    fn build(
        service: WorkspaceService,
        root_name: impl Into<String>,
        restored_expanded_paths: impl IntoIterator<Item = WorkspaceFileId>,
        open_file: FileOpenCommand,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self, IdentityError> {
        let workspace_id = service.workspace_id()?;
        let mut model = FilesTreeModel::new(workspace_id, root_name, restored_expanded_paths);
        let tree = cx.new(|cx| TreeState::new(cx));
        let subscription = cx.subscribe_in(&tree, window, |navigator, _, event, window, cx| {
            navigator.handle_tree_event(event, window, cx);
        });
        let root_request = manual.then(|| model.begin_root_load().expect("active root"));
        let mut navigator = Self {
            git: Rc::new(BTreeMap::new()),
            git_rows: Rc::new(BTreeMap::new()),
            copy: english_copy(),
            model,
            tree,
            service,
            open_file,
            paths_by_id: BTreeMap::new(),
            rows_by_id: Rc::new(BTreeMap::new()),
            tasks: BTreeMap::new(),
            subscription: Some(subscription),
            closed: false,
            watching: false,
            watch_generation: 0,
            watch_task: None,
            watch: None,
            watch_error: None,
            watch_pending: None,
            visible: true,
            queued: BTreeMap::new(),
            projected_revision: None,
            watched_directories: Vec::new(),
            #[cfg(test)]
            projection_commits: 0,
            #[cfg(test)]
            manual_requests: manual.then(|| RefCell::new(Vec::new())),
            #[cfg(test)]
            held_outcomes: None,
        };
        #[cfg(not(test))]
        let _ = manual;
        navigator.watching = manual;
        if let Some(root_request) = root_request {
            navigator.sync_tree(cx);
            navigator.dispatch(root_request, window, cx);
        }
        Ok(navigator)
    }

    pub fn root(&self) -> Option<&std::path::Path> {
        self.service.root()
    }

    pub fn workspace_id(&self) -> &WorkspaceId {
        self.model.workspace_id()
    }

    /// Re-project only presentation rows; loaded directory state and selection
    /// remain in their retained entities.
    pub fn set_copy(&mut self, copy: FilesCopy, cx: &mut Context<Self>) {
        self.copy = copy;
        self.projected_revision = None;
        if !self.closed && self.visible {
            self.sync_tree(cx);
        }
    }

    pub fn expanded_paths(&self) -> Vec<WorkspaceFileId> {
        self.model.expanded_paths()
    }

    /// Internal workspace root label. The visible tree starts at its children.
    pub fn root_label(&self) -> Option<&str> {
        self.model
            .node(&FilesTreePath::Root)
            .map(|node| node.name.as_str())
    }

    /// Invalidates all generations before dropping the retained subscriptions/tasks.
    pub fn teardown(&mut self, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.model.teardown();
        self.watch_generation += 1;
        self.watch_task.take();
        self.watch.take();
        self.watch_pending = None;
        self.watching = false;
        self.tasks.clear();
        self.queued.clear();
        self.subscription.take();
        self.paths_by_id.clear();
        Rc::make_mut(&mut self.rows_by_id).clear();
        self.tree
            .update(cx, |tree, cx| tree.set_items(Vec::<TreeItem>::new(), cx));
        cx.notify();
    }

    fn handle_tree_event(
        &mut self,
        event: &TreeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed || !self.watching || !self.visible {
            return;
        }
        let (id, expanded) = match event {
            TreeEvent::Expanded(id) => (id, true),
            TreeEvent::Collapsed(id) => (id, false),
        };
        let Some(path) = self.paths_by_id.get(id).cloned() else {
            return;
        };
        let persisted_change = matches!(path, FilesTreePath::Entry(_))
            && self
                .model
                .node(&path)
                .is_some_and(|node| node.expanded != expanded);
        if expanded {
            if let Ok(requests) = self.model.expand(&path) {
                self.sync_tree(cx);
                if persisted_change {
                    cx.emit(ExpandedPathsChanged);
                }
                for request in requests {
                    self.dispatch(request, window, cx);
                }
            }
        } else if self.model.collapse(&path).is_ok() {
            self.sync_tree(cx);
            if persisted_change {
                cx.emit(ExpandedPathsChanged);
            }
        }
    }

    fn apply_outcome(
        &mut self,
        outcome: DirectoryOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed || !self.watching || outcome.request.workspace_id != *self.workspace_id() {
            return;
        }
        if self
            .tasks
            .get(&outcome.request.path)
            .is_some_and(|(generation, _)| *generation == outcome.request.generation)
        {
            self.tasks.remove(&outcome.request.path);
        }
        if !self.model.request_is_current(&outcome.request) {
            self.dispatch_queued(window, cx);
            self.flush_changes(window, cx);
            return;
        }
        let follow_up = match outcome.result {
            Ok(children) => match self.model.apply_loaded(&outcome.request, children) {
                Ok(requests) => requests,
                Err(_) => {
                    self.model.apply_error(
                        &outcome.request,
                        WorkspaceError::Unreadable("Invalid folder contents".into()),
                    );
                    Vec::new()
                }
            },
            Err(error) => {
                self.model.apply_error(&outcome.request, error);
                Vec::new()
            }
        };
        self.sync_tree(cx);
        for request in follow_up {
            self.dispatch(request, window, cx);
        }
        self.dispatch_queued(window, cx);
        self.flush_changes(window, cx);
    }

    #[cfg(test)]
    pub fn complete_manual(
        &mut self,
        request: TreeLoadRequest,
        result: Result<Vec<WorkspaceNode>, WorkspaceError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_outcome(DirectoryOutcome { request, result }, window, cx);
    }

    #[cfg(test)]
    pub fn take_manual_requests(&self) -> Vec<TreeLoadRequest> {
        std::mem::take(
            &mut *self
                .manual_requests
                .as_ref()
                .expect("manual navigator")
                .borrow_mut(),
        )
    }

    #[cfg(test)]
    pub fn open_manual(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = FilesTreePath::Entry(file_id.clone());
        let id = self
            .paths_by_id
            .iter()
            .find(|(_, candidate)| **candidate == path)
            .map(|(id, _)| id.clone())
            .expect("projected file");
        self.open_row(&id, window, cx);
    }

    #[cfg(test)]
    pub fn expand_manual(
        &mut self,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = FilesTreePath::Entry(file_id.clone());
        let id = self
            .paths_by_id
            .iter()
            .find(|(_, candidate)| **candidate == path)
            .map(|(id, _)| id.clone())
            .expect("projected directory");
        self.handle_tree_event(&TreeEvent::Expanded(id), window, cx);
    }

    fn dispatch(&mut self, request: TreeLoadRequest, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || !self.watching || !self.visible {
            return;
        }
        #[cfg(test)]
        if let Some(manual) = &self.manual_requests {
            manual.borrow_mut().push(request);
            return;
        }
        self.queued.insert(request.path.clone(), request);
        self.dispatch_queued(window, cx);
    }

    fn dispatch_queued(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while self.watching && self.visible && self.tasks.len() < 2 {
            let Some(path) = self
                .queued
                .keys()
                .find(|path| !self.tasks.contains_key(*path))
                .cloned()
            else {
                break;
            };
            let request = self.queued.remove(&path).expect("queued directory");
            if !self.model.request_is_current(&request) {
                continue;
            }
            self.dispatch_one(request, window, cx);
        }
    }

    fn dispatch_one(
        &mut self,
        request: TreeLoadRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let service = self.service.clone();
        let path = request.path.clone();
        let generation = request.generation;
        let background = cx.background_executor().spawn(async move {
            let result = service.list_dir(request.path.as_relative_path());
            DirectoryOutcome { request, result }
        });
        let task = cx.spawn_in(window, async move |navigator, cx| {
            let outcome = background.await;
            let _ = navigator.update_in(cx, |navigator, window, cx| {
                #[cfg(test)]
                if let Some(held) = &navigator.held_outcomes {
                    held.borrow_mut().push(outcome);
                    return;
                }
                navigator.apply_outcome(outcome, window, cx);
            });
        });
        self.tasks.insert(path, (generation, task));
    }

    fn sync_tree(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let revision = self.model.projection_revision();
        if self.projected_revision == Some(revision) {
            return;
        }
        self.sync_watch_scope();
        self.projected_revision = Some(revision);
        #[cfg(test)]
        {
            self.projection_commits += 1;
        }
        let selected = self
            .tree
            .read(cx)
            .selected_item()
            .map(|item| item.id.clone());
        self.paths_by_id.clear();
        Rc::make_mut(&mut self.rows_by_id).clear();
        let items = self
            .model
            .projection()
            .into_iter()
            .flat_map(|root| root.children)
            .map(|item| self.project(item))
            .collect::<Vec<_>>();
        self.sync_git_rows();
        self.tree.update(cx, |tree, cx| {
            tree.set_items(items, cx);
            tree.set_selected_index(selected.and_then(|selected| tree.index_of(&selected)), cx);
        });
        cx.notify();
    }

    fn project(&mut self, item: TreeProjectionItem) -> TreeItem {
        // Debug's Path representation distinguishes non-UTF-8 paths, unlike lossy labels.
        let id: SharedString = format!("{:?}", item.key).into();
        let label = match &item.kind {
            TreeProjectionKind::Sentinel => String::new(),
            TreeProjectionKind::Loading => (self.copy)(FilesText::Loading),
            TreeProjectionKind::Error { error } => (self.copy)(match error {
                WorkspaceError::Denied => FilesText::AccessDenied,
                WorkspaceError::Missing => FilesText::FolderNotFound,
                WorkspaceError::Unreadable(detail) => FilesText::FolderUnreadable(detail.clone()),
            }),
            TreeProjectionKind::UnsupportedFilename { count: 1 } => {
                (self.copy)(FilesText::UnsupportedFilename)
            }
            TreeProjectionKind::UnsupportedFilename { count } => {
                (self.copy)(FilesText::UnsupportedFilenames(*count))
            }
            TreeProjectionKind::Directory | TreeProjectionKind::File => item.name,
        };
        let disabled = matches!(
            &item.kind,
            TreeProjectionKind::Sentinel
                | TreeProjectionKind::Loading
                | TreeProjectionKind::Error { .. }
                | TreeProjectionKind::UnsupportedFilename { .. }
        );
        Rc::make_mut(&mut self.rows_by_id).insert(id.clone(), (item.kind, item.is_symlink));
        if matches!(item.key, TreeProjectionKey::Node(_)) {
            self.paths_by_id.insert(id.clone(), item.path);
        }
        TreeItem::new(id, label)
            .expanded(item.expanded)
            .disabled(disabled)
            .children(item.children.into_iter().map(|child| self.project(child)))
    }

    /// Kit 0.7 infers branches from child count. A loaded-empty directory is
    /// therefore a toolkit leaf, but still owns disclosure in our filesystem
    /// model. Bridge only those leaves; all other tree behavior stays in Kit.
    fn disclose_empty_folder(
        &mut self,
        expanded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(item) = self.tree.read(cx).selected_item() else {
            return false;
        };
        if item.is_folder() || self.closed {
            return false;
        }
        let id = item.id.clone();
        let Some(node) = self
            .paths_by_id
            .get(&id)
            .and_then(|path| self.model.node(path))
        else {
            return false;
        };
        if node.kind != FileNodeKind::Directory
            || !matches!(&node.state, FileNodeState::Loaded { children } if children.is_empty())
            || node.unsupported_filename_count > 0
        {
            return false;
        }
        if node.expanded != expanded {
            let event = if expanded {
                TreeEvent::Expanded(id)
            } else {
                TreeEvent::Collapsed(id)
            };
            self.handle_tree_event(&event, window, cx);
        }
        true
    }

    fn open_row(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        let Some(path) = self.paths_by_id.get(id) else {
            return;
        };
        let FilesTreePath::Entry(file_id) = path else {
            return;
        };
        let Some(node) = self.model.node(path) else {
            return;
        };
        if node.kind == crate::FileNodeKind::File {
            (self.open_file)(file_id, window, cx);
        }
    }
}

impl EventEmitter<ExpandedPathsChanged> for FilesNavigator {}

impl Render for FilesNavigator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = FileRows {
            navigator: cx.entity().downgrade(),
            rows: self.rows_by_id.clone(),
            decorations: self.git_rows.clone(),
            copy: self.copy.clone(),
        };
        let tree = Tree::new(&self.tree, move |ix, entry, selected, window, cx| {
            render_row(ix, entry, selected, &rows, window, cx)
        });
        div()
            .id("files-card-gutter")
            .test_support()
            .size_full()
            .min_h_0()
            .min_w_0()
            .p(CARD_GUTTER)
            .capture_action(cx.listener(|this, _: &SelectLeft, window, cx| {
                if this.disclose_empty_folder(false, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &SelectRight, window, cx| {
                if this.disclose_empty_folder(true, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .id("files-card")
                    .test_support()
                    .v_flex()
                    .size_full()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .when_some(self.watch_error.clone(), |panel, error| {
                        let message = (self.copy)(FilesText::MonitoringUnavailable(error));
                        panel.child(
                            div()
                                .id("files-watch-error")
                                .test_support()
                                .role(gpui_kit::Role::Status)
                                .aria_label(message.clone())
                                .flex_shrink_0()
                                .px_2()
                                .py_1()
                                .text_sm()
                                .child(message),
                        )
                    })
                    .child(div().flex_1().min_h_0().min_w_0().child(tree)),
            )
    }
}

struct FileRows {
    navigator: gpui_kit::WeakEntity<FilesNavigator>,
    rows: Rc<BTreeMap<SharedString, (TreeProjectionKind, bool)>>,
    decorations: Rc<BTreeMap<SharedString, GitDecoration>>,
    copy: FilesCopy,
}

/// Shared tree artwork path for file browsing and captured-commit changes.
/// No duplicate icon associations/cache are introduced by the diff page.
pub(crate) fn tree_icon_element(
    name: &str,
    folder: bool,
    expanded: bool,
    window: &Window,
    cx: &App,
) -> Option<gpui_kit::AnyElement> {
    let glyph_size = octarium_ui_theme::typography::INTERFACE_ICON;
    let image = icon_image(
        if folder {
            FileTreeIcon::folder(name, expanded)
        } else {
            FileTreeIcon::file(name)
        },
        glyph_size.to_pixels(window.rem_size()),
        window,
        cx,
    )?;
    Some(gpui_kit::img(image).size(glyph_size).into_any_element())
}

/// Dock tab identity for one file. It resolves through the same Atom Material
/// artwork and shared raster cache as the matching tree row.
pub(crate) fn file_icon_element(
    name: &str,
    window: &Window,
    cx: &App,
) -> Option<gpui_kit::AnyElement> {
    let size = gpui_kit::rems(0.875);
    let image = icon_image(
        FileTreeIcon::file(name),
        size.to_pixels(window.rem_size()),
        window,
        cx,
    )?;
    Some(
        gpui_kit::img(image)
            .flex_none()
            .size(size)
            .into_any_element(),
    )
}

fn render_row(
    index: usize,
    entry: &TreeEntry,
    selected: bool,
    presentation: &FileRows,
    window: &mut Window,
    cx: &mut App,
) -> ListItem {
    let FileRows {
        navigator,
        rows,
        decorations,
        copy,
    } = presentation;
    let navigator = navigator.clone();
    let tokens = MaterialTokens::current(cx);
    let depth = entry.depth();
    let id = entry.item().id.clone();
    let label = entry.item().label.clone();
    let (icon, tooltip) = match rows.get(&id) {
        Some((TreeProjectionKind::Sentinel, _)) => (
            FileTreeIcon::folder(&label, false),
            copy(FilesText::FolderNotLoaded),
        ),
        Some((TreeProjectionKind::Loading, _)) => {
            (FileTreeIcon::LOADING, copy(FilesText::LoadingFolder))
        }
        Some((TreeProjectionKind::Error { error }, _)) => {
            let text = match error {
                WorkspaceError::Denied => FilesText::AccessDenied,
                WorkspaceError::Missing => FilesText::FolderNotFound,
                WorkspaceError::Unreadable(detail) => FilesText::FolderUnreadable(detail.clone()),
            };
            (FileTreeIcon::ERROR, copy(text))
        }
        Some((TreeProjectionKind::UnsupportedFilename { .. }, _)) => {
            (FileTreeIcon::WARNING, copy(FilesText::FilenameNotUtf8))
        }
        Some((TreeProjectionKind::Directory, true)) => (
            FileTreeIcon::folder(&label, entry.is_expanded()),
            copy(FilesText::SymbolicLink),
        ),
        Some((TreeProjectionKind::File, true)) => {
            (FileTreeIcon::LINK, copy(FilesText::SymbolicLink))
        }
        Some((TreeProjectionKind::Directory, false)) => (
            FileTreeIcon::folder(&label, entry.is_expanded()),
            copy(FilesText::Folder),
        ),
        _ => (FileTreeIcon::file(&label), copy(FilesText::OpenFile)),
    };
    // File identities follow body typography; the compact row/icon tier remains.
    let relative = |value: gpui_kit::Pixels| gpui_kit::rems(value / px(16.));
    let typography = octarium_ui_theme::typography::FILE_TREE_LABEL;
    let glyph_size = octarium_ui_theme::typography::INTERFACE_ICON;
    let image = icon_image(icon, glyph_size.to_pixels(window.rem_size()), window, cx);
    let decoration = decorations.get(&id).filter(|_| {
        matches!(
            rows.get(&id),
            Some((TreeProjectionKind::Directory | TreeProjectionKind::File, _))
        )
    });
    let status = decoration
        .map(|badge| format!(" · Git {}", badge.marker))
        .unwrap_or_default();
    let accessible = format!("{label}{status}");
    let tooltip = format!("{label} — {tooltip}{status}");
    let empty_folder =
        matches!(rows.get(&id), Some((TreeProjectionKind::Directory, _))) && !entry.is_folder();
    let expanded = entry.is_expanded();
    ListItem::new(("files-row", index))
        .h(octarium_ui_theme::typography::INTERFACE_CONTROL_HEIGHT)
        .mx(relative(ROW_INSET))
        .px_2()
        .rounded(relative(ROW_RADIUS))
        .py_0()
        .min_w_0()
        .accessibility_label(accessible)
        // The outer stock tree item cannot advertise disclosure for a leaf.
        // Expose the real row control as an expansion button, not a second,
        // nested TreeItem; selection and tree focus remain owned by Kit.
        .when(empty_folder, |row| {
            row.role(gpui_kit::Role::Button).aria_expanded(expanded)
        })
        .text_size(typography.size)
        .line_height(typography.line_height)
        .text_color(if selected {
            tokens.on_primary_container
        } else {
            tokens.on_surface
        })
        .tooltip(move |window, cx| {
            octarium_component::overlay::tooltip(tooltip.clone()).build(window, cx)
        })
        .child(
            div()
                .id(("files-row-content", index))
                .test_support()
                .flex()
                .flex_row()
                .w_full()
                .min_w_0()
                .items_center()
                .gap_1p5()
                .pl(gpui_kit::rems(depth as f32))
                .child(
                    div()
                        .id(("files-row-icon", index))
                        .test_support()
                        .flex_none()
                        .size_4()
                        .flex()
                        .items_center()
                        .justify_center()
                        // File artwork carries its own colors, including when
                        // selected. Only labels/selection use theme foregrounds.
                        .children(image.map(|image| gpui_kit::img(image).size(glyph_size))),
                )
                .child(
                    div()
                        .id(("files-row-label", index))
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .text_size(typography.size)
                        .line_height(typography.line_height)
                        .when_some(decoration.and_then(|badge| badge.tone), |name, tone| {
                            name.text_color(tone.color(&tokens))
                        })
                        .truncate()
                        .child(label),
                ),
        )
        .when(!entry.is_disabled() && !entry.is_folder(), |row| {
            row.on_click(move |_, window, cx| {
                let _ = navigator.update(cx, |navigator, cx| {
                    if empty_folder {
                        let event = if expanded {
                            TreeEvent::Collapsed(id.clone())
                        } else {
                            TreeEvent::Expanded(id.clone())
                        };
                        navigator.handle_tree_event(&event, window, cx);
                    } else {
                        navigator.open_row(&id, window, cx);
                    }
                });
            })
        })
        .selected(selected)
}

#[cfg(test)]
mod tests;
