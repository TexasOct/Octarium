//! Retained, lazy Files tree for one workspace.

mod model;
mod projection;
pub use model::*;
pub use projection::{
    TreeProjectionItem, TreeProjectionKey, TreeProjectionKind, TreeProjectionModel,
};

#[cfg(test)]
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui_kit::component::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::list::ListItem;
use gpui_kit::component::tree::{Tree, TreeEntry, TreeEvent, TreeItem, TreeState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, TestSupportExt as _, Window, div, px,
};

use super::copy::{FilesCopy, FilesText, english_copy};
use minipi_domain::workspace::{IdentityError, WorkspaceFileId, WorkspaceId};

use crate::{WorkspaceError, WorkspaceNode, WorkspaceService};
use minipi_ui_theme::MaterialTokens;

/// The card's outer gutter, matching the panes' `8px` inset in the preview.
const CARD_GUTTER: gpui_kit::Pixels = px(0.);
/// `.tree-item { margin: 0 10px }`: rows sit inside the card as inset pills.
const ROW_INSET: gpui_kit::Pixels = px(10.);
const ROW_RADIUS: gpui_kit::Pixels = minipi_ui_theme::shape::ROW;

/// Pane placement belongs to the controller's injected panel command.
pub type FileOpenCommand = Rc<dyn Fn(&WorkspaceFileId, &mut Window, &mut App)>;

/// A directory expansion changed; observers may snapshot expanded paths once.
#[derive(Clone, Debug)]
pub struct ExpandedPathsChanged;

struct DirectoryOutcome {
    request: TreeLoadRequest,
    result: Result<Vec<WorkspaceNode>, WorkspaceError>,
}

pub struct FilesNavigator {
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
    #[cfg(test)]
    manual_requests: Option<RefCell<Vec<TreeLoadRequest>>>,
}

impl FilesNavigator {
    pub fn new(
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
        let root_request = model.begin_root_load().expect("active root");
        let mut navigator = Self {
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
            #[cfg(test)]
            manual_requests: manual.then(|| RefCell::new(Vec::new())),
        };
        #[cfg(not(test))]
        let _ = manual;
        navigator.sync_tree(cx);
        navigator.dispatch(root_request, window, cx);
        Ok(navigator)
    }

    pub fn workspace_id(&self) -> &WorkspaceId {
        self.model.workspace_id()
    }

    /// Re-project only presentation rows; loaded directory state and selection
    /// remain in their retained entities.
    pub fn set_copy(&mut self, copy: FilesCopy, cx: &mut Context<Self>) {
        self.copy = copy;
        if !self.closed {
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
        self.tasks.clear();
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
        if self.closed {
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
        if self.closed || outcome.request.workspace_id != *self.workspace_id() {
            return;
        }
        if self
            .tasks
            .get(&outcome.request.path)
            .is_some_and(|(generation, _)| *generation == outcome.request.generation)
        {
            self.tasks.remove(&outcome.request.path);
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
        if self.closed {
            return;
        }
        #[cfg(test)]
        if let Some(manual) = &self.manual_requests {
            manual.borrow_mut().push(request);
            return;
        }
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
                navigator.apply_outcome(outcome, window, cx);
            });
        });
        self.tasks.insert(path, (generation, task));
    }

    fn sync_tree(&mut self, cx: &mut Context<Self>) {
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
        self.tree.update(cx, |tree, cx| {
            tree.set_items(items, cx);
            if let Some(selected) = selected
                && let Some(index) = tree.index_of(&selected)
            {
                tree.set_selected_index(Some(index), cx);
            }
        });
        cx.notify();
    }

    fn project(&mut self, item: TreeProjectionItem) -> TreeItem {
        // Debug's Path representation distinguishes non-UTF-8 paths, unlike lossy labels.
        let id: SharedString = format!("{:?}", item.key).into();
        let label = match &item.kind {
            TreeProjectionKind::Sentinel => String::new(),
            TreeProjectionKind::Empty => (self.copy)(FilesText::EmptyFolder),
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
                | TreeProjectionKind::Empty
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
        let navigator = cx.entity().downgrade();
        let rows = self.rows_by_id.clone();
        let copy = self.copy.clone();
        let tree = Tree::new(&self.tree, move |ix, entry, selected, _, cx| {
            render_row(ix, entry, selected, navigator.clone(), &rows, &copy, cx)
        });
        div()
            .id("files-card-gutter")
            .test_support()
            .size_full()
            .min_h_0()
            .min_w_0()
            .p(CARD_GUTTER)
            .child(
                div()
                    .id("files-card")
                    .test_support()
                    .v_flex()
                    .size_full()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .child(div().flex_1().min_h_0().min_w_0().child(tree)),
            )
    }
}

fn render_row(
    index: usize,
    entry: &TreeEntry,
    selected: bool,
    navigator: gpui_kit::WeakEntity<FilesNavigator>,
    rows: &BTreeMap<SharedString, (TreeProjectionKind, bool)>,
    copy: &FilesCopy,
    cx: &mut App,
) -> ListItem {
    let tokens = MaterialTokens::current(cx);
    let depth = entry.depth();
    let id = entry.item().id.clone();
    let label = entry.item().label.clone();
    let (icon, color, tooltip) = match rows.get(&id) {
        Some((TreeProjectionKind::Sentinel, _)) => (
            IconName::Folder,
            tokens.on_surface_variant,
            copy(FilesText::FolderNotLoaded),
        ),
        Some((TreeProjectionKind::Empty, _)) => (
            IconName::Folder,
            tokens.on_surface_variant,
            copy(FilesText::EmptyFolder),
        ),
        Some((TreeProjectionKind::Loading, _)) => (
            IconName::LoaderCircle,
            tokens.on_surface_variant,
            copy(FilesText::LoadingFolder),
        ),
        Some((TreeProjectionKind::Error { error }, _)) => {
            let text = match error {
                WorkspaceError::Denied => FilesText::AccessDenied,
                WorkspaceError::Missing => FilesText::FolderNotFound,
                WorkspaceError::Unreadable(detail) => FilesText::FolderUnreadable(detail.clone()),
            };
            (IconName::TriangleAlert, tokens.error, copy(text))
        }
        Some((TreeProjectionKind::UnsupportedFilename { .. }, _)) => (
            IconName::TriangleAlert,
            tokens.on_surface_variant,
            copy(FilesText::FilenameNotUtf8),
        ),
        Some((TreeProjectionKind::Directory, true)) | Some((TreeProjectionKind::File, true)) => (
            IconName::File,
            tokens.tertiary,
            copy(FilesText::SymbolicLink),
        ),
        Some((TreeProjectionKind::Directory, false)) => (
            if entry.is_expanded() {
                IconName::FolderOpen
            } else {
                IconName::Folder
            },
            tokens.secondary,
            copy(FilesText::Folder),
        ),
        _ => (
            IconName::FileText,
            tokens.on_surface_variant,
            copy(FilesText::OpenFile),
        ),
    };
    ListItem::new(("files-row", index))
        .h(px(28.))
        .mx(ROW_INSET)
        .rounded(ROW_RADIUS)
        .py_0()
        .text_size(minipi_ui_theme::typography::BODY_SMALL.size)
        .text_color(tokens.on_surface)
        .tooltip(move |window, cx| {
            minipi_component::overlay::tooltip(tooltip.clone()).build(window, cx)
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .pl(px(depth as f32 * 16.))
                .child(div().flex_none().w(px(18.)).text_color(color).child(icon))
                .child(div().min_w_0().overflow_hidden().child(label)),
        )
        .when(!entry.is_disabled() && !entry.is_folder(), |row| {
            row.on_click(move |_, window, cx| {
                let _ = navigator.update(cx, |navigator, cx| {
                    navigator.open_row(&id, window, cx);
                });
            })
        })
        .selected(selected)
}

#[cfg(test)]
mod tests;
