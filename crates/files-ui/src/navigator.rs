//! Retained, lazy Files tree for one workspace.

mod model;
#[cfg(test)]
mod model_tests;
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
use gpui_kit::component::tooltip::Tooltip;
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
use minipi_ui::theme::MaterialTokens;

/// The card's outer gutter, matching the panes' `8px` inset in the preview.
const CARD_GUTTER: gpui_kit::Pixels = px(0.);
/// `.tree-item { margin: 0 10px }`: rows sit inside the card as inset pills.
const ROW_INSET: gpui_kit::Pixels = px(10.);
const ROW_RADIUS: gpui_kit::Pixels = minipi_ui::theme::shape::ROW;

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
        .text_size(minipi_ui::theme::typography::BODY_SMALL.size)
        .text_color(tokens.on_surface)
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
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
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::component::tree::TreeEvent;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
        TestAppContext, VisualTestContext, Window, div,
    };

    use super::projection::TreeProjectionModel as _;
    use super::{DirectoryOutcome, FileOpenCommand, FilesNavigator, TreeProjectionKind};
    use crate::FilesTreePath;
    use crate::copy::FilesText;
    use crate::{WorkspaceNode, WorkspaceService};
    use minipi_domain::workspace::WorkspaceFileId;

    struct Harness {
        navigator: Entity<FilesNavigator>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.navigator.clone())
        }
    }

    fn directory(path: &str) -> WorkspaceNode {
        WorkspaceNode {
            name: path.rsplit('/').next().unwrap().into(),
            relative_path: path.into(),
            is_directory: true,
            is_symlink: false,
            size: None,
            modified: None,
        }
    }

    fn file(path: &str) -> WorkspaceNode {
        WorkspaceNode {
            name: path.rsplit('/').next().unwrap().into(),
            relative_path: path.into(),
            is_directory: false,
            is_symlink: false,
            size: Some(1),
            modified: None,
        }
    }

    /// Builds the entry a directory listing produces for a name the platform
    /// stores as raw bytes.
    ///
    /// APFS and some other filesystems reject non-UTF-8 names with `EILSEQ`,
    /// so the navigator contract is exercised from service-shaped input there.
    /// `list_dir_preserves_raw_names_when_the_filesystem_stores_them` in
    /// `file::service` covers the listing side wherever the filesystem allows
    /// such a name to exist.
    #[cfg(unix)]
    fn unsupported_file(relative: &[u8]) -> WorkspaceNode {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt as _;

        let relative_path = std::path::PathBuf::from(OsString::from_vec(relative.to_vec()));
        assert!(
            relative_path.to_str().is_none(),
            "the fixture must stay outside UTF-8"
        );
        WorkspaceNode {
            name: relative_path.to_string_lossy().into_owned(),
            relative_path,
            is_directory: false,
            is_symlink: false,
            size: Some(4),
            modified: None,
        }
    }

    /// Owned fixture handles plus the borrowed window context, named to keep the
    /// helper's return type under the complexity lint.
    type NavigatorFixture<'a> = (
        tempfile::TempDir,
        Entity<Harness>,
        Entity<FilesNavigator>,
        Rc<RefCell<Vec<WorkspaceFileId>>>,
        &'a mut VisualTestContext,
    );

    fn manual_navigator<'a>(
        cx: &'a mut TestAppContext,
        restored: Vec<WorkspaceFileId>,
    ) -> NavigatorFixture<'a> {
        cx.update(gpui_kit::init);
        let directory = tempfile::tempdir().unwrap();
        let service = WorkspaceService::new(minipi_domain::workspace::WorkspaceId::new(), |_| {
            Ok(Vec::new())
        });
        let opened = Rc::new(RefCell::new(Vec::new()));
        let opened_for_command = opened.clone();
        let command: FileOpenCommand =
            Rc::new(move |file, _, _| opened_for_command.borrow_mut().push(file.clone()));
        let (harness, cx) = cx.add_window_view(|window, cx| Harness {
            navigator: cx.new(|cx| {
                FilesNavigator::build(
                    service,
                    "/projects/current",
                    restored,
                    command,
                    true,
                    window,
                    cx,
                )
                .unwrap()
            }),
        });
        let navigator = harness.read_with(cx, |harness, _| harness.navigator.clone());
        (directory, harness, navigator, opened, cx)
    }

    fn take(
        navigator: &Entity<FilesNavigator>,
        cx: &mut VisualTestContext,
    ) -> super::TreeLoadRequest {
        let requests = navigator.read_with(cx, |navigator, _| {
            std::mem::take(&mut *navigator.manual_requests.as_ref().unwrap().borrow_mut())
        });
        let [request] = requests.as_slice() else {
            panic!("expected one directory request, got {requests:?}")
        };
        request.clone()
    }

    fn complete(
        navigator: &Entity<FilesNavigator>,
        request: super::TreeLoadRequest,
        children: Vec<WorkspaceNode>,
        cx: &mut VisualTestContext,
    ) {
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.apply_outcome(
                DirectoryOutcome {
                    request,
                    result: Ok(children),
                },
                window,
                cx,
            );
        });
    }

    fn tree_event(
        navigator: &Entity<FilesNavigator>,
        path: &FilesTreePath,
        expanded: bool,
        cx: &mut VisualTestContext,
    ) {
        navigator.update_in(cx, |navigator, window, cx| {
            let id = navigator
                .paths_by_id
                .iter()
                .find(|(_, candidate)| *candidate == path)
                .unwrap()
                .0
                .clone();
            let event = if expanded {
                TreeEvent::Expanded(id)
            } else {
                TreeEvent::Collapsed(id)
            };
            navigator.handle_tree_event(&event, window, cx);
        });
    }

    #[gpui_kit::test]
    fn expansion_dispatches_only_expanded_branches_and_projects_sentinel(cx: &mut TestAppContext) {
        let (_directory, _, navigator, _, cx) = manual_navigator(cx, Vec::new());
        let root = take(&navigator, cx);
        complete(&navigator, root, vec![directory("src")], cx);
        navigator.read_with(cx, |navigator, _| {
            let projection = navigator.model.projection().unwrap();
            assert_eq!(
                projection.children[0].children[0].kind,
                TreeProjectionKind::Sentinel
            );
            assert!(
                navigator
                    .manual_requests
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .is_empty()
            );
        });
        let src = FilesTreePath::entry("src").unwrap();
        navigator.update_in(cx, |navigator, window, cx| {
            let id = navigator
                .paths_by_id
                .iter()
                .find(|(_, path)| **path == src)
                .unwrap()
                .0
                .clone();
            navigator.handle_tree_event(&TreeEvent::Expanded(id), window, cx);
        });
        assert_eq!(take(&navigator, cx).path, src);
    }

    #[gpui_kit::test]
    fn collapse_and_teardown_reject_late_outcomes(cx: &mut TestAppContext) {
        let (_directory, _, navigator, _, cx) = manual_navigator(cx, Vec::new());
        let root = take(&navigator, cx);
        complete(&navigator, root.clone(), vec![directory("src")], cx);
        let src = FilesTreePath::entry("src").unwrap();
        let id = navigator.read_with(cx, |navigator, _| {
            navigator
                .paths_by_id
                .iter()
                .find(|(_, path)| **path == src)
                .unwrap()
                .0
                .clone()
        });
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.handle_tree_event(&TreeEvent::Expanded(id.clone()), window, cx)
        });
        let pending = take(&navigator, cx);
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.handle_tree_event(&TreeEvent::Collapsed(id.clone()), window, cx)
        });
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.handle_tree_event(&TreeEvent::Expanded(id), window, cx)
        });
        let replacement = take(&navigator, cx);
        assert_ne!(pending.generation, replacement.generation);
        complete(&navigator, pending, vec![file("src/stale.rs")], cx);
        assert!(navigator.read_with(cx, |navigator, _| {
            navigator
                .model
                .node(&FilesTreePath::entry("src/stale.rs").unwrap())
                .is_none()
        }));
        navigator.update_in(cx, |navigator, _, cx| navigator.teardown(cx));
        complete(&navigator, replacement, vec![file("src/late.rs")], cx);
        complete(&navigator, root, vec![file("late.rs")], cx);
        assert!(navigator.read_with(cx, |navigator, _| navigator.model.projection().is_none()));
    }

    #[gpui_kit::test]
    fn reopening_cached_parent_dispatches_new_descendant_generation(cx: &mut TestAppContext) {
        let (_directory, _, navigator, _, cx) = manual_navigator(cx, Vec::new());
        complete(&navigator, take(&navigator, cx), vec![directory("src")], cx);
        let src = FilesTreePath::entry("src").unwrap();
        tree_event(&navigator, &src, true, cx);
        complete(
            &navigator,
            take(&navigator, cx),
            vec![directory("src/nested")],
            cx,
        );
        let nested = FilesTreePath::entry("src/nested").unwrap();
        tree_event(&navigator, &nested, true, cx);
        let stale = take(&navigator, cx);
        tree_event(&navigator, &src, false, cx);
        tree_event(&navigator, &src, true, cx);
        let replacement = take(&navigator, cx);
        assert_eq!(replacement.path, nested);
        assert_ne!(stale.generation, replacement.generation);
        complete(&navigator, stale, vec![file("src/nested/stale.rs")], cx);
        navigator.read_with(cx, |navigator, _| {
            assert!(
                navigator
                    .model
                    .node(&FilesTreePath::entry("src/nested/stale.rs").unwrap())
                    .is_none()
            );
        });
        complete(
            &navigator,
            replacement,
            vec![file("src/nested/fresh.rs")],
            cx,
        );
        navigator.read_with(cx, |navigator, _| {
            assert_eq!(
                navigator.model.projection().unwrap().children[0].children[0].children[0].name,
                "fresh.rs"
            );
        });
    }

    #[gpui_kit::test]
    fn reopening_parent_dispatches_all_expanded_children(cx: &mut TestAppContext) {
        let (_directory, _, navigator, _, cx) = manual_navigator(cx, Vec::new());
        complete(&navigator, take(&navigator, cx), vec![directory("src")], cx);
        let src = FilesTreePath::entry("src").unwrap();
        tree_event(&navigator, &src, true, cx);
        complete(
            &navigator,
            take(&navigator, cx),
            vec![directory("src/first"), directory("src/second")],
            cx,
        );
        let first = FilesTreePath::entry("src/first").unwrap();
        let second = FilesTreePath::entry("src/second").unwrap();
        tree_event(&navigator, &first, true, cx);
        tree_event(&navigator, &second, true, cx);
        let previous = navigator.read_with(cx, |navigator, _| {
            std::mem::take(&mut *navigator.manual_requests.as_ref().unwrap().borrow_mut())
        });
        assert_eq!(previous.len(), 2);
        tree_event(&navigator, &src, false, cx);
        tree_event(&navigator, &src, true, cx);
        let requests = navigator.read_with(cx, |navigator, _| {
            std::mem::take(&mut *navigator.manual_requests.as_ref().unwrap().borrow_mut())
        });
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].path, first);
        assert_eq!(requests[1].path, second);
        assert_ne!(requests[0].generation, previous[0].generation);
        assert_ne!(requests[1].generation, previous[1].generation);
    }

    #[gpui_kit::test]
    fn empty_directory_remains_collapsible_after_loading(cx: &mut TestAppContext) {
        let (_directory, _harness, navigator, opened, cx) = manual_navigator(cx, Vec::new());
        complete(
            &navigator,
            take(&navigator, cx),
            vec![directory("empty")],
            cx,
        );
        let empty = FilesTreePath::entry("empty").unwrap();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(0usize, cx);
        });
        complete(&navigator, take(&navigator, cx), Vec::new(), cx);
        navigator.read_with(cx, |navigator, _| {
            let item = &navigator.model.projection().unwrap().children[0];
            assert_eq!(item.children[0].kind, TreeProjectionKind::Empty);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find(1usize).label(), Some("Empty folder"));
            window.click(0usize, cx);
        });
        assert!(!navigator.read_with(cx, |navigator, _| {
            navigator.model.node(&empty).unwrap().expanded
        }));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(0usize, cx);
            window.render_frame(cx);
            assert_eq!(window.find(1usize).label(), Some("Empty folder"));
        });
        assert!(navigator.read_with(cx, |navigator, _| {
            navigator.model.node(&empty).unwrap().expanded
        }));
        assert!(opened.borrow().is_empty());
        assert!(navigator.read_with(cx, |navigator, _| {
            navigator
                .manual_requests
                .as_ref()
                .unwrap()
                .borrow()
                .is_empty()
        }));
    }

    #[gpui_kit::test]
    fn locale_copy_reprojects_status_without_changing_filesystem_names(cx: &mut TestAppContext) {
        let (_directory, _, navigator, _, cx) = manual_navigator(cx, Vec::new());
        complete(
            &navigator,
            take(&navigator, cx),
            vec![directory("empty"), file("原始.rs")],
            cx,
        );
        let directory = FilesTreePath::entry("empty").unwrap();
        tree_event(&navigator, &directory, true, cx);
        complete(&navigator, take(&navigator, cx), Vec::new(), cx);
        navigator.update_in(cx, |navigator, _, cx| {
            navigator.set_copy(
                Rc::new(|text| match text {
                    FilesText::EmptyFolder => "localized-empty".into(),
                    _ => "localized-other".into(),
                }),
                cx,
            );
            let items = navigator.model.projection().unwrap();
            assert_eq!(items.children[1].name, "原始.rs");
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find(1usize).label(), Some("localized-empty"));
            assert_eq!(window.find(2usize).label(), Some("原始.rs"));
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn unsupported_filename_row_is_disabled_and_valid_file_opens(cx: &mut TestAppContext) {
        let (_directory, _harness, navigator, opened, cx) = manual_navigator(cx, Vec::new());
        // Service-shaped input keeps this row coverage available on filesystems
        // that cannot store a non-UTF-8 name at all.
        complete(
            &navigator,
            take(&navigator, cx),
            vec![file("valid.txt"), unsupported_file(b"invalid-\xff")],
            cx,
        );
        navigator.read_with(cx, |navigator, cx| {
            let rows = &navigator.model.projection().unwrap().children;
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].name, "valid.txt");
            assert_eq!(
                rows[1].kind,
                TreeProjectionKind::UnsupportedFilename { count: 1 }
            );
            let status_id = navigator
                .rows_by_id
                .iter()
                .find(|(_, (kind, _))| {
                    matches!(kind, TreeProjectionKind::UnsupportedFilename { .. })
                })
                .unwrap()
                .0;
            assert!(!navigator.paths_by_id.contains_key(status_id));
            assert!(navigator.tree.read(cx).index_of(status_id).is_some());
        });
        navigator.update_in(cx, |navigator, _, _| {
            let status = navigator.model.projection().unwrap().children.remove(1);
            assert!(navigator.project(status).is_disabled());
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(1usize, cx);
            window.render_frame(cx);
            window.click(0usize, cx);
        });
        assert_eq!(
            *opened.borrow(),
            vec![WorkspaceFileId::new("valid.txt").unwrap()]
        );
    }

    #[gpui_kit::test]
    fn restored_paths_load_after_parent_and_selection_survives_replacement(
        cx: &mut TestAppContext,
    ) {
        let restored = WorkspaceFileId::new("src").unwrap();
        let (_directory, _, navigator, _, cx) = manual_navigator(cx, vec![restored.clone()]);
        complete(
            &navigator,
            take(&navigator, cx),
            vec![directory("src"), file("README.md")],
            cx,
        );
        let src_request = take(&navigator, cx);
        assert_eq!(src_request.path, FilesTreePath::Entry(restored));
        let readme = FilesTreePath::entry("README.md").unwrap();
        navigator.update_in(cx, |navigator, window, cx| {
            let id = navigator
                .paths_by_id
                .iter()
                .find(|(_, path)| **path == readme)
                .unwrap()
                .0
                .clone();
            let index = navigator.tree.read(cx).index_of(&id).unwrap();
            navigator
                .tree
                .update(cx, |tree, cx| tree.set_selected_index(Some(index), cx));
            navigator.apply_outcome(
                DirectoryOutcome {
                    request: src_request,
                    result: Ok(vec![file("src/main.rs")]),
                },
                window,
                cx,
            );
            assert_eq!(navigator.tree.read(cx).selected_item().unwrap().id, id);
        });
        assert!(navigator.read_with(cx, |navigator, _| {
            navigator
                .model
                .expanded_paths()
                .contains(&WorkspaceFileId::new("src").unwrap())
        }));
    }

    #[gpui_kit::test]
    fn clicking_file_row_opens_once_but_placeholder_and_folder_do_not(cx: &mut TestAppContext) {
        let (_directory, _harness, navigator, opened, cx) = manual_navigator(cx, Vec::new());
        complete(
            &navigator,
            take(&navigator, cx),
            vec![directory("src"), file("README.md")],
            cx,
        );
        let readme = WorkspaceFileId::new("README.md").unwrap();
        // `cx.update` renders the window without leasing the root view, which
        // `harness.update_in` would already hold during the click.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(0usize, cx);
            window.render_frame(cx);
            window.click(1usize, cx);
            window.render_frame(cx);
            window.click(2usize, cx);
        });
        assert_eq!(*opened.borrow(), vec![readme]);
    }

    #[gpui_kit::test]
    fn files_tree_starts_at_project_children_without_root_or_absolute_path(
        cx: &mut TestAppContext,
    ) {
        let (_directory, _harness, navigator, _opened, cx) = manual_navigator(cx, Vec::new());
        complete(
            &navigator,
            take(&navigator, cx),
            vec![directory("src"), file("README.md")],
            cx,
        );
        cx.update(|window, cx| window.render_frame(cx));
        navigator.read_with(cx, |navigator, cx| {
            assert_eq!(navigator.root_label(), Some("/projects/current"));
            assert!(
                !navigator
                    .paths_by_id
                    .values()
                    .any(|path| *path == FilesTreePath::Root)
            );
            let src = FilesTreePath::entry("src").unwrap();
            let id = navigator
                .paths_by_id
                .iter()
                .find(|(_, path)| **path == src)
                .unwrap()
                .0;
            assert_eq!(navigator.tree.read(cx).index_of(id), Some(0));
        });
        cx.update(|window, _| {
            assert!(window.try_find("files-card-heading").is_none());
            assert!(window.try_find("files-card-root").is_none());
            assert_eq!(window.find(0usize).label(), Some("src"));
            assert_eq!(window.find(1usize).label(), Some("README.md"));
        });
    }
}
