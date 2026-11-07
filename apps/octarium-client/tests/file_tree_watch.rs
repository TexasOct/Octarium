//! Real native filesystem events through the production directory adapter and GPUI tree.
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, test::TestWindowExt as _,
};
use octarium_client::startup::{LocalStartup, NativeStartupResources};
use octarium_domain::workspace::*;
use octarium_host::{AppServices, StartupConfig};
use octarium_store::{persistence::*, workspaces::dock::WorkspaceSnapshot};
use octarium_ui_app::ports::StartupPort;
use octarium_ui_files::FilesNavigator;

struct Host {
    navigator: Entity<FilesNavigator>,
}
impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::div().size_full().child(self.navigator.clone())
    }
}
fn prepare_native(root: &std::path::Path) -> NativeStartupResources {
    let project = ProjectId::from_persisted_path(root).unwrap();
    let workspace = WorkspaceId::parse("watch-tree").unwrap();
    let mut state = UiStateV3::default();
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Watch".into(),
            description: None,
        },
    );
    state.project_order.push(project.clone());
    state.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            name: "Watch".into(),
            session_ids: vec![],
        },
    );
    state.workspace_order.push(workspace.clone());
    state.active_workspace = Some(workspace.clone());
    state.snapshots.insert(
        workspace.clone(),
        WorkspaceSnapshot::for_workspace(workspace, root),
    );
    let path = root.join("metadata.json");
    UiMetadataStore::new(path.clone()).save(&state).unwrap();
    NativeStartupResources::new(
        LocalStartup(AppServices::from_config(
            StartupConfig {
                metadata_path: path,
                session_root_override: None,
            },
            octarium_host::RuntimeDependencies::from_registration(
                octarium_pi::test_support::registration(),
            )
            .unwrap(),
        ))
        .resolve(19),
    )
}
fn labels(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        (0usize..100)
            .filter_map(|ix| {
                window
                    .try_find(ix)
                    .and_then(|row| row.label().map(str::to_owned))
            })
            .collect()
    })
}
fn wait(cx: &mut VisualTestContext, name: &str, present: bool) {
    let limit = Instant::now() + Duration::from_secs(8);
    loop {
        cx.run_until_parked();
        if labels(cx).iter().any(|label| label == name) == present {
            return;
        }
        assert!(
            Instant::now() < limit,
            "tree expected {name:?} present={present}; rows={:?}",
            labels(cx)
        );
        cx.executor().advance_clock(Duration::from_millis(100));
        std::thread::yield_now();
    }
}
fn expand(cx: &mut VisualTestContext, name: &str) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        let ix = (0usize..100)
            .find(|ix| {
                window
                    .try_find(*ix)
                    .is_some_and(|row| row.label() == Some(name))
            })
            .unwrap();
        window.click(ix, cx);
    });
}
#[gpui_kit::test]
fn external_structure_events_reconcile_the_active_project_tree(cx: &mut TestAppContext) {
    // Native notifications are deliberately nondeterministic OS-thread wakes.
    cx.executor().allow_parking();
    cx.update(gpui_kit::init);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("src/deep")).unwrap();
    std::fs::write(root.join("src/deep/old.txt"), "old").unwrap();
    let native = prepare_native(&root);
    let descriptor = native.selected_descriptor().unwrap().unwrap();
    let listing = descriptor.directory_service(&native).unwrap();
    assert_eq!(
        listing.root(),
        Some(root.as_path()),
        "workspace UUID resolves to its project's canonical root, not cwd/session root"
    );
    let (host, cx) = cx.add_window_view(|window, cx| Host {
        navigator: cx.new(|cx| {
            FilesNavigator::new(
                listing,
                "Watch",
                [
                    WorkspaceFileId::new("src").unwrap(),
                    WorkspaceFileId::new("src/deep").unwrap(),
                ],
                Rc::new(|_, _, _| {}),
                window,
                cx,
            )
            .unwrap()
        }),
    });
    wait(cx, "old.txt", true);
    std::fs::write(root.join("src/deep/new.txt"), "new").unwrap();
    wait(cx, "new.txt", true);
    std::fs::rename(
        root.join("src/deep/new.txt"),
        root.join("src/deep/renamed.txt"),
    )
    .unwrap();
    wait(cx, "renamed.txt", true);
    wait(cx, "new.txt", false);
    std::fs::remove_file(root.join("src/deep/old.txt")).unwrap();
    wait(cx, "old.txt", false);
    // Keep the production subscription while hidden; presentation resumes by
    // reconciling the accumulated changes rather than rebuilding the owner.
    let navigator = host.read_with(cx, |host, _| host.navigator.clone());
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_visible(false, window, cx)
    });
    std::fs::write(root.join("src/deep/while-hidden.txt"), "new").unwrap();
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_visible(true, window, cx)
    });
    wait(cx, "while-hidden.txt", true);
    std::fs::create_dir_all(root.join("external/nested")).unwrap();
    wait(cx, "external", true);
    expand(cx, "external");
    wait(cx, "nested", true);
    expand(cx, "nested");
    std::fs::write(root.join("external/nested/created-deep.txt"), "deep").unwrap();
    wait(cx, "created-deep.txt", true);
    std::fs::rename(root.join("external"), root.join("moved")).unwrap();
    wait(cx, "moved", true);
    wait(cx, "external", false);
    expand(cx, "moved");
    wait(cx, "nested", true);
    expand(cx, "nested");
    wait(cx, "created-deep.txt", true);
    std::fs::write(root.join("moved/nested/after-rename.txt"), "deep").unwrap();
    wait(cx, "after-rename.txt", true);
    std::fs::remove_dir_all(root.join("moved")).unwrap();
    wait(cx, "moved", false);
    // A retained inactive project has no watcher. Resume reconciles its gap.
    let navigator = host.read_with(cx, |host, _| host.navigator.clone());
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_active(false, window, cx)
    });
    std::fs::write(root.join("while-inactive.txt"), "new").unwrap();
    for _ in 0..5 {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    assert!(!labels(cx).iter().any(|label| label == "while-inactive.txt"));
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_active(true, window, cx)
    });
    wait(cx, "while-inactive.txt", true);
    // Same workspace UUID, different canonical project root: old native events
    // and any already-running listings may not repopulate the replacement tree.
    let replacement = tempfile::tempdir().unwrap();
    let new_root = replacement.path().canonicalize().unwrap();
    std::fs::write(new_root.join("new-root.txt"), "replacement").unwrap();
    let new_native = prepare_native(&new_root);
    let service = new_native
        .selected_descriptor()
        .unwrap()
        .unwrap()
        .directory_service(&new_native)
        .unwrap();
    navigator.update_in(cx, |navigator, window, cx| {
        navigator
            .rebind(service, "Replacement".into(), window, cx)
            .unwrap()
    });
    wait(cx, "new-root.txt", true);
    std::fs::write(root.join("old-root-event.txt"), "stale").unwrap();
    std::fs::write(new_root.join("new-root-event.txt"), "current").unwrap();
    wait(cx, "new-root-event.txt", true);
    assert!(!labels(cx).iter().any(|label| label == "old-root-event.txt"));
    navigator.update(cx, |navigator, cx| navigator.teardown(cx));
    std::fs::write(root.join("after-close.txt"), "ignored").unwrap();
    for _ in 0..5 {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    assert!(!labels(cx).iter().any(|label| label == "after-close.txt"));
}
