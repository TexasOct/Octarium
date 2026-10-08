use super::{
    Duration, FilesHarness, PersistenceCoordinator, TestAppContext, UiMetadataStore,
    WorkspaceFileId, files_fixture, mount_files_surface, schedule_files_expansion, thread,
};

use gpui_kit::test::TestWindowExt as _;

#[gpui_kit::test]
fn files_mount_restores_expansion_without_recreating_surface(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (_directory, service, metadata) = files_fixture();
    let (root, cx) = cx.add_window_view(|window, cx| FilesHarness {
        surface: mount_files_surface(service, &metadata, window, cx),
    });
    let surface = root.read_with(cx, |view, _| view.surface.clone());
    let id = surface.entity_id();
    assert_eq!(
        surface.read_with(cx, |surface, cx| surface.expanded_paths(cx)),
        vec![WorkspaceFileId::new("src").unwrap()]
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
    });
    assert_eq!(root.read_with(cx, |view, _| view.surface.entity_id()), id);
}

#[gpui_kit::test]
fn files_expansion_schedules_only_snapshot_paths(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (directory, service, mut metadata) = files_fixture();
    let (root, cx) = cx.add_window_view(|window, cx| FilesHarness {
        surface: mount_files_surface(service, &metadata, window, cx),
    });
    let surface = root.read_with(cx, |view, _| view.surface.clone());
    let paths = surface.read_with(cx, |surface, cx| surface.expanded_paths(cx));
    let id = metadata.active_workspace.clone().unwrap();
    metadata
        .snapshots
        .get_mut(&id)
        .unwrap()
        .expanded_paths
        .clear();
    let store = UiMetadataStore::new(directory.path().join("ui-state.json"));
    let mut persistence =
        PersistenceCoordinator::with_debounce(store.clone(), Duration::from_secs(30));
    assert!(schedule_files_expansion(&mut metadata, &mut persistence, paths.clone()).unwrap());
    assert!(!schedule_files_expansion(&mut metadata, &mut persistence, paths.clone()).unwrap());
    assert_eq!(metadata.snapshots[&id].expanded_paths, paths);
    let saved = thread::spawn(move || {
        persistence.flush(Duration::from_secs(2)).unwrap();
        store.load_or_recover().0
    })
    .join()
    .unwrap();
    assert_eq!(saved.snapshots[&id].expanded_paths, paths);
}
