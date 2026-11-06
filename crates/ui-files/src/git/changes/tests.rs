use gpui_kit::component::tree::TreeItem;
use octarium_api::git::GitChange;

use super::*;

fn row(path: &[u8], staged: bool) -> ChangeRow {
    ChangeRow {
        id: format!("{}-{path:?}", if staged { "index" } else { "worktree" }).into(),
        label: tree::label(path),
        path: GitPath::new(path.to_vec()).unwrap(),
        file: None,
        disk_file: None,
        staged,
        change: if staged {
            GitChange::Added
        } else {
            GitChange::Modified
        },
        conflict: false,
        mutable: true,
    }
}
fn leaves(items: &[TreeItem]) -> Vec<SharedString> {
    items
        .iter()
        .flat_map(|item| {
            if item.is_folder() {
                leaves(&item.children)
            } else {
                vec![item.id.clone()]
            }
        })
        .collect()
}

#[test]
fn projection_groups_layers_and_uses_basename_leaves_with_exact_authority() {
    let mut conflict = row(b"conflicted", false);
    conflict.conflict = true;
    let rows = vec![
        row(b"src/deep/main.rs", false),
        row(b"src/deep/main.rs", true),
        row(b"root.txt", false),
        conflict,
    ];
    let items = tree::items(&rows, &HashSet::new(), SupportedLocale::EnUs);
    assert_eq!(items.len(), 3);
    for (group, item) in items.iter().enumerate() {
        assert_eq!(item.id.as_ref(), format!("git-change-group-{group}"));
        assert!(item.is_expanded());
    }
    let unstaged = &items[1].children;
    assert_eq!(
        unstaged[0].label.as_ref(),
        "src",
        "directories precede files"
    );
    assert_eq!(unstaged[1].label.as_ref(), "root.txt");
    assert_eq!(unstaged[0].children[0].label.as_ref(), "deep");
    assert_eq!(
        unstaged[0].children[0].children[0].label.as_ref(),
        "main.rs"
    );
    assert_eq!(unstaged[0].children[0].children[0].id, rows[0].id);
    let mut actual = leaves(&items);
    actual.sort();
    let mut expected = rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
    expected.sort();
    assert_eq!(
        actual, expected,
        "directories and headings never become command rows"
    );
}

#[test]
fn raw_paths_keep_distinct_identity_and_file_directory_overlap_keeps_both_leaves() {
    let rows = vec![
        row(b"old", false),
        row(b"old/new.txt", false),
        row(b"raw-\xff/a", false),
        row(b"raw-\xfe/a", false),
    ];
    let items = tree::items(&rows, &HashSet::new(), SupportedLocale::EnUs);
    let old = &items[0].children[0];
    assert_eq!(old.label.as_ref(), "old");
    assert!(old.is_folder());
    assert_eq!(old.children.len(), 2);
    assert_eq!(old.children[0].id, rows[0].id);
    assert_ne!(
        tree::directory_id(1, b"raw-\xff"),
        tree::directory_id(1, b"raw-\xfe")
    );
    assert_eq!(leaves(&items).len(), rows.len());
    assert_eq!(
        tree::label(b"a\nb"),
        "a\\nb",
        "control bytes cannot create extra visual rows"
    );
}

#[gpui_kit::test]
fn sync_preserves_visible_selection_and_disclosure_without_reopening_ancestors(
    cx: &mut gpui_kit::TestAppContext,
) {
    let view = cx.new(ChangeTree::new);
    let rows = vec![row(b"src/main.rs", false), row(b"root", false)];
    view.update(cx, |view, cx| {
        view.sync(
            rows.clone(),
            false,
            MessageId::GitClean,
            SupportedLocale::EnUs,
            cx,
        );
        view.tree.update(cx, |tree, cx| {
            let ix = tree.index_of(&rows[0].id).unwrap();
            tree.set_selected_index(Some(ix), cx);
        });
        view.sync(
            rows.clone(),
            true,
            MessageId::GitClean,
            SupportedLocale::EnUs,
            cx,
        );
        assert_eq!(view.tree.read(cx).selected_item().unwrap().id, rows[0].id);
        view.collapsed.insert(tree::directory_id(1, b"src"));
        view.sync(
            rows.clone(),
            false,
            MessageId::GitClean,
            SupportedLocale::ZhCn,
            cx,
        );
        assert!(view.tree.read(cx).index_of(&rows[0].id).is_none());
        assert!(view.tree.read(cx).selected_item().is_none());
        let dir = view
            .tree
            .read(cx)
            .index_of(&tree::directory_id(1, b"src"))
            .unwrap();
        assert!(!view.tree.read(cx).entry(dir).unwrap().is_expanded());
    });
}

#[gpui_kit::test]
fn painted_tree_keeps_folder_keys_actions_and_compact_aligned_geometry(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::{px, size, test::TestWindowExt as _};
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let rows = vec![
        row(
            b"src/long-file-name-with-complete-accessible-identity.rs",
            false,
        ),
        row(b"root.txt", false),
        row(b"src/one/two/three/four/deep.rs", false),
    ];
    let leaf = rows[0].id.clone();
    let root = rows[1].id.clone();
    let deep = rows[2].id.clone();
    let dir = tree::directory_id(1, b"src");
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = ChangeTree::new(cx);
        view.sync(
            rows.clone(),
            false,
            MessageId::GitClean,
            SupportedLocale::EnUs,
            cx,
        );
        view
    });
    for (width, rem) in [(320., 14.), (320., 18.), (240., 18.), (180., 18.)] {
        cx.simulate_resize(size(px(width), px(400.)));
        cx.update(|window, cx| {
            window.set_rem_size(px(rem));
            window.render_frame(cx);
            window.render_frame(cx);
            let panel = window.find("git-changes-tree").bounds();
            let folder_name = window.find(format!("git-change-name-{dir}")).bounds();
            let root_name = window.find(format!("git-change-name-{root}")).bounds();
            assert_eq!(
                folder_name.left(),
                root_name.left(),
                "root files and folders align"
            );
            for id in [&leaf, &root, &deep] {
                let row = window.find(id.to_string()).bounds();
                let name = window.find(format!("git-change-name-{id}")).bounds();
                let icon = window.find(format!("git-change-icon-{id}")).bounds();
                let status = window.find(format!("git-change-status-{id}")).bounds();
                let open = window.find(format!("open-{id}")).bounds();
                let mutate = window.find(format!("mutate-{id}")).bounds();
                assert_eq!(row.size.height, px(rem * 1.75));
                assert!(
                    name.size.width > px(0.),
                    "filename retains a shrinkable lane at {width}px"
                );
                assert!(status.right() <= open.left() && open.right() <= mutate.left());
                assert!(
                    mutate.right() <= panel.right(),
                    "commands stay inside the tree at {width}px"
                );
                assert_eq!(icon.size.width, px(rem));
                let epsilon = px(1.) / window.scale_factor();
                assert!((icon.center().y - name.center().y).abs() <= epsilon);
                assert!(name.right() <= status.left());
            }
            if width == 320. {
                let root_icon = window.find(format!("git-change-icon-{root}")).bounds();
                let deep_icon = window.find(format!("git-change-icon-{deep}")).bounds();
                let epsilon = px(1.) / window.scale_factor();
                assert!(
                    (deep_icon.left() - root_icon.left() - px(2.5 * rem)).abs() <= epsilon,
                    "five path levels use compact half-rem indentation"
                );
            }
            assert!(
                window
                    .find(leaf.to_string())
                    .label()
                    .unwrap()
                    .contains("src/long-file-name")
            );
        });
    }
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let ix = view.tree.read(cx).index_of(&dir).unwrap();
            view.tree
                .update(cx, |tree, cx| tree.set_selected_index(Some(ix), cx));
            view.focus(window, cx);
        });
        window.render_frame(cx);
        window.press("left", cx);
        window.render_frame(cx);
        assert!(window.try_find(leaf.to_string()).is_none());
        window.press("right", cx);
        window.render_frame(cx);
        assert!(window.try_find(leaf.to_string()).is_some());
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            window.try_find(leaf.to_string()).is_none(),
            "folder Enter reaches stock disclosure"
        );
    });
    view.update(cx, |view, cx| {
        view.sync(rows, true, MessageId::GitClean, SupportedLocale::ZhCn, cx);
        assert!(
            view.tree.read(cx).index_of(&leaf).is_none(),
            "snapshot/locale refresh retains real user collapse"
        );
        assert_eq!(view.tree.read(cx).selected_item().unwrap().id, dir);
    });
}
