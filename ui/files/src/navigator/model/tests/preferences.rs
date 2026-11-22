use octarium_domain::settings::file_tree::{
    FileTreePreferences, FileTreeSortDirection as Direction, FileTreeSortField as Field,
};

use super::*;

fn names(model: &FilesTreeModel) -> Vec<String> {
    model
        .projection()
        .unwrap()
        .children
        .into_iter()
        .map(|child| child.name)
        .collect()
}
fn timed(path: &str, modified: Option<u64>) -> WorkspaceNode {
    WorkspaceNode {
        modified,
        ..file(path)
    }
}
fn loaded(children: Vec<WorkspaceNode>) -> FilesTreeModel {
    let mut model = FilesTreeModel::new(workspace_id(), "root", []);
    let load = model.begin_root_load().unwrap();
    model.apply_loaded(&load, children).unwrap();
    model
}
#[test]
fn default_and_descending_names_keep_directories_first_and_keys_stable() {
    let mut model = loaded(vec![
        file("z.rs"),
        directory("z-dir"),
        file("A.rs"),
        directory("a-dir"),
        file(".env"),
    ]);
    assert_eq!(model.preferences(), FileTreePreferences::default());
    assert_eq!(names(&model), ["a-dir", "z-dir", ".env", "A.rs", "z.rs"]);
    let mut keys: Vec<_> = model
        .projection()
        .unwrap()
        .children
        .into_iter()
        .map(|row| row.key)
        .collect();
    keys.sort();
    model.set_preferences(FileTreePreferences {
        direction: Direction::Descending,
        ..Default::default()
    });
    assert_eq!(names(&model), ["z-dir", "a-dir", "z.rs", "A.rs", ".env"]);
    let mut after: Vec<_> = model
        .projection()
        .unwrap()
        .children
        .into_iter()
        .map(|row| row.key)
        .collect();
    after.sort();
    assert_eq!(keys, after);
}
#[test]
fn type_uses_case_insensitive_final_extension_and_deterministic_ties() {
    let mut model = loaded(vec![
        file("z.RS"),
        file("a.rs"),
        file("types.d.ts"),
        file("README"),
        file(".env"),
        directory("dir"),
    ]);
    model.set_preferences(FileTreePreferences {
        field: Field::Type,
        ..Default::default()
    });
    assert_eq!(
        names(&model),
        ["dir", ".env", "README", "a.rs", "z.RS", "types.d.ts"]
    );
    model.set_preferences(FileTreePreferences {
        field: Field::Type,
        direction: Direction::Descending,
        ..Default::default()
    });
    assert_eq!(
        names(&model),
        ["dir", "types.d.ts", "a.rs", "z.RS", ".env", "README"]
    );
}
#[test]
fn modified_keeps_unavailable_last_in_both_directions_and_equal_times_use_name() {
    let mut model = loaded(vec![
        timed("unknown", None),
        timed("z", Some(10)),
        timed("b", Some(2)),
        timed("a", Some(10)),
        directory("dir"),
    ]);
    model.set_preferences(FileTreePreferences {
        field: Field::Modified,
        ..Default::default()
    });
    assert_eq!(names(&model), ["dir", "b", "a", "z", "unknown"]);
    model.set_preferences(FileTreePreferences {
        field: Field::Modified,
        direction: Direction::Descending,
        ..Default::default()
    });
    assert_eq!(names(&model), ["dir", "a", "z", "b", "unknown"]);
    let before = model.projection_revision();
    let refresh = model.begin_root_load().unwrap();
    model
        .apply_loaded(
            &refresh,
            vec![
                timed("unknown", None),
                timed("z", Some(20)),
                timed("b", Some(2)),
                timed("a", Some(10)),
                directory("dir"),
            ],
        )
        .unwrap();
    assert!(model.projection_revision() > before);
    assert_eq!(names(&model), ["dir", "z", "a", "b", "unknown"]);
}
#[test]
fn hiding_dot_directory_retains_expansion_cache_watch_and_inflight_load() {
    let mut model = loaded(vec![directory(".hidden"), file("visible")]);
    let path = FilesTreePath::entry(".hidden").unwrap();
    let load = model.expand(&path).unwrap().remove(0);
    let expanded = model.expanded_paths();
    let watched = model.watch_directories();
    model.set_preferences(FileTreePreferences {
        show_hidden: false,
        ..Default::default()
    });
    assert_eq!(names(&model), ["visible"]);
    assert_eq!(model.expanded_paths(), expanded);
    assert_eq!(model.watch_directories(), watched);
    assert!(model.request_is_current(&load));
    model
        .apply_loaded(&load, vec![file(".hidden/child")])
        .unwrap();
    assert!(
        model
            .node(&FilesTreePath::entry(".hidden/child").unwrap())
            .is_some()
    );
    model.set_preferences(FileTreePreferences::default());
    let projection = model.projection().unwrap();
    assert!(projection.children[0].expanded);
    assert_eq!(projection.children[0].children[0].name, "child");
}
#[test]
fn identical_preferences_do_not_invalidate_projection() {
    let mut model = loaded(vec![file("a")]);
    let revision = model.projection_revision();
    model.set_preferences(model.preferences());
    assert_eq!(model.projection_revision(), revision);
}
