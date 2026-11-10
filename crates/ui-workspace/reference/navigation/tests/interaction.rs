//! Pointer and keyboard use the same retained rows and standard menu actions.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};
use octarium_domain::workspace::{ProjectId, WorkspaceId};

use crate::navigation::{NavigationIntent, Navigator, ProjectRow, WorkspaceRow};

#[gpui_kit::test]
fn project_disclosure_and_quiet_menu_remain_keyboard_reachable(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let project = ProjectId::from_persisted_path(std::path::Path::new("/tmp/disclosure")).unwrap();
    let workspace = WorkspaceId::parse("disclosure-child").unwrap();
    let rows = vec![ProjectRow {
        id: project.clone(),
        display_name: "Project".into(),
        workspaces: vec![WorkspaceRow {
            id: workspace.clone(),
            name: "Workspace".into(),
        }],
    }];
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let mut nav = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let navigator = cx.new(|_| Navigator::new(rows.clone(), Some(workspace.clone())));
        cx.subscribe(&navigator, move |_, _, intent: &NavigationIntent, _| {
            sink.borrow_mut().push(intent.clone())
        })
        .detach();
        nav = Some(navigator.clone());
        gpui_kit::component::Root::new(navigator, window, cx)
    });
    let nav = nav.unwrap();
    let toggle = format!("project-toggle-{}", project.as_str());
    let project_menu = format!("project-menu-{}", project.as_str());
    let new_workspace = format!("new-workspace-{}", project.as_str());
    let workspace_menu = "workspace-menu-disclosure-child";
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.hover("navigator-search", cx);
        window.render_frame(cx);
        assert!(
            !window.find("add-project").visible() && !window.find(new_workspace.clone()).visible(),
            "add actions stay quiet until hover or keyboard focus"
        );
        window.click(toggle.clone(), cx);
        assert_eq!(window.find(toggle.clone()).expanded(), Some(false));
        assert!(window.try_find(workspace.as_str().to_owned()).is_none());
    });
    nav.update(cx, |nav, cx| nav.hydrate(rows, Some(workspace.clone()), cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(toggle.clone()).expanded(),
            Some(false),
            "hydration retains disclosure state"
        );
        window.press("enter", cx);
        assert_eq!(window.find(toggle.clone()).expanded(), Some(true));
        assert_eq!(
            window.find(workspace.as_str().to_owned()).selected(),
            Some(true)
        );
        window.hover("navigator-heading", cx);
        window.render_frame(cx);
        assert!(
            window.find("add-project").visible(),
            "heading hover reveals add project"
        );
        assert!(
            !window.find(workspace_menu).visible(),
            "secondary action is quiet at rest"
        );
        // Project title -> add workspace -> project menu. The quiet menu and
        // add action are real retained tab stops, not hover-only hit targets.
        window.press("tab", cx);
        assert!(
            window.find(new_workspace.clone()).visible(),
            "keyboard focus reveals add workspace"
        );
        window.press("tab", cx);
        assert_eq!(window.find(project_menu.clone()).focused(), Some(true));
        assert!(window.find(project_menu.clone()).visible());
        window.press("enter", cx);
        assert!(window.try_find("popup-menu").is_some());
        window.press("escape", cx);
        window.hover(format!("project-row-{}", project.as_str()), cx);
        window.render_frame(cx);
        assert!(
            window.find(new_workspace.clone()).visible(),
            "row hover reveals add workspace"
        );
        assert!(
            !window.find("add-project").visible(),
            "heading action restores its quiet rest state"
        );
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.press("tab", cx);
        assert_eq!(
            window.find(workspace.as_str().to_owned()).focused(),
            Some(true)
        );
        window.press("tab", cx);
        assert_eq!(window.find(workspace_menu).focused(), Some(true));
        assert!(window.find(workspace_menu).visible());
        window.press("enter", cx);
        assert!(window.try_find("popup-menu").is_some());
        window.within("popup-menu").click(0usize, cx);
    });
    assert!(
        events
            .borrow()
            .contains(&NavigationIntent::RenameWorkspace(workspace))
    );
}
