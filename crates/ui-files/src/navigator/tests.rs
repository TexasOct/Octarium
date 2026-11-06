mod structure_watch;

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, component::tree::TreeEvent, div,
    test::TestWindowExt as _,
};
use octarium_domain::workspace::WorkspaceFileId;

use super::{
    DirectoryOutcome, FileOpenCommand, FilesNavigator, TreeProjectionKind,
    projection::TreeProjectionModel as _,
};
use crate::{FilesTreePath, WorkspaceNode, WorkspaceService, copy::FilesText};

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
    use std::{ffi::OsString, os::unix::ffi::OsStringExt as _};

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
    let service = WorkspaceService::new(octarium_domain::workspace::WorkspaceId::new(), |_| {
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

fn take(navigator: &Entity<FilesNavigator>, cx: &mut VisualTestContext) -> super::TreeLoadRequest {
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

#[test]
fn expansion_dispatches_only_expanded_branches_and_projects_sentinel_without_gpui() {
    use octarium_domain::workspace::WorkspaceId;

    let mut model = super::model::FilesTreeModel::new(WorkspaceId::new(), "root", Vec::new());
    let root = model.begin_root_load().unwrap();
    model.apply_loaded(&root, vec![directory("src")]).unwrap();
    let projection = model.projection().unwrap();
    assert_eq!(
        projection.children[0].children[0].kind,
        TreeProjectionKind::Sentinel
    );
    let src = FilesTreePath::entry("src").unwrap();
    let requests = model.expand(&src).unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, src);
}

#[test]
fn collapse_and_teardown_reject_late_outcomes_without_gpui() {
    use octarium_domain::workspace::WorkspaceId;

    let mut model = super::model::FilesTreeModel::new(WorkspaceId::new(), "root", Vec::new());
    let root = model.begin_root_load().unwrap();
    model
        .apply_loaded(&root.clone(), vec![directory("src")])
        .unwrap();
    let src = FilesTreePath::entry("src").unwrap();
    let pending = model.expand(&src).unwrap().pop().unwrap();
    model.collapse(&src).unwrap();
    let replacement = model.expand(&src).unwrap().pop().unwrap();
    assert_ne!(pending.generation, replacement.generation);
    model
        .apply_loaded(&pending, vec![file("src/stale.rs")])
        .unwrap();
    assert!(
        model
            .node(&FilesTreePath::entry("src/stale.rs").unwrap())
            .is_none()
    );
    model.teardown();
    let _ = model.apply_loaded(&replacement, vec![file("src/late.rs")]);
    let _ = model.apply_loaded(&root, vec![file("late.rs")]);
    assert!(model.projection().is_none());
}

#[test]
fn reopening_cached_parent_dispatches_new_descendant_generation_without_gpui() {
    use octarium_domain::workspace::WorkspaceId;

    let mut model = super::model::FilesTreeModel::new(WorkspaceId::new(), "root", Vec::new());
    let root = model.begin_root_load().unwrap();
    model.apply_loaded(&root, vec![directory("src")]).unwrap();
    let src = FilesTreePath::entry("src").unwrap();
    let src_load = model.expand(&src).unwrap().pop().unwrap();
    model
        .apply_loaded(&src_load, vec![directory("src/nested")])
        .unwrap();
    let nested = FilesTreePath::entry("src/nested").unwrap();
    let stale = model.expand(&nested).unwrap().pop().unwrap();
    model.collapse(&src).unwrap();
    let mut requests = model.expand(&src).unwrap();
    assert_eq!(requests.len(), 2);
    let parent = requests.remove(0);
    assert_eq!(parent.path, src);
    model
        .apply_loaded(&parent, vec![directory("src/nested")])
        .unwrap();
    let replacement = requests.remove(0);
    assert_eq!(replacement.path, nested);
    assert_ne!(stale.generation, replacement.generation);
    model
        .apply_loaded(&stale, vec![file("src/nested/stale.rs")])
        .unwrap();
    assert!(
        model
            .node(&FilesTreePath::entry("src/nested/stale.rs").unwrap())
            .is_none()
    );
    model
        .apply_loaded(&replacement, vec![file("src/nested/fresh.rs")])
        .unwrap();
    assert_eq!(
        model.projection().unwrap().children[0].children[0].children[0].name,
        "fresh.rs"
    );
}

#[test]
fn reopening_parent_dispatches_all_expanded_children_without_gpui() {
    use octarium_domain::workspace::WorkspaceId;

    let mut model = super::model::FilesTreeModel::new(WorkspaceId::new(), "root", Vec::new());
    let root = model.begin_root_load().unwrap();
    model.apply_loaded(&root, vec![directory("src")]).unwrap();
    let src = FilesTreePath::entry("src").unwrap();
    let src_load = model.expand(&src).unwrap().pop().unwrap();
    model
        .apply_loaded(
            &src_load,
            vec![directory("src/first"), directory("src/second")],
        )
        .unwrap();
    let first = FilesTreePath::entry("src/first").unwrap();
    let second = FilesTreePath::entry("src/second").unwrap();
    let first_load = model.expand(&first).unwrap().pop().unwrap();
    let second_load = model.expand(&second).unwrap().pop().unwrap();
    let previous = [first_load.generation, second_load.generation];
    model.collapse(&src).unwrap();
    let requests = model.expand(&src).unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].path, src);
    assert_eq!(requests[1].path, first);
    assert_eq!(requests[2].path, second);
    assert_ne!(requests[1].generation, previous[0]);
    assert_ne!(requests[2].generation, previous[1]);
}

#[gpui_kit::test]
fn empty_directory_toggles_without_placeholder_or_moving_siblings(cx: &mut TestAppContext) {
    let (_directory, _harness, navigator, opened, cx) = manual_navigator(cx, Vec::new());
    complete(
        &navigator,
        take(&navigator, cx),
        vec![directory("empty"), file("README.md")],
        cx,
    );
    let empty = FilesTreePath::entry("empty").unwrap();
    let mut sibling_bounds = None;
    cx.update(|window, cx| {
        window.render_frame(cx);
        sibling_bounds = Some(window.find(1usize).bounds());
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(0usize, cx);
    });
    complete(&navigator, take(&navigator, cx), Vec::new(), cx);
    navigator.read_with(cx, |navigator, _| {
        let item = &navigator.model.projection().unwrap().children[0];
        assert!(
            item.children.is_empty(),
            "empty folders have no synthetic children"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(1usize).label(), Some("README.md"));
        assert_eq!(window.find(1usize).bounds(), sibling_bounds.unwrap());
        assert!(window.try_find(2usize).is_none());
        window.click(0usize, cx);
    });
    assert!(!navigator.read_with(cx, |navigator, _| {
        navigator.model.node(&empty).unwrap().expanded
    }));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(0usize, cx);
        window.render_frame(cx);
        assert_eq!(window.find(1usize).label(), Some("README.md"));
        assert_eq!(window.find(1usize).bounds(), sibling_bounds.unwrap());
        window.press("left", cx);
        assert_eq!(window.find(("files-row", 0usize)).expanded(), Some(false));
        window.press("right", cx);
        assert_eq!(window.find(("files-row", 0usize)).expanded(), Some(true));
        assert_eq!(window.find(1usize).bounds(), sibling_bounds.unwrap());
        assert!(window.try_find(2usize).is_none());
    });
    assert!(navigator.read_with(cx, |navigator, _| {
        navigator.model.node(&empty).unwrap().expanded
    }));
    assert!(opened.borrow().is_empty());
    assert!(
        !navigator.read_with(cx, |navigator, _| navigator
            .take_manual_requests()
            .is_empty()),
        "reopening an unwatched directory revalidates without a placeholder"
    );
}

#[gpui_kit::test]
fn git_directory_decorations_survive_lazy_disclosure_and_clear_on_refresh(cx: &mut TestAppContext) {
    use crate::git::model::GitTone;

    let (_, _, navigator, opened, cx) = manual_navigator(cx, Vec::new());
    complete(
        &navigator,
        take(&navigator, cx),
        vec![directory("clean"), directory("src")],
        cx,
    );
    navigator.update(cx, |navigator, cx| {
        navigator.set_git(
            [
                ("src", "2"),
                ("src/deep", "2"),
                ("src/deep/one.rs", "·M"),
                ("src/deep/two.rs", "·M"),
            ]
            .map(|(path, marker)| {
                (
                    WorkspaceFileId::new(path).unwrap(),
                    super::GitDecoration {
                        marker: marker.into(),
                        conflict: false,
                        tone: Some(GitTone::Modified),
                    },
                )
            })
            .into(),
            cx,
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("files-row", 0usize)).label(), Some("clean"));
        assert_eq!(
            window.find(("files-row", 1usize)).label(),
            Some("src · Git 2")
        );
        window.click(1usize, cx);
        window.press("right", cx);
    });
    complete(
        &navigator,
        take(&navigator, cx),
        vec![directory("src/deep")],
        cx,
    );
    navigator.read_with(cx, |navigator, _| {
        for (id, decoration) in navigator.git_rows.iter() {
            assert!(matches!(navigator.paths_by_id[id], FilesTreePath::Entry(_)));
            assert_eq!(decoration.tone, Some(GitTone::Modified));
        }
        assert_eq!(navigator.git_rows.len(), 2);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("files-row", 2usize)).label(),
            Some("deep · Git 2")
        );
        window.press("left", cx);
        assert!(window.try_find(("files-row", 2usize)).is_none());
        assert_eq!(
            window.find(("files-row", 1usize)).label(),
            Some("src · Git 2")
        );
    });
    navigator.update(cx, |navigator, cx| {
        navigator.set_git(Default::default(), cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("files-row", 1usize)).label(), Some("src"));
    });
    assert!(navigator.read_with(cx, |navigator, _| navigator.git_rows.is_empty()));
    assert!(
        opened.borrow().is_empty(),
        "Git decoration does not open a folder"
    );
}

#[test]
fn empty_workspace_projects_no_placeholder_rows_without_gpui() {
    use octarium_domain::workspace::WorkspaceId;

    let mut model = super::model::FilesTreeModel::new(WorkspaceId::new(), "root", Vec::new());
    let request = model.begin_root_load().unwrap();
    model.apply_loaded(&request, Vec::new()).unwrap();
    assert!(model.projection().unwrap().children.is_empty());
}

#[gpui_kit::test]
fn nested_empty_folder_preserves_navigation_and_cached_disclosure(cx: &mut TestAppContext) {
    let (_directory, _harness, navigator, opened, cx) =
        manual_navigator(cx, vec![WorkspaceFileId::new("src").unwrap()]);
    complete(&navigator, take(&navigator, cx), vec![directory("src")], cx);
    complete(
        &navigator,
        take(&navigator, cx),
        vec![directory("src/empty"), file("src/next.rs")],
        cx,
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(1usize, cx);
    });
    complete(&navigator, take(&navigator, cx), Vec::new(), cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let next = window.find(2usize).bounds();
        for _ in 0..3 {
            window.press("left", cx);
            assert_eq!(window.find(("files-row", 1usize)).expanded(), Some(false));
            window.press("right", cx);
            assert_eq!(window.find(("files-row", 1usize)).expanded(), Some(true));
            assert_eq!(window.find(2usize).bounds(), next);
        }
        // Collapsing/reopening the real parent retains the empty child's state.
        window.click(0usize, cx);
        window.press("right", cx);
        assert_eq!(window.find(("files-row", 1usize)).expanded(), Some(true));
        window.press("down", cx);
        window.press("down", cx);
        assert_eq!(window.find(2usize).selected(), Some(true));
        window.press("right", cx); // A real file remains a leaf.
        window.click(2usize, cx);
    });
    assert_eq!(
        *opened.borrow(),
        vec![WorkspaceFileId::new("src/next.rs").unwrap()]
    );
    assert!(
        !navigator.read_with(cx, |navigator, _| navigator
            .take_manual_requests()
            .is_empty()),
        "reopening cached branches reconciles the unwatched interval"
    );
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
    // Loading is a real status row; empty folders no longer add localized rows.
    navigator.update_in(cx, |navigator, _, cx| {
        navigator.set_copy(
            Rc::new(|text| match text {
                FilesText::Loading => "localized-loading".into(),
                _ => "localized-other".into(),
            }),
            cx,
        );
        let items = navigator.model.projection().unwrap();
        assert_eq!(items.children[1].name, "原始.rs");
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(1usize).label(), Some("localized-loading"));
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
            .find(|(_, (kind, _))| matches!(kind, TreeProjectionKind::UnsupportedFilename { .. }))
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
fn restored_paths_load_after_parent_and_selection_survives_replacement(cx: &mut TestAppContext) {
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
fn compact_tree_render_geometry_scales_and_truncates_without_losing_names(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};

    let restored = ["src", "src/one", "src/one/two"]
        .map(|path| WorkspaceFileId::new(path).unwrap())
        .to_vec();
    let (_directory, _harness, navigator, opened, cx) = manual_navigator(cx, restored);
    let long_name = "a-very-long-filename-包含完整名称-that-must-remain-accessible.rs";
    complete(
        &navigator,
        take(&navigator, cx),
        vec![directory("src"), file(".DS_Store")],
        cx,
    );
    complete(
        &navigator,
        take(&navigator, cx),
        vec![directory("src/one")],
        cx,
    );
    complete(
        &navigator,
        take(&navigator, cx),
        vec![directory("src/one/two")],
        cx,
    );
    let deep_file = format!("src/one/two/{long_name}");
    complete(
        &navigator,
        take(&navigator, cx),
        vec![directory("src/one/two/folder"), file(&deep_file)],
        cx,
    );
    let indices = navigator.read_with(cx, |navigator, cx| {
        ["src", ".DS_Store", "src/one/two/folder", &deep_file].map(|path| {
            let path = FilesTreePath::entry(path).unwrap();
            let id = navigator
                .paths_by_id
                .iter()
                .find(|(_, candidate)| **candidate == path)
                .unwrap()
                .0;
            navigator.tree.read(cx).index_of(id).unwrap()
        })
    });
    let [folder, dotfile, deep_folder, deep] = indices;
    for (rem, width) in [(14., 320.), (16., 320.), (20., 320.), (20., 180.)] {
        cx.simulate_resize(size(px(width), px(400.)));
        cx.update(|window, cx| {
            window.set_rem_size(px(rem));
            window.render_frame(cx);
            let panel = window.find("files-card").bounds();
            for ix in indices {
                let row = window.find(("files-row", ix)).bounds();
                let icon = window.find(("files-row-icon", ix)).bounds();
                let label = window.find(("files-row-label", ix)).bounds();
                assert_eq!(row.size.height, px(rem * 1.75));
                assert_eq!(row.left() - panel.left(), px(rem * 0.5));
                assert_eq!(panel.right() - row.right(), px(rem * 0.5));
                assert_eq!(icon.size.width, px(rem));
                // rem14 produces half-device-pixel gaps and centre lines;
                // compare resolved boxes within one physical pixel.
                let epsilon = px(1.) / window.scale_factor();
                assert!((label.left() - icon.right() - px(rem * 0.375)).abs() <= epsilon);
                assert!((icon.center().y - row.center().y).abs() <= epsilon);
                let body = octarium_ui_theme::typography::BODY_MEDIUM;
                let body_scale = px(rem) / octarium_ui_theme::typography::DEFAULT_INTERFACE_REM;
                assert!((label.size.height - body.line_height * body_scale).abs() <= epsilon);
                assert!(label.top() >= row.top() && label.bottom() <= row.bottom());
                assert!(label.size.width > px(0.), "label lost its shrinkable lane");
                assert!(label.right() <= row.right());
            }
            let label = |ix| window.find(("files-row-label", ix)).bounds();
            assert_eq!(label(folder).left(), label(dotfile).left());
            assert_eq!(label(deep_folder).left(), label(deep).left());
            assert_eq!(label(deep).left() - label(folder).left(), px(3. * rem));
            assert_eq!(window.find(deep).label(), Some(long_name));
            assert_eq!(window.find(("files-row", deep)).label(), Some(long_name));
            assert_eq!(window.find(dotfile).label(), Some(".DS_Store"));
            // Hit the production row near its trailing edge, not just its
            // label center; the full compact row must retain its real action.
            let row = window.find(("files-row", deep)).bounds();
            window.click_at(
                ("files-row", deep),
                gpui_kit::point(row.size.width - px(2.), row.size.height / 2.),
                cx,
            );
            window.hover(dotfile, cx);
            assert_eq!(window.find(deep).selected(), Some(true));
        });
    }
    assert_eq!(opened.borrow().len(), 4);
    assert!(
        opened
            .borrow()
            .iter()
            .all(|id| id == &WorkspaceFileId::new(&deep_file).unwrap())
    );
}

#[gpui_kit::test]
fn compact_tree_keeps_keyboard_expansion_selection_and_pointer_open(cx: &mut TestAppContext) {
    let (_directory, _harness, navigator, opened, cx) = manual_navigator(cx, Vec::new());
    complete(
        &navigator,
        take(&navigator, cx),
        vec![directory("src"), file("README.md")],
        cx,
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(0usize, cx);
    });
    complete(
        &navigator,
        take(&navigator, cx),
        vec![file("src/main.rs")],
        cx,
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.press("left", cx);
        assert_eq!(window.find(0usize).expanded(), Some(false));
        window.press("right", cx);
        assert_eq!(window.find(0usize).expanded(), Some(true));
        window.press("down", cx);
        assert_eq!(window.find(1usize).label(), Some("main.rs"));
        assert_eq!(window.find(1usize).selected(), Some(true));
        window.hover(2usize, cx);
        assert_eq!(window.find(1usize).selected(), Some(true));
        window.click(1usize, cx);
    });
    assert_eq!(
        *opened.borrow(),
        vec![WorkspaceFileId::new("src/main.rs").unwrap()]
    );
}

#[gpui_kit::test]
fn files_tree_starts_at_project_children_without_root_or_absolute_path(cx: &mut TestAppContext) {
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

#[gpui_kit::test]
fn watch_refresh_preserves_selection_expansion_and_rejects_paused_results(cx: &mut TestAppContext) {
    let (_, _, navigator, _, cx) = manual_navigator(cx, vec![]);
    let root = take(&navigator, cx);
    complete(
        &navigator,
        root,
        vec![directory("src"), file("keep.txt")],
        cx,
    );
    tree_event(&navigator, &FilesTreePath::entry("src").unwrap(), true, cx);
    let src = take(&navigator, cx);
    complete(&navigator, src, vec![file("src/keep.rs")], cx);
    let selected = navigator.update(cx, |navigator, cx| {
        let id = navigator
            .paths_by_id
            .iter()
            .find(|(_, path)| **path == FilesTreePath::entry("src/keep.rs").unwrap())
            .unwrap()
            .0
            .clone();
        navigator.tree.update(cx, |tree, cx| {
            tree.set_selected_index(tree.index_of(&id), cx)
        });
        id
    });
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.apply_changes(
            crate::DirectoryChanges {
                all: true,
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let requests = navigator.read_with(cx, |navigator, _| navigator.take_manual_requests());
    assert_eq!(requests.len(), 2);
    navigator.read_with(cx, |navigator, cx| {
        assert_eq!(
            navigator.tree.read(cx).selected_item().unwrap().id,
            selected
        )
    });
    let old = requests
        .into_iter()
        .find(|request| request.path == FilesTreePath::Root)
        .unwrap();
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_active(false, window, cx)
    });
    complete(&navigator, old.clone(), vec![file("stale.txt")], cx);
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_active(true, window, cx)
    });
    let fresh = navigator.read_with(cx, |navigator, _| navigator.take_manual_requests());
    let root = fresh
        .into_iter()
        .find(|request| request.path == FilesTreePath::Root)
        .unwrap();
    assert_ne!(root.workspace_generation, old.workspace_generation);
    complete(&navigator, old, vec![file("stale.txt")], cx);
    complete(
        &navigator,
        root,
        vec![directory("src"), file("added.txt")],
        cx,
    );
    navigator.read_with(cx, |navigator, cx| {
        assert!(
            navigator
                .model
                .node(&FilesTreePath::entry("stale.txt").unwrap())
                .is_none()
        );
        assert!(
            navigator
                .model
                .node(&FilesTreePath::entry("added.txt").unwrap())
                .is_some()
        );
        assert!(
            navigator
                .model
                .node(&FilesTreePath::entry("src").unwrap())
                .unwrap()
                .expanded
        );
        assert_eq!(
            navigator.tree.read(cx).selected_item().unwrap().id,
            selected
        );
    });
}

#[gpui_kit::test]
fn watcher_is_dropped_on_suspend_teardown_and_entity_release(cx: &mut TestAppContext) {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    struct Watch(Arc<AtomicUsize>);
    impl crate::DirectoryWatch for Watch {
        fn poll(&mut self) -> Option<crate::DirectoryChanges> {
            None
        }
    }
    impl Drop for Watch {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    cx.update(gpui_kit::init);
    let live = Arc::new(AtomicUsize::new(0));
    let counter = live.clone();
    let service =
        WorkspaceService::new(octarium_domain::workspace::WorkspaceId::new(), |_| Ok(vec![]))
            .with_watch(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(Watch(counter.clone())))
            });
    let (host, cx) = cx.add_window_view(|window, cx| Harness {
        navigator: cx.new(|cx| {
            FilesNavigator::new(service, "root", [], Rc::new(|_, _, _| {}), window, cx).unwrap()
        }),
    });
    let navigator = host.read_with(cx, |host, _| host.navigator.clone());
    assert_eq!(live.load(Ordering::SeqCst), 1);
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_active(false, window, cx)
    });
    cx.run_until_parked();
    assert_eq!(live.load(Ordering::SeqCst), 0);
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_active(true, window, cx)
    });
    assert_eq!(live.load(Ordering::SeqCst), 1);
    navigator.update(cx, |navigator, cx| navigator.teardown(cx));
    cx.run_until_parked();
    assert_eq!(live.load(Ordering::SeqCst), 0);
    // A second retained entity is released without explicit teardown.
    let counter = live.clone();
    let service =
        WorkspaceService::new(octarium_domain::workspace::WorkspaceId::new(), |_| Ok(vec![]))
            .with_watch(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(Watch(counter.clone())))
            });
    let detached = cx.update(|window, cx| {
        cx.new(|cx| {
            FilesNavigator::new(service, "root", [], Rc::new(|_, _, _| {}), window, cx).unwrap()
        })
    });
    assert_eq!(live.load(Ordering::SeqCst), 1);
    let weak = detached.downgrade();
    drop(detached);
    cx.update(|_, _| {}); // Flush GPUI's deferred entity release effects.
    cx.run_until_parked();
    assert!(weak.upgrade().is_none());
    assert_eq!(live.load(Ordering::SeqCst), 0);
}

#[gpui_kit::test]
fn same_workspace_root_rebind_rejects_old_scan_and_restarts_watch(cx: &mut TestAppContext) {
    let (_, _, navigator, _, cx) = manual_navigator(cx, vec![]);
    let old = take(&navigator, cx);
    let workspace = old.workspace_id.clone();
    navigator.update_in(cx, |navigator, window, cx| {
        navigator
            .rebind(
                WorkspaceService::new(workspace, |_| Ok(vec![])),
                "replacement".into(),
                window,
                cx,
            )
            .unwrap();
    });
    let fresh = take(&navigator, cx);
    complete(&navigator, old, vec![file("wrong-root.txt")], cx);
    complete(&navigator, fresh, vec![file("current-root.txt")], cx);
    navigator.read_with(cx, |navigator, _| {
        assert_eq!(navigator.root_label(), Some("replacement"));
        assert!(
            navigator
                .model
                .node(&FilesTreePath::entry("wrong-root.txt").unwrap())
                .is_none()
        );
        assert!(
            navigator
                .model
                .node(&FilesTreePath::entry("current-root.txt").unwrap())
                .is_some()
        );
    });
}

#[gpui_kit::test]
fn idle_watch_mailbox_ticks_do_not_schedule_directory_io(cx: &mut TestAppContext) {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    struct Quiet;
    impl crate::DirectoryWatch for Quiet {
        fn poll(&mut self) -> Option<crate::DirectoryChanges> {
            None
        }
    }
    cx.update(gpui_kit::init);
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let service = WorkspaceService::new(octarium_domain::workspace::WorkspaceId::new(), move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(vec![])
    })
    .with_watch(|| Ok(Box::new(Quiet)));
    let (_, cx) = cx.add_window_view(|window, cx| Harness {
        navigator: cx.new(|cx| {
            FilesNavigator::new(service, "root", [], Rc::new(|_, _, _| {}), window, cx).unwrap()
        }),
    });
    cx.run_until_parked();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    for _ in 0..100 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "idle wake must never read/stat the project"
    );
}

#[gpui_kit::test]
fn real_dispatch_result_held_across_rebind_is_stale(cx: &mut TestAppContext) {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    cx.update(gpui_kit::init);
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let workspace = octarium_domain::workspace::WorkspaceId::new();
    let service = WorkspaceService::new(workspace.clone(), move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(vec![file("old-root.txt")])
    });
    let (host, cx) = cx.add_window_view(|window, cx| {
        let navigator = cx.new(|cx| {
            FilesNavigator::new(service, "old", [], Rc::new(|_, _, _| {}), window, cx).unwrap()
        });
        navigator.update(cx, |navigator, _| {
            navigator.held_outcomes = Some(RefCell::new(vec![]))
        });
        Harness { navigator }
    });
    let navigator = host.read_with(cx, |host, _| host.navigator.clone());
    cx.run_until_parked();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "real background listing must run, not a fabricated manual reply"
    );
    let old = navigator.update(cx, |navigator, _| {
        let mut held = navigator.held_outcomes.take().unwrap().into_inner();
        assert_eq!(held.len(), 1);
        held.pop().unwrap()
    });
    navigator.update_in(cx, |navigator, window, cx| {
        navigator
            .rebind(
                WorkspaceService::new(workspace, |_| Ok(vec![file("new-root.txt")])),
                "new".into(),
                window,
                cx,
            )
            .unwrap()
    });
    cx.run_until_parked();
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.apply_outcome(old, window, cx)
    });
    navigator.read_with(cx, |navigator, _| {
        assert!(
            navigator
                .model
                .node(&FilesTreePath::entry("new-root.txt").unwrap())
                .is_some()
        );
        assert!(
            navigator
                .model
                .node(&FilesTreePath::entry("old-root.txt").unwrap())
                .is_none()
        );
        assert_eq!(navigator.root_label(), Some("new"));
    });
}

#[gpui_kit::test]
fn bursts_during_real_dispatch_coalesce_without_restarting_io(cx: &mut TestAppContext) {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    cx.update(gpui_kit::init);
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let service = WorkspaceService::new(octarium_domain::workspace::WorkspaceId::new(), move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(vec![file("retained.txt")])
    });
    let (host, cx) = cx.add_window_view(|window, cx| {
        let navigator = cx.new(|cx| {
            FilesNavigator::new(service, "root", [], Rc::new(|_, _, _| {}), window, cx).unwrap()
        });
        navigator.update(cx, |navigator, _| {
            navigator.held_outcomes = Some(RefCell::new(vec![]))
        });
        Harness { navigator }
    });
    let navigator = host.read_with(cx, |host, _| host.navigator.clone());
    cx.run_until_parked();
    navigator.update_in(cx, |navigator, window, cx| {
        for ix in 0..10_000 {
            navigator.apply_changes(
                crate::DirectoryChanges::new(vec![format!("dir-{ix}").into()], false, None),
                window,
                cx,
            );
        }
        let pending = navigator.watch_pending.as_ref().unwrap();
        assert!(pending.all);
        assert!(pending.directories.is_empty());
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    navigator.update_in(cx, |navigator, window, cx| {
        let old = navigator
            .held_outcomes
            .take()
            .unwrap()
            .into_inner()
            .pop()
            .unwrap();
        navigator.apply_outcome(old, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "one pending reconciliation, not one read per event"
    );
    navigator.read_with(cx, |navigator, _| {
        assert!(navigator.tasks.is_empty());
        assert!(navigator.watch_pending.is_none());
        assert!(
            navigator
                .model
                .node(&FilesTreePath::entry("retained.txt").unwrap())
                .is_some()
        );
    });
}

#[gpui_kit::test]
fn watch_failure_is_visible_localized_and_clears_on_recovery(cx: &mut TestAppContext) {
    let (_, _, navigator, _, cx) = manual_navigator(cx, vec![]);
    let root = take(&navigator, cx);
    complete(&navigator, root, vec![file("keep.txt")], cx);
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.apply_changes(
            crate::DirectoryChanges::new(vec![], false, Some("native unavailable".into())),
            window,
            cx,
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("files-watch-error").visible());
        assert!(
            window
                .find("files-watch-error")
                .label()
                .unwrap()
                .starts_with("File monitoring interrupted")
        );
    });
    navigator.update(cx, |navigator, cx| {
        navigator.set_copy(
            crate::copy::localized_copy(octarium_domain::settings::locale::SupportedLocale::ZhCn),
            cx,
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find("files-watch-error")
                .label()
                .unwrap()
                .starts_with("文件监听中断")
        );
    });
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.apply_changes(crate::DirectoryChanges::default(), window, cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("files-watch-error").is_none());
    });
}
