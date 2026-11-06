//! Actual AppView navigation authority, independent of the native adapter tests.
use std::collections::BTreeMap;

use octarium_ui_files::{DirectoryChanges, DirectoryWatch, WorkspaceService};

use super::*;
type Counts = Arc<Mutex<BTreeMap<WorkspaceId, usize>>>;
struct Watch {
    workspace: WorkspaceId,
    counts: Counts,
}
impl DirectoryWatch for Watch {
    fn poll(&mut self) -> Option<DirectoryChanges> {
        None
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        *self
            .counts
            .lock()
            .unwrap()
            .get_mut(&self.workspace)
            .unwrap() -= 1;
    }
}
pub(super) fn directory_service(workspace: WorkspaceId, counts: Counts) -> WorkspaceService {
    WorkspaceService::new(workspace.clone(), |_| Ok(vec![])).with_watch(move || {
        *counts.lock().unwrap().entry(workspace.clone()).or_default() += 1;
        Ok(Box::new(Watch {
            workspace: workspace.clone(),
            counts: counts.clone(),
        }))
    })
}
fn counts_eq(counts: &Counts, first: usize, second: usize) {
    let counts = counts.lock().unwrap();
    assert_eq!(
        counts
            .get(&WorkspaceId::parse("first").unwrap())
            .copied()
            .unwrap_or(0),
        first
    );
    assert_eq!(
        counts
            .get(&WorkspaceId::parse("second").unwrap())
            .copied()
            .unwrap_or(0),
        second
    );
}
#[gpui_kit::test]
fn selected_workspace_alone_owns_a_watch_and_creation_suspends_it(cx: &mut TestAppContext) {
    let (root, _, visual) = navigation_app(cx, true);
    let counts = Arc::new(Mutex::new(BTreeMap::new()));
    root.update_in(visual, |root, window, cx| {
        root.startup
            .as_mut()
            .unwrap()
            .resources_mut()
            .unwrap()
            .resources
            .as_mut()
            .unwrap()
            .watch_counts = Some(counts.clone());
        root.selected
            .as_ref()
            .unwrap()
            .files
            .rebind_navigator(
                directory_service(WorkspaceId::parse("first").unwrap(), counts.clone()),
                "First".into(),
                window,
                cx,
            )
            .unwrap();
    });
    counts_eq(&counts, 1, 0);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("second", cx);
    });
    settle(&root, visual);
    counts_eq(&counts, 0, 1);
    visual.update(|window, cx| window.click("first", cx));
    settle(&root, visual);
    counts_eq(&counts, 1, 0);
    let project = ProjectId::from_persisted_path(std::path::Path::new("/selected")).unwrap();
    visual.update(|window, cx| {
        window.hover(format!("project-row-{}", project.as_str()), cx);
        window.render_frame(cx);
        window.click(format!("new-workspace-{}", project.as_str()), cx);
    });
    settle(&root, visual);
    counts_eq(&counts, 0, 0);
    visual.update(|window, cx| window.click("first", cx));
    settle(&root, visual);
    counts_eq(&counts, 1, 0);
    // Startup replacement revokes even the old surface retained by Shell slots.
    root.update_in(visual, |root, window, cx| {
        let (resources, _) = navigation_resources(false, None);
        root.begin_startup(99, NavigationStartup(resources), window, cx);
    });
    settle(&root, visual);
    counts_eq(&counts, 0, 0);
}

#[gpui_kit::test]
fn hidden_files_keeps_selected_watch_but_defers_all_directory_reads(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (root, _, visual) = navigation_app(cx, true);
    let counts = Arc::new(Mutex::new(BTreeMap::new()));
    let reads = Arc::new(AtomicUsize::new(0));
    let count = reads.clone();
    let watched = counts.clone();
    root.update_in(visual, |root, window, cx| {
        root.shell.update(cx, |shell, cx| {
            let mut preferences = shell.panel_preferences();
            preferences.workspace_visible = false;
            shell.adopt_panel_preferences(preferences, cx);
        });
        root.sync_files_visibility(window, cx);
        root.selected
            .as_ref()
            .unwrap()
            .files
            .rebind_navigator(
                WorkspaceService::new(WorkspaceId::parse("first").unwrap(), move |_| {
                    count.fetch_add(1, Ordering::SeqCst);
                    Ok(vec![])
                })
                .with_watch(move || {
                    let workspace = WorkspaceId::parse("first").unwrap();
                    *watched
                        .lock()
                        .unwrap()
                        .entry(workspace.clone())
                        .or_default() += 1;
                    Ok(Box::new(Watch {
                        workspace,
                        counts: watched.clone(),
                    }))
                }),
                "First".into(),
                window,
                cx,
            )
            .unwrap();
    });
    settle(&root, visual);
    counts_eq(&counts, 1, 0);
    assert_eq!(reads.load(Ordering::SeqCst), 0);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("toggle-workspace-files", cx);
    });
    settle(&root, visual);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    counts_eq(&counts, 1, 0);
    root.update(visual, |root, cx| {
        root.shell.update(cx, |shell, cx| {
            shell.restore_drawer(octarium_ui_shell::DrawerPane::Subagents, cx);
        })
    });
    settle(&root, visual);
    // Programmatic restoration and the user toggle both pass through Shell observation.
    root.update(visual, |root, cx| {
        root.shell.update(cx, |shell, cx| {
            shell.restore_drawer(octarium_ui_shell::DrawerPane::Files, cx);
        })
    });
    settle(&root, visual);
    assert_eq!(reads.load(Ordering::SeqCst), 2);
    counts_eq(&counts, 1, 0);
}

#[gpui_kit::test]
fn changed_binding_root_cancels_old_watch_instead_of_reusing_resident_authority(
    cx: &mut TestAppContext,
) {
    let (root, _, visual) = navigation_app(cx, true);
    let counts = Arc::new(Mutex::new(BTreeMap::new()));
    root.update_in(visual, |root, window, cx| {
        root.selected
            .as_ref()
            .unwrap()
            .files
            .rebind_navigator(
                directory_service(WorkspaceId::parse("first").unwrap(), counts.clone())
                    .with_root("/previous-project".into()),
                "Old root".into(),
                window,
                cx,
            )
            .unwrap();
        counts_eq(&counts, 1, 0);
        root.request_navigation(
            octarium_ui_workspace::navigation::NavigationIntent::SubmitRename {
                target: NavigationRenameTarget::Workspace(WorkspaceId::parse("first").unwrap()),
                name: "First".into(),
            },
            window,
            cx,
        );
    });
    settle(&root, visual);
    counts_eq(&counts, 0, 0);
}
