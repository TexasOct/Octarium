//! Hydration keeps the retained entity, row order and captured intent ids.

#[gpui_kit::test]
fn long_navigation_labels_keep_icon_and_action_lanes_at_narrow_zoom(cx: &mut TestAppContext) {
    use gpui_kit::{component::Theme, px, size, test::TestWindowExt as _};
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let project =
        ProjectId::from_persisted_path(std::path::Path::new("/tmp/long-project")).unwrap();
    let workspace = WorkspaceId::parse("long-workspace").unwrap();
    let name = "A deliberately long project or workspace name that must remain accessible";
    let id = project.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let navigator = cx.new(|_| {
            Navigator::new(
                vec![ProjectRow {
                    id,
                    display_name: name.into(),
                    workspaces: vec![WorkspaceRow {
                        id: workspace,
                        name: name.into(),
                    }],
                }],
                None,
            )
        });
        gpui_kit::component::Root::new(navigator, window, cx)
    });
    cx.simulate_resize(size(px(280.), px(640.)));
    for rem in [16., 20.] {
        cx.update(|window, cx| {
            Theme::update(cx, |theme| theme.font_size = px(rem));
            window.render_frame(cx);
            window.render_frame(cx);
            for (icon, label, action) in [
                (
                    format!("project-icon-{}", project.as_str()),
                    format!("project-label-{}", project.as_str()),
                    format!("new-workspace-{}", project.as_str()),
                ),
                (
                    "workspace-icon-long-workspace".into(),
                    "workspace-label-long-workspace".into(),
                    "workspace-menu-long-workspace".into(),
                ),
            ] {
                let icon = window.find(icon).bounds();
                let node = window.find(label);
                assert_eq!(node.label(), Some(name));
                let label = node.bounds();
                let action = window.find(action).bounds();
                assert_eq!(icon.size.width, px(rem));
                assert!(icon.right() <= label.left());
                assert!(label.right() <= action.left());
                assert!(action.right() <= px(280.));
            }
            assert!(
                window
                    .try_find(format!("project-workspace-count-{}", project.as_str()))
                    .is_none()
            );
        });
    }
}
use gpui_kit::{AppContext as _, TestAppContext};
use octarium_domain::workspace::{ProjectId, WorkspaceId};

use crate::navigation::{
    NavigationIntent, NavigationLabels, NavigationRenameTarget, Navigator, ProjectRow, WorkspaceRow,
};

#[gpui_kit::test]
fn mounted_rows_and_open_menu_capture_ids_across_hydration(cx: &mut TestAppContext) {
    use std::{cell::RefCell, rc::Rc};

    use gpui_kit::test::TestWindowExt as _;
    cx.update(gpui_kit::init);
    let project = ProjectId::from_persisted_path(std::path::Path::new("/tmp/project-a")).unwrap();
    let first = WorkspaceId::parse("first").unwrap();
    let second = WorkspaceId::parse("second").unwrap();
    let rows = vec![ProjectRow {
        id: project.clone(),
        display_name: "Project A".into(),
        workspaces: vec![
            WorkspaceRow {
                id: second.clone(),
                name: "Second".into(),
            },
            WorkspaceRow {
                id: first.clone(),
                name: "First".into(),
            },
        ],
    }];
    let captured = Rc::new(RefCell::new(None));
    let slot = captured.clone();
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let initial = rows.clone();
    let active = first.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let nav = cx.new(|_| Navigator::new(initial, Some(active)));
        cx.subscribe(&nav, move |_, _, intent: &NavigationIntent, _| {
            sink.borrow_mut().push(intent.clone())
        })
        .detach();
        *slot.borrow_mut() = Some(nav.clone());
        gpui_kit::component::Root::new(nav, window, cx)
    });
    let nav = captured.borrow_mut().take().unwrap();
    let entity = nav.entity_id();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(second.as_str().to_owned(), cx);
        window.hover("navigator-heading", cx);
        window.render_frame(cx);
        window.click("add-project", cx);
        window.hover(format!("project-row-{}", project.as_str()), cx);
        window.render_frame(cx);
        window.click(format!("new-workspace-{}", project.as_str()), cx);
        window.click(format!("project-menu-{}", project.as_str()), cx);
        window.render_frame(cx);
    });
    let mut reversed = rows.clone();
    reversed[0].workspaces.reverse();
    nav.update(cx, |nav, cx| {
        nav.hydrate(reversed, Some(second.clone()), cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("popup-menu").click(2usize, cx);
    });
    assert_eq!(
        &*events.borrow(),
        &[
            NavigationIntent::SelectWorkspace(second.clone()),
            NavigationIntent::AddProject,
            NavigationIntent::NewWorkspace(project.clone()),
            NavigationIntent::RemoveProject(project)
        ]
    );
    assert_eq!(nav.entity_id(), entity);
    nav.read_with(cx, |nav, _| {
        assert_eq!(nav.projects()[0].workspaces[0].id, first);
        assert_eq!(nav.active_workspace(), Some(&second));
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(first.as_str().to_owned(), cx);
    });
    assert_eq!(
        events.borrow().last(),
        Some(&NavigationIntent::SelectWorkspace(first.clone()))
    );
    cx.update(|window, cx| {
        window.click(format!("workspace-menu-{}", first.as_str()), cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
        window.render_frame(cx);
        window.input("Edited name", cx);
    });
    let editor = nav.read_with(cx, |nav, cx| {
        let edit = nav.rename.as_ref().unwrap();
        assert_eq!(edit.input.read(cx).value().as_ref(), "Edited name");
        edit.input.entity_id()
    });
    cx.simulate_keystrokes("enter");
    let target = NavigationRenameTarget::Workspace(first.clone());
    assert_eq!(
        events.borrow().last(),
        Some(&NavigationIntent::SubmitRename {
            target: target.clone(),
            name: "Edited name".into()
        })
    );
    let generation = nav.read_with(cx, |nav, _| nav.rename_generation());
    let mut renamed_rows = rows;
    for workspace in &mut renamed_rows[0].workspaces {
        workspace.name = "Same display text".into();
    }
    nav.update(cx, |nav, cx| {
        nav.set_busy(true, cx);
        nav.resolve_rename(&NavigationRenameTarget::Workspace(second.clone()), None, cx);
        assert!(
            nav.model.is_renaming(&target),
            "wrong target cannot retire editor"
        );
        nav.resolve_rename(&target, Some("Host validation error".into()), cx);
        nav.hydrate(renamed_rows, Some(second), cx);
        let labels = NavigationLabels {
            save: "Enregistrer".into(),
            ..Default::default()
        };
        nav.update_presentation(labels, false, cx);
    });
    nav.read_with(cx, |nav, cx| {
        let edit = nav.rename.as_ref().unwrap();
        assert_eq!(edit.input.entity_id(), editor);
        assert_eq!(edit.input.read(cx).value().as_ref(), "Edited name");
        assert_eq!(
            nav.model.rename().unwrap().error(),
            Some("Host validation error")
        );
        assert_eq!(nav.rename_generation(), generation);
        assert!(
            nav.busy(),
            "hydration and presentation retain the host barrier"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("save-row-rename").label(), Some("Enregistrer"));
    });
    cx.simulate_keystrokes("escape");
    assert_eq!(
        events.borrow().last(),
        Some(&NavigationIntent::CancelRename(target))
    );
    nav.read_with(cx, |nav, _| {
        assert!(nav.rename.is_none());
        assert!(nav.model.rename().is_none());
        assert_eq!(nav.rename_generation(), generation.wrapping_add(1));
    });
}

#[gpui_kit::test]
fn hydration_retains_entity_and_order(cx: &mut TestAppContext) {
    let first = WorkspaceId::parse("first").unwrap();
    let second = WorkspaceId::parse("second").unwrap();
    let rows = vec![ProjectRow {
        id: ProjectId::from_persisted_path(std::path::Path::new("/tmp")).unwrap(),
        display_name: "Project".into(),
        workspaces: vec![
            WorkspaceRow {
                id: second.clone(),
                name: "Second".into(),
            },
            WorkspaceRow {
                id: first.clone(),
                name: "First".into(),
            },
        ],
    }];
    let view = cx.new(|_| Navigator::new(vec![], None));
    let id = view.entity_id();
    view.update(cx, |view, cx| {
        view.hydrate(rows.clone(), Some(first.clone()), cx)
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.active_workspace(), Some(&first));
        assert_eq!(view.projects()[0].workspaces[0].id, second);
        assert_eq!(view.projects()[0].workspaces[1].id, first);
    });
    view.update(cx, |view, cx| {
        let project = rows[0].id.clone();
        view.model.toggle_project(&project);
        let mut reordered = rows;
        reordered[0].workspaces.reverse();
        view.hydrate(reordered.clone(), Some(first.clone()), cx);
        assert!(
            !view.model.is_expanded(&project),
            "reorder preserves collapse"
        );
        assert_eq!(view.projects()[0].workspaces[0].id, first);
        view.hydrate(reordered, Some(second.clone()), cx);
        assert!(
            view.model.is_expanded(&project),
            "new selection reveals its parent"
        );
    });
    assert_eq!(view.entity_id(), id);
}
