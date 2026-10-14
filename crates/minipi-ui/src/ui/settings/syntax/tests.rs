use crate::domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceFileId};
use crate::persistence::{UiMetadataStore, UiStateV3};
use crate::ui::app::AppView;
use crate::workspaces::registry::ProjectIdExt as _;
use gpui_kit::component::Root;
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, Focusable as _, TestAppContext, VisualContext as _};
use minipi_backend::app::{AppServices, StartupConfig};
use std::{cell::RefCell, rc::Rc, time::Duration};

const UNKNOWN: &str = "%YAML 1.2\n---\nname: Binding Fixture\nfile_extensions: [bindingfixture]\nscope: source.bindingfixture\ncontexts:\n  main:\n    - match: '\\bhello\\b'\n      scope: keyword.control.bindingfixture\n";

fn reveal_settings_control(cx: &mut gpui_kit::VisualTestContext, id: &str) {
    for _ in 0..12 {
        let (visible, content, target) = cx.update(|window, cx| {
            window.render_frame(cx);
            let target = window.find(id.to_owned());
            (
                target.visible(),
                window.find("settings-content").bounds(),
                target.bounds(),
            )
        });
        if visible
            && target.top() >= content.top() + gpui_kit::px(24.)
            && target.bottom() <= content.bottom() - gpui_kit::px(24.)
        {
            return;
        }
        cx.simulate_event(gpui_kit::ScrollWheelEvent {
            position: gpui_kit::point(content.right() - gpui_kit::px(8.), content.center().y),
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                gpui_kit::px(0.),
                if target.top() < content.top() + gpui_kit::px(24.) {
                    gpui_kit::px(350.)
                } else {
                    gpui_kit::px(-350.)
                },
            )),
            ..Default::default()
        });
    }
    panic!("settings control {id} never became visible through wheel input");
}

#[cfg(unix)]
#[gpui_kit::test]
async fn canonical_alias_language_choices_stay_separate_across_real_workspace_reopening(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let mut metadata = UiStateV3::default();
    let mut workspaces = Vec::new();
    let source_for = |name: &str| {
        let mut source = format!("fn {name}() {{ /* 中文🎉 */ }}\n");
        if name == "a" {
            for line in 0..200 {
                source.push_str(&format!("// retained line {line}\n"));
            }
        }
        source
    };
    for name in ["a", "b"] {
        let root = directory.path().join(name);
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("file.rs"), source_for(name)).unwrap();
        std::fs::write(root.join("inactive.rs"), "fn inactive() {}\n").unwrap();
        std::os::unix::fs::symlink("file.rs", root.join("alias.rs")).unwrap();
        let service = crate::files::WorkspaceService::new(&root).unwrap();
        let workspace = service.workspace_id().unwrap();
        let project = ProjectId::from_canonical_root(service.root()).unwrap();
        metadata.projects.insert(
            project.clone(),
            ProjectMetadata {
                id: project.clone(),
                display_name: name.into(),
                description: None,
            },
        );
        metadata.project_order.push(project.clone());
        metadata.workspaces.insert(
            workspace.clone(),
            WorkspaceDefinition {
                id: workspace.clone(),
                project_id: project,
                name: name.into(),
                session_ids: Vec::new(),
            },
        );
        metadata.workspace_order.push(workspace.clone());
        metadata.snapshots.insert(
            workspace.clone(),
            crate::workspaces::dock::WorkspaceSnapshot::empty(&service).unwrap(),
        );
        workspaces.push(workspace);
    }
    metadata.active_workspace = Some(workspaces[0].clone());
    let store = UiMetadataStore::new(directory.path().join("ui-state.json"));
    store.save(&metadata).unwrap();
    let services = AppServices::from_config(StartupConfig {
        metadata_path: store.path().to_path_buf(),
        session_root_override: Some(directory.path().join("sessions")),
    });
    let adopted = minipi_backend::app::activate_for_desktop(&store, &services.draft_store).unwrap();
    let preferences = crate::persistence::ClientPreferenceStore::new(
        crate::persistence::paths_for_metadata_store(&store),
        adopted.generation,
    );
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow_mut().take().unwrap();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(15), |_, cx| {
        view.read(cx).initial_workspace_ready()
            && view.read(cx).file_ui.files_surface.is_some()
            && view.read(cx).syntax_settings.resources.is_some()
    })
    .await;
    let alias = WorkspaceFileId::new("alias.rs").unwrap();
    let canonical = WorkspaceFileId::new("file.rs").unwrap();
    let surface_a = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    surface_a.update_in(cx, |surface, window, cx| {
        surface.open_file(&alias, window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        surface_a
            .read(cx)
            .resource_for_test(&canonical, cx)
            .is_some_and(|resource| resource.read(cx).editor().is_some())
    })
    .await;
    let resource_a = surface_a.read_with(cx, |surface, cx| {
        surface.resource_for_test(&canonical, cx).unwrap()
    });
    assert!(surface_a.read_with(cx, |surface, cx| {
        surface.resource_for_test(&alias, cx).is_none()
    }));
    let editor_a = resource_a.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    cx.wait_for(handle, Duration::from_secs(10), |window, cx| {
        window
            .try_find("file-editor-viewport")
            .is_some_and(|element| element.bounds().size.height > gpui_kit::px(0.))
            && resource_a
                .read(cx)
                .syntax_scoped_source()
                .is_some_and(|(source, _)| source == source_for("a"))
            && !resource_a.read(cx).syntax_running()
    })
    .await;
    cx.update(|window, cx| editor_a.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("cmd-f");
    cx.update(|window, cx| {
        window.render_frame(cx);
        // The kit's plain search-panel div is not a TestSupport marker. Its
        // registered controls establish actual painting inside this editor.
        assert!(editor_a.read(cx).search_session().open);
        assert!(
            window
                .within("file-editor-viewport")
                .find("next")
                .bounds()
                .size
                .width
                > gpui_kit::px(0.)
        );
        assert!(
            window
                .within("file-editor-viewport")
                .try_find("case-insensitive")
                .is_some()
        );
        window.input("中文", cx);
    });
    cx.simulate_keystrokes("enter");
    cx.update(|window, cx| editor_a.read(cx).focus_handle(cx).focus(window, cx));
    cx.update(|window, cx| window.input("x", cx));
    let typed_before_undo = editor_a.read_with(cx, |editor, _| editor.text().to_string());
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        editor_a.read_with(cx, |editor, _| editor.text().to_string()),
        source_for("a")
    );
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resource_a
            .read(cx)
            .syntax_scoped_source()
            .is_some_and(|(source, _)| source == source_for("a"))
            && !resource_a.read(cx).syntax_running()
    })
    .await;
    eprintln!(
        "actual Undo selection/cursor: {:?}",
        editor_a.read_with(cx, |editor, _| (editor.selected_range(), editor.cursor()))
    );
    // Kit's Next reveals a match without changing the editor selection. Undo
    // restores an ordinary caret. Use actual keyboard selection for retention.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("file-editor-viewport").click("next", cx);
    });
    cx.update(|window, cx| editor_a.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("cmd-a");
    editor_a.read_with(cx, |editor, _| {
        let source = editor.text().to_string();
        assert_eq!(editor.selected_range(), 0..source.len());
        assert!(source[editor.selected_range()].contains("中文"));
    });
    let before_wheel = editor_a.read_with(cx, |editor, _| editor.scroll_offset());
    eprintln!(
        "actual selected range and pre-wheel offset: {:?}",
        editor_a.read_with(cx, |editor, _| (
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset()
        ))
    );
    let viewport = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("file-editor-viewport").bounds()
    });
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(-600.),
        )),
        ..Default::default()
    });
    cx.update(|window, cx| window.render_frame(cx));
    let retained = editor_a.read_with(cx, |editor, cx| {
        (
            editor.text().to_string(),
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
            editor.focus_handle(cx),
            editor.search_session().open,
            editor.search_session().query.clone(),
        )
    });
    assert!(
        retained.3.y < gpui_kit::px(0.),
        "wheel must create nonzero scroll"
    );
    assert_ne!(
        retained.3, before_wheel,
        "real wheel must move the viewport"
    );
    assert!(retained.5 && retained.6 == "中文");
    assert!(!editor_a.read_with(cx, |editor, _| editor.search_session().matcher.is_empty()));
    assert!(
        !retained.1.is_empty()
            && retained.0.is_char_boundary(retained.1.start)
            && retained.0.is_char_boundary(retained.1.end)
    );
    let before_colors = resource_a.read_with(cx, |resource, cx| resource.syntax_styles(cx));
    view.update_in(cx, |view, window, cx| {
        view.select_appearance(crate::theme::AppearancePreference::Dark, window, cx)
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resource_a.read(cx).syntax_styles(cx) != before_colors
    })
    .await;
    let resources = view.read_with(cx, |view, _| {
        view.syntax_settings.resources.clone().unwrap()
    });
    let revision = resources.read_with(cx, |resources, _| resources.status().syntax_revision);
    let installed = resources.read_with(cx, |resources, _| {
        resources.directory().join("Retention.sublime-syntax")
    });
    std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
    std::fs::write(&installed, UNKNOWN).unwrap();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources.read(cx).status().syntax_revision > revision
            && !resource_a.read(cx).syntax_running()
            && resource_a
                .read(cx)
                .syntax_scoped_source()
                .is_some_and(|(source, _)| source == source_for("a"))
    })
    .await;
    assert_eq!(
        editor_a.read_with(cx, |editor, cx| (
            editor.text().to_string(),
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
            editor.focus_handle(cx),
            editor.search_session().open,
            editor.search_session().query.clone(),
        )),
        retained
    );
    cx.update(|window, cx| assert!(editor_a.read(cx).focus_handle(cx).is_focused(window)));
    let inactive = WorkspaceFileId::new("inactive.rs").unwrap();
    surface_a.update_in(cx, |surface, window, cx| {
        surface.open_file(&inactive, window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        surface_a
            .read(cx)
            .resource_for_test(&inactive, cx)
            .is_some_and(|resource| resource.read(cx).editor().is_some())
    })
    .await;
    view.update_in(cx, |view, window, cx| {
        view.select_appearance(crate::theme::AppearancePreference::Light, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(
        resource_a.read_with(cx, |resource, _| resource.editor().unwrap().entity_id()),
        editor_a.entity_id()
    );
    assert_eq!(
        editor_a.read_with(cx, |editor, cx| (
            editor.text().to_string(),
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
            editor.focus_handle(cx),
            editor.search_session().open,
            editor.search_session().query.clone(),
        )),
        retained
    );
    // Exercise the stock area's production move/split command on admitted
    // panels. No synthetic layout or replacement editor is installed.
    let area = view.read_with(cx, |view, _| {
        view.workspace.workspace_dock.as_ref().unwrap().area()
    });
    let panel_a = surface_a.read_with(cx, |surface, _| surface.panel(&canonical).unwrap());
    let panel_other = surface_a.read_with(cx, |surface, _| surface.panel(&inactive).unwrap());
    let other_resource = surface_a.read_with(cx, |surface, cx| {
        surface.resource_for_test(&inactive, cx).unwrap()
    });
    let other_editor =
        other_resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    let a_id = gpui_kit::component::dock::PanelId::from(panel_a.entity_id());
    let other_id = gpui_kit::component::dock::PanelId::from(panel_other.entity_id());
    let node = area.read_with(cx, |area, _| {
        area.layout(gpui_kit::component::dock::DockPlacement::Center)
            .unwrap()
            .find_panel_node(a_id)
            .unwrap()
    });
    area.update_in(cx, |area, window, cx| {
        area.move_panel(
            other_id,
            gpui_kit::component::dock::InsertTarget::Split {
                node,
                placement: gpui_kit::base::Placement::Right,
                size: None,
            },
            window,
            cx,
        )
    });
    cx.update(|window, cx| window.render_frame(cx));
    area.read_with(cx, |area, _| {
        let tree = area
            .layout(gpui_kit::component::dock::DockPlacement::Center)
            .unwrap();
        assert_ne!(tree.find_panel_node(a_id), tree.find_panel_node(other_id));
        assert!(area.panel(a_id).is_some() && area.panel(other_id).is_some());
    });
    let a_bounds = editor_a.read_with(cx, |editor, _| editor.input_bounds());
    let other_bounds = other_editor.read_with(cx, |editor, _| editor.input_bounds());
    assert!(a_bounds.size.width > gpui_kit::px(0.) && other_bounds.size.width > gpui_kit::px(0.));
    assert!(
        a_bounds.origin.x + a_bounds.size.width <= other_bounds.origin.x,
        "both editors must paint in distinct split slots"
    );
    let split_revision = resources.read_with(cx, |resources, _| resources.status().syntax_revision);
    std::fs::write(
        &installed,
        UNKNOWN.replace(
            "keyword.control.bindingfixture",
            "string.quoted.bindingfixture",
        ),
    )
    .unwrap();
    view.update_in(cx, |view, window, cx| {
        view.select_appearance(crate::theme::AppearancePreference::Dark, window, cx)
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources.read(cx).status().syntax_revision > split_revision
            && !resource_a.read(cx).syntax_running()
            && !other_resource.read(cx).syntax_running()
    })
    .await;
    assert_eq!(
        resource_a.read_with(cx, |resource, _| resource.editor().unwrap().entity_id()),
        editor_a.entity_id()
    );
    assert_eq!(
        other_resource.read_with(cx, |resource, _| resource.editor().unwrap().entity_id()),
        other_editor.entity_id()
    );
    assert_eq!(
        other_editor.read_with(cx, |editor, _| editor.text().to_string()),
        "fn inactive() {}\n"
    );
    assert_eq!(
        editor_a.read_with(cx, |editor, cx| (
            editor.text().to_string(),
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
            editor.focus_handle(cx),
            editor.search_session().open,
            editor.search_session().query.clone(),
        )),
        retained
    );
    // Merge with the same public command before the single-pane language UI.
    area.update_in(cx, |area, window, cx| {
        area.move_panel(
            other_id,
            gpui_kit::component::dock::InsertTarget::Tabs {
                node,
                ix: None,
                activate: false,
            },
            window,
            cx,
        )
    });
    surface_a.update_in(cx, |surface, window, cx| {
        surface.open_file(&alias, window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        surface_a.read(cx).active_file() == Some(&canonical) && resource_a.read(cx).is_active()
    })
    .await;
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| editor_a.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("cmd-shift-z");
    assert_eq!(
        editor_a.read_with(cx, |editor, _| editor.text().to_string()),
        typed_before_undo
    );
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        editor_a.read_with(cx, |editor, _| editor.text().to_string()),
        source_for("a")
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("file-language", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("file-language-1", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resource_a.read(cx).language_override() == Some("text.plain")
            && preferences
                .load_file_languages(&workspaces[0])
                .is_ok_and(|choices| {
                    choices.get(&canonical) == Some("text.plain") && choices.get(&alias).is_none()
                })
    })
    .await;
    surface_a.update_in(cx, |surface, window, cx| {
        surface.open_file(&canonical, window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        surface_a
            .read(cx)
            .resource_for_test(&canonical, cx)
            .is_some_and(|resource| {
                resource.entity_id() == resource_a.entity_id()
                    && resource.read(cx).language_override() == Some("text.plain")
            })
    })
    .await;
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(workspaces[1].clone(), window, cx)
    });
    cx.wait_for(handle, Duration::from_secs(15), |_, cx| {
        view.read(cx).saved.metadata.active_workspace.as_ref() == Some(&workspaces[1])
            && view.read(cx).workspace.workspace_switch_state.is_none()
            && view.read(cx).initial_workspace_ready()
    })
    .await;
    let surface_b = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    surface_b.update_in(cx, |surface, window, cx| {
        surface.open_file(&alias, window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        surface_b
            .read(cx)
            .resource_for_test(&canonical, cx)
            .is_some_and(|resource| {
                resource
                    .read(cx)
                    .editor()
                    .is_some_and(|editor| editor.read(cx).language_name().as_ref() == "source.rust")
                    && resource.read(cx).language_override().is_none()
            })
    })
    .await;
    let resource_b = surface_b.read_with(cx, |surface, cx| {
        surface.resource_for_test(&canonical, cx).unwrap()
    });
    assert_ne!(resource_a.entity_id(), resource_b.entity_id());
    for (index, expected) in [(1, Some("text.plain")), (0, None)] {
        cx.update(|window, cx| {
            window.render_frame(cx);
            if window.try_find("file-language-0").is_none() {
                window.click("file-language", cx);
            }
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("file-language-{index}"), cx);
        });
        cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
            resource_b.read(cx).language_override() == expected
                && preferences
                    .load_file_languages(&workspaces[1])
                    .is_ok_and(|choices| {
                        choices.get(&canonical) == expected && choices.get(&alias).is_none()
                    })
        })
        .await;
        assert_eq!(
            preferences
                .load_file_languages(&workspaces[0])
                .unwrap()
                .get(&canonical),
            Some("text.plain")
        );
    }
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(workspaces[0].clone(), window, cx)
    });
    cx.wait_for(handle, Duration::from_secs(15), |_, cx| {
        view.read(cx).saved.metadata.active_workspace.as_ref() == Some(&workspaces[0])
            && view.read(cx).workspace.workspace_switch_state.is_none()
    })
    .await;
    let reopened_surface =
        view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    reopened_surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&alias, window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        reopened_surface
            .read(cx)
            .resource_for_test(&canonical, cx)
            .is_some_and(|resource| {
                resource.read(cx).language_override() == Some("text.plain")
                    && resource.read(cx).editor().is_some_and(|editor| {
                        editor.read(cx).language_name().as_ref() == "text.plain"
                    })
            })
    })
    .await;
    let reopened_resource = reopened_surface.read_with(cx, |surface, cx| {
        surface.resource_for_test(&canonical, cx).unwrap()
    });
    // Ordinary navigation reuses the original canonical file owner.
    assert_eq!(resource_a.entity_id(), reopened_resource.entity_id());
    assert_eq!(surface_a.entity_id(), reopened_surface.entity_id());
    assert_eq!(
        reopened_resource.read_with(cx, |resource, _| resource.editor().unwrap().entity_id()),
        editor_a.entity_id()
    );
    assert_eq!(
        reopened_resource.read_with(cx, |resource, cx| resource
            .editor()
            .unwrap()
            .read(cx)
            .text()
            .to_string()),
        source_for("a")
    );
    for name in ["a", "b"] {
        assert_eq!(
            std::fs::read_to_string(directory.path().join(name).join("file.rs")).unwrap(),
            source_for(name)
        );
    }
}

#[gpui_kit::test]
async fn workspace_switch_rejects_exact_held_parser_reply_after_real_file_release(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let root_a = directory.path().join("a");
    let root_b = directory.path().join("b");
    let original = "fn original() { let text = \"中文🎉\"; }\n";
    let edited = "fn obsolete() { let text = \"delayed 中文🎉\"; }\n";
    let incoming = "fn incoming() { /* 新工作区 */ let value = 42; }\n";
    let mut metadata = UiStateV3::default();
    let mut workspaces = Vec::new();
    for (root, source) in [(&root_a, original), (&root_b, incoming)] {
        std::fs::create_dir(root).unwrap();
        std::fs::write(root.join("file.rs"), source).unwrap();
        let service = crate::files::WorkspaceService::new(root).unwrap();
        let workspace = service.workspace_id().unwrap();
        let project = ProjectId::from_canonical_root(service.root()).unwrap();
        metadata.projects.insert(
            project.clone(),
            ProjectMetadata {
                id: project.clone(),
                display_name: "Race fixture".into(),
                description: None,
            },
        );
        metadata.project_order.push(project.clone());
        metadata.workspaces.insert(
            workspace.clone(),
            WorkspaceDefinition {
                id: workspace.clone(),
                project_id: project,
                name: "Race fixture".into(),
                session_ids: Vec::new(),
            },
        );
        metadata.workspace_order.push(workspace.clone());
        metadata.snapshots.insert(
            workspace.clone(),
            crate::workspaces::dock::WorkspaceSnapshot::empty(&service).unwrap(),
        );
        workspaces.push(workspace);
    }
    metadata.active_workspace = Some(workspaces[0].clone());
    let store = UiMetadataStore::new(directory.path().join("ui-state.json"));
    store.save(&metadata).unwrap();
    let services = AppServices::from_config(StartupConfig {
        metadata_path: store.path().to_path_buf(),
        session_root_override: Some(directory.path().join("sessions")),
    });
    minipi_backend::app::activate_for_desktop(&store, &services.draft_store).unwrap();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow_mut().take().unwrap();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(15), |_, cx| {
        let view = view.read(cx);
        view.initial_workspace_ready()
            && view.file_ui.files_surface.is_some()
            && view.syntax_settings.resources.is_some()
    })
    .await;
    let old_surface = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    let file = WorkspaceFileId::new("file.rs").unwrap();
    old_surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&file, window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        old_surface
            .read(cx)
            .resource_for_test(&file, cx)
            .is_some_and(|resource| {
                resource
                    .read(cx)
                    .syntax_scoped_source()
                    .is_some_and(|(source, _)| source == original)
                    && !resource.read(cx).syntax_running()
            })
    })
    .await;
    let old_resource = old_surface.read_with(cx, |surface, cx| {
        surface.resource_for_test(&file, cx).unwrap()
    });
    let old_editor = old_resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    let old_cache =
        old_resource.read_with(cx, |resource, _| resource.syntax_scoped_source().unwrap());
    let mut gate = old_resource.read_with(cx, |resource, _| resource.hold_syntax_reply(edited));
    assert!(
        gate.job().is_none(),
        "startup job must not consume the gate"
    );
    cx.update(|window, cx| old_editor.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("cmd-a");
    cx.update(|window, cx| {
        window.input(edited, cx);
        window.render_frame(cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, _| gate.ready())
        .await;
    let job = gate.job().expect("matched real edited-file job");
    assert_eq!(job.source, edited);
    assert_eq!(
        job.owner,
        std::fs::canonicalize(&root_a).unwrap().join("file.rs")
    );
    assert!(job.incarnation > 0 && job.revision > 0);
    assert_eq!(
        job.syntax_revision,
        old_resource.read_with(cx, |resource, _| resource
            .syntax_registry()
            .unwrap()
            .status()
            .syntax_revision)
    );
    assert!(!gate.posted() && !gate.resolved());
    assert!(
        old_resource.read_with(cx, |resource, _| resource.syntax_running()
            && resource.syntax_alive())
    );
    assert_eq!(
        old_resource.read_with(cx, |resource, _| resource.syntax_scoped_source().unwrap()),
        old_cache
    );
    eprintln!("workspace race successful parse held before reply: {job:?}");

    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(workspaces[1].clone(), window, cx)
    });
    cx.wait_for(handle, Duration::from_secs(15), |_, cx| {
        view.read(cx).saved.metadata.active_workspace.as_ref() == Some(&workspaces[1])
            && view.read(cx).workspace.workspace_switch_state.is_none()
            && view.read(cx).initial_workspace_ready()
    })
    .await;
    assert!(old_resource.read_with(cx, |resource, _| resource.syntax_alive()));
    assert_eq!(
        old_surface.read_with(cx, |surface, cx| surface
            .resource_for_test(&file, cx)
            .unwrap()
            .entity_id()),
        old_resource.entity_id()
    );
    assert!(!gate.posted() && !gate.resolved());
    assert!(old_resource.read_with(cx, |resource, _| resource.syntax_running()));
    let new_surface = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    assert_ne!(old_surface.entity_id(), new_surface.entity_id());
    new_surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&file, window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        new_surface
            .read(cx)
            .resource_for_test(&file, cx)
            .is_some_and(|resource| {
                resource
                    .read(cx)
                    .syntax_scoped_source()
                    .is_some_and(|(source, _)| source == incoming)
                    && !resource.read(cx).syntax_running()
            })
    })
    .await;
    let new_resource = new_surface.read_with(cx, |surface, cx| {
        surface.resource_for_test(&file, cx).unwrap()
    });
    let new_editor = new_resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    assert_ne!(old_resource.entity_id(), new_resource.entity_id());
    assert_ne!(old_editor.entity_id(), new_editor.entity_id());
    let new_cache =
        new_resource.read_with(cx, |resource, _| resource.syntax_scoped_source().unwrap());
    let new_styles = new_resource.read_with(cx, |resource, cx| resource.syntax_styles(cx));
    assert!(
        new_styles
            .iter()
            .filter_map(|(_, style)| style.color)
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 1
    );
    // Navigation retains the held parser owner. Explicitly close that exact
    // hidden file before delivering its captured reply to test stale rejection.
    old_surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.request_close(&file, window, cx),
            crate::files::CloseRequest::DecisionRequired
        );
    });
    old_surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&file, crate::files::CloseDecision::Discard, window, cx),
            crate::files::CloseRequest::Ready
        );
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !old_resource.read(cx).syntax_alive()
            && old_surface.read(cx).resource_for_test(&file, cx).is_none()
    })
    .await;
    assert!(!gate.posted() && !gate.resolved());
    assert!(old_resource.read_with(cx, |resource, _| resource.syntax_running()));
    gate.release();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        gate.deliver_reply();
        gate.posted() && gate.resolved() && !old_resource.read(cx).syntax_running()
    })
    .await;
    assert!(!old_resource.read_with(cx, |resource, _| resource.syntax_alive()));
    assert_eq!(
        old_resource.read_with(cx, |resource, _| resource.syntax_scoped_source().unwrap()),
        old_cache
    );
    assert_eq!(
        new_resource.read_with(cx, |resource, _| resource.syntax_scoped_source().unwrap()),
        new_cache
    );
    assert_eq!(
        new_resource.read_with(cx, |resource, cx| resource.syntax_styles(cx)),
        new_styles
    );
    assert_eq!(
        new_editor.read_with(cx, |editor, _| editor.text().to_string()),
        incoming
    );
    assert_eq!(
        old_editor.read_with(cx, |editor, _| editor.text().to_string()),
        edited
    );
    assert_eq!(
        std::fs::read(root_a.join("file.rs")).unwrap(),
        original.as_bytes()
    );
    assert_eq!(
        std::fs::read(root_b.join("file.rs")).unwrap(),
        incoming.as_bytes()
    );
    eprintln!(
        "workspace race actual reply posted/resolved and foreground rejection settled; both caches preserved"
    );
}

#[gpui_kit::test]
async fn stock_root_first_languages_use_actual_scopes_colors_and_exact_file_bytes(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let samples = [
        (
            "sample.rs",
            "source.rust",
            "fn main() { /* 中文\n multiline */ let s = r#\"🎉\nraw\"#; }\n",
        ),
        (
            "sample.js",
            "source.js",
            "const s = `中文\n${1 + 2}`; /* first\nsecond */\n",
        ),
        (
            "sample.ts",
            "source.ts",
            "interface User { name: string }\nconst x: number = 42; // 中文🎉\n",
        ),
        (
            "sample.jsx",
            "source.tsx",
            "const view = <div title=\"中文\">{items.map(x => <b>{x}</b>)}</div>;\n",
        ),
        (
            "sample.tsx",
            "source.tsx",
            "const view: JSX.Element = <div title=\"🎉\">{value + 1}</div>;\n",
        ),
        (
            "sample.py",
            "source.python",
            "def hello():\n    s = \"\"\"中文\n🎉 multiline\"\"\"\n    return 42\n",
        ),
        (
            "sample.go",
            "source.go",
            "package main\n/* first\nsecond */\nvar s = `中文\n🎉`\n",
        ),
        (
            "sample.json",
            "source.json",
            "{\r\n  \"中文🎉\": true, \"number\": 42\r\n}\r\n",
        ),
        (
            "sample.toml",
            "source.toml",
            "[package]\nname = \"中文\"\ntext = \"\"\"first\n🎉\"\"\"\n",
        ),
        (
            "sample.yaml",
            "source.yaml",
            "# 中文\nname: true\ntext: |\n  first\n  🎉\n",
        ),
        (
            "sample.md",
            "text.html.markdown",
            "# 中文\n**bold** and `code`\n<div><script>const x = 42;</script></div>\n",
        ),
        (
            "sample.sh",
            "source.shell.bash",
            "#!/bin/bash\n# 中文\necho \"🎉\"\ncat <<EOF\nhello\nEOF\n",
        ),
        (
            "sample.mmd",
            "source.mermaid",
            "graph TD\n%% 中文\nA --> B\n",
        ),
    ];
    for (name, _, source) in samples {
        std::fs::write(root.join(name), source).unwrap();
    }
    let service = crate::files::WorkspaceService::new(&root).unwrap();
    let workspace = service.workspace_id().unwrap();
    let project = ProjectId::from_canonical_root(service.root()).unwrap();
    let mut metadata = UiStateV3::default();
    metadata.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Language matrix".into(),
            description: None,
        },
    );
    metadata.project_order.push(project.clone());
    metadata.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            name: "Language matrix".into(),
            session_ids: Vec::new(),
        },
    );
    metadata.workspace_order.push(workspace.clone());
    metadata.active_workspace = Some(workspace.clone());
    metadata.snapshots.insert(
        workspace,
        crate::workspaces::dock::WorkspaceSnapshot::empty(&service).unwrap(),
    );
    let store = UiMetadataStore::new(directory.path().join("ui-state.json"));
    store.save(&metadata).unwrap();
    let services = AppServices::from_config(StartupConfig {
        metadata_path: store.path().to_path_buf(),
        session_root_override: Some(directory.path().join("sessions")),
    });
    minipi_backend::app::activate_for_desktop(&store, &services.draft_store).unwrap();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow_mut().take().unwrap();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(15), |_, cx| {
        let view = view.read(cx);
        view.initial_workspace_ready()
            && view.file_ui.files_surface.is_some()
            && view.syntax_settings.resources.is_some()
    })
    .await;
    let surface = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    for (name, scope, source) in samples {
        let file = WorkspaceFileId::new(name).unwrap();
        surface.update_in(cx, |surface, window, cx| {
            surface.open_file(&file, window, cx)
        });
        cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
            surface
                .read(cx)
                .resource_for_test(&file, cx)
                .is_some_and(|resource| resource.read(cx).editor().is_some())
        })
        .await;
        cx.wait_for(handle, Duration::from_secs(10), |window, cx| {
            window.render_frame(cx);
            view.read(cx).initial_workspace_ready()
                && surface.read(cx).active_file() == Some(&file)
                && window
                    .try_find("file-editor-viewport")
                    .is_some_and(|element| element.bounds().size.height > gpui_kit::px(0.))
        })
        .await;
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("file-editor-viewport").bounds().size.height > gpui_kit::px(0.));
        });
        let resource = surface.read_with(cx, |surface, cx| {
            surface.resource_for_test(&file, cx).unwrap()
        });
        cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
            resource
                .read(cx)
                .syntax_scoped_source()
                .is_some_and(|(parsed, scopes)| {
                    parsed == source && scopes.iter().any(|item| item.starts_with(scope))
                })
        })
        .await;
        let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.text().to_string()),
            source,
            "{name}"
        );
        let styles = resource.read_with(cx, |resource, cx| resource.syntax_styles(cx));
        assert!(
            styles
                .iter()
                .filter_map(|(_, style)| style.color)
                .collect::<std::collections::HashSet<_>>()
                .len()
                > 1,
            "{name}: no color distinction"
        );
        for (range, _) in styles {
            assert!(
                range.end <= source.len()
                    && source.is_char_boundary(range.start)
                    && source.is_char_boundary(range.end),
                "{name}: {range:?}"
            );
        }
        assert_eq!(
            std::fs::read(root.join(name)).unwrap(),
            source.as_bytes(),
            "{name}"
        );
    }
    let file = WorkspaceFileId::new("sample.mmd").unwrap();
    let resource = surface.read_with(cx, |surface, cx| {
        surface.resource_for_test(&file, cx).unwrap()
    });
    let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("cmd-a");
    let newest = "graph TD\n%% newest 中文🎉\nX --> Y\n";
    cx.update(|window, cx| {
        window.input("graph TD\n%% obsolete 中文🎉\nA --> C\n", cx);
        window.render_frame(cx);
        assert!(
            resource.read(cx).syntax_running(),
            "actual first edit parser request must be in flight"
        );
        window.dispatch_action(Box::new(gpui_kit::base::input::SelectAll), cx);
    });
    // GPUI dispatch_action is deferred until the window update releases.
    // Cross that real action boundary without driving parser completion tasks.
    cx.update(|window, cx| {
        assert!(resource.read(cx).syntax_running());
        window.input(newest, cx);
        window.render_frame(cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resource
            .read(cx)
            .syntax_scoped_source()
            .is_some_and(|(source, _)| source == newest)
            && !resource.read(cx).syntax_running()
    })
    .await;
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        newest
    );
    let before_close =
        resource.read_with(cx, |resource, _| resource.syntax_scoped_source().unwrap());
    cx.simulate_keystrokes("cmd-a");
    cx.update(|window, cx| {
        window.input("graph TD\n%% closed completion 中文🎉\nA --> D\n", cx);
        window.render_frame(cx);
        assert!(
            resource.read(cx).syntax_running(),
            "actual close must race an in-flight request"
        );
        window.click("file-close", cx);
        window.render_frame(cx);
        window.click("file-close-discard", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resource.read(cx).syntax_running()
            && surface.read(cx).resource_for_test(&file, cx).is_none()
    })
    .await;
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.syntax_scoped_source().unwrap()),
        before_close,
        "a completion for the actually closed FilePanel changed its accepted cache"
    );
    assert_eq!(
        std::fs::read(root.join("sample.mmd")).unwrap(),
        samples[12].2.as_bytes()
    );
}

/// Stock Root, production AppView, Files panel and settings handlers. TestPlatform
/// simulates the native picker response; it does not launch an OS picker.
#[gpui_kit::test]
async fn stock_root_files_import_reload_manual_and_appearance_keep_retained_buffers(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let directory = tempfile::tempdir().unwrap();
    let project_root = directory.path().join("project");
    std::fs::create_dir(&project_root).unwrap();
    std::fs::write(
        project_root.join("main.rs"),
        "fn main() { let greeting = \"中文🎉\"; }\n",
    )
    .unwrap();
    std::fs::write(project_root.join("new.bindingfixture"), "hello 中文\n").unwrap();
    let service = crate::files::WorkspaceService::new(&project_root).unwrap();
    let workspace = service.workspace_id().unwrap();
    let project = ProjectId::from_canonical_root(service.root()).unwrap();
    let mut metadata = UiStateV3::default();
    metadata.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Fixture".into(),
            description: None,
        },
    );
    metadata.project_order.push(project.clone());
    metadata.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            name: "Fixture".into(),
            session_ids: Vec::new(),
        },
    );
    metadata.workspace_order.push(workspace.clone());
    metadata.active_workspace = Some(workspace.clone());
    metadata.snapshots.insert(
        workspace.clone(),
        crate::workspaces::dock::WorkspaceSnapshot::empty(&service).unwrap(),
    );
    let path = directory.path().join("ui-state.json");
    let store = UiMetadataStore::new(&path);
    store.save(&metadata).unwrap();
    let services = AppServices::from_config(StartupConfig {
        metadata_path: path.clone(),
        session_root_override: Some(directory.path().join("sessions")),
    });
    minipi_backend::app::activate_for_desktop(&store, &services.draft_store).unwrap();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(15), |_, cx| {
        let view = view.read(cx);
        view.saved.metadata_ready
            && view.file_ui.files_surface.is_some()
            && view.syntax_settings.resources.is_some()
    })
    .await;
    let surface = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    let rust = WorkspaceFileId::new("main.rs").unwrap();
    let unknown = WorkspaceFileId::new("new.bindingfixture").unwrap();
    for file in [&rust, &unknown] {
        surface.update_in(cx, |surface, window, cx| {
            surface.open_file(file, window, cx);
        });
        cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
            surface
                .read(cx)
                .resource_for_test(file, cx)
                .is_some_and(|resource| resource.read(cx).editor().is_some())
        })
        .await;
    }
    let rust_resource = surface.read_with(cx, |surface, cx| {
        surface.resource_for_test(&rust, cx).unwrap()
    });
    let resource = surface.read_with(cx, |surface, cx| {
        surface.resource_for_test(&unknown, cx).unwrap()
    });
    let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    let rust_editor = rust_resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.language_name().to_string()),
        "text.plain"
    );
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        rust_resource
            .read(cx)
            .syntax_styles(cx)
            .iter()
            .filter_map(|(_, style)| style.color)
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 1
    })
    .await;
    let rust_styles = rust_resource.read_with(cx, |resource, cx| resource.syntax_styles(cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings", cx);
        window.render_frame(cx);
        window.click("settings-page-syntax", cx);
    });
    reveal_settings_control(cx, "syntax-import");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("syntax-settings-panel").bounds().size.width > gpui_kit::px(100.));
        window.click("syntax-import", cx);
    });
    let syntax_path = directory.path().join("Binding.sublime-syntax");
    let theme_path = directory.path().join("Custom.tmTheme");
    std::fs::write(&syntax_path, UNKNOWN).unwrap();
    let palette = include_str!("../../../../resources/syntax/themes/InspiredGitHub.tmTheme");
    std::fs::write(&theme_path, palette).unwrap();
    assert!(cx.cx.did_prompt_for_paths());
    cx.cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories);
        Some(vec![syntax_path, theme_path])
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        editor.read(cx).language_name().as_ref() == "source.bindingfixture"
    })
    .await;
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resource
            .read(cx)
            .syntax_styles(cx)
            .iter()
            .filter_map(|(_, style)| style.color)
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 1
    })
    .await;
    let before_rules = resource.read_with(cx, |resource, cx| resource.syntax_styles(cx));
    let resources = view.read_with(cx, |view, _| {
        view.syntax_settings.resources.clone().unwrap()
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources
            .read(cx)
            .registry()
            .themes()
            .iter()
            .any(|theme| theme.id == "user:Custom.tmTheme")
    })
    .await;
    let light_index = resources.read_with(cx, |resources, _| {
        resources
            .registry()
            .themes()
            .iter()
            .position(|theme| theme.id == "user:Custom.tmTheme")
            .unwrap()
            + 1
    });
    reveal_settings_control(cx, "syntax-select-light");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-select-light", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("syntax-theme-light-{light_index}"), cx);
    });
    let before_palette = resource.read_with(cx, |resource, cx| resource.syntax_styles(cx));
    let installed_theme = resources.read_with(cx, |resources, _| {
        resources.directory().join("Custom.tmTheme")
    });
    std::fs::write(&installed_theme, palette.replace("#323232", "#112233")).unwrap();
    reveal_settings_control(cx, "syntax-reload");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-reload", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resource.read(cx).syntax_styles(cx) != before_palette
    })
    .await;
    let installed = resources.read_with(cx, |resources, _| {
        resources.directory().join("Binding.sublime-syntax")
    });
    std::fs::write(
        &installed,
        UNKNOWN.replace(
            "keyword.control.bindingfixture",
            "string.quoted.bindingfixture",
        ),
    )
    .unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-reload", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resource.read(cx).syntax_styles(cx) != before_rules
    })
    .await;
    let before_scan = resource.read_with(cx, |resource, cx| resource.syntax_styles(cx));
    let scan_revision = resources.read_with(cx, |resources, _| resources.status().syntax_revision);
    std::fs::write(
        &installed,
        UNKNOWN.replace(
            "keyword.control.bindingfixture",
            "comment.line.bindingfixture",
        ),
    )
    .unwrap();
    // Observe the production resource timer; no Reload action or artificial delay.
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources.read(cx).status().syntax_revision > scan_revision
            && resource.read(cx).syntax_styles(cx) != before_scan
    })
    .await;
    let before_theme_scan = resource.read_with(cx, |resource, cx| resource.syntax_styles(cx));
    let theme_scan_revision =
        resources.read_with(cx, |resources, _| resources.status().theme_revision);
    std::fs::write(&installed_theme, palette.replace("#323232", "#445566")).unwrap();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources.read(cx).status().theme_revision > theme_scan_revision
            && resource.read(cx).syntax_styles(cx) != before_theme_scan
    })
    .await;
    // Fail each real external format independently. Both accepted resource
    // allocations/revisions and both retained buffers must remain exact.
    for (bad_path, bad_bytes, kind, diagnostic) in [
        (
            &installed_theme,
            "<plist><dict>broken",
            crate::ui::syntax::ResourceKind::Theme,
            "",
        ),
        (
            &installed,
            &UNKNOWN.replace(
                "    - match:",
                "    - include: scope:source.missing_product_dependency\n    - match:",
            ),
            crate::ui::syntax::ResourceKind::Syntax,
            "missing_product_dependency",
        ),
    ] {
        let good_bytes = std::fs::read(bad_path).unwrap();
        let accepted = resources.read_with(cx, |resources, _| {
            (
                resources.status(),
                resources.registry().accepted_resource_identity(),
                resources.registry().languages(),
                resources.registry().themes(),
            )
        });
        let old_styles = resource.read_with(cx, |resource, cx| resource.syntax_styles(cx));
        let old_cache = resource.read_with(cx, |resource, _| resource.syntax_scoped_source());
        let old_rust_styles =
            rust_resource.read_with(cx, |resource, cx| resource.syntax_styles(cx));
        let old_rust_cache =
            rust_resource.read_with(cx, |resource, _| resource.syntax_scoped_source());
        let old_rust_text = rust_editor.read_with(cx, |editor, _| editor.text().to_string());
        std::fs::write(bad_path, bad_bytes).unwrap();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("syntax-reload", cx);
        });
        cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
            !resources.read(cx).loading()
                && resources
                    .read(cx)
                    .status()
                    .diagnostics
                    .iter()
                    .any(|item| item.kind == kind && item.message.contains(diagnostic))
        })
        .await;
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("syntax-resource-diagnostics").is_some());
        });
        resources.read_with(cx, |resources, _| {
            assert_eq!(
                resources.status().syntax_revision,
                accepted.0.syntax_revision
            );
            assert_eq!(resources.status().theme_revision, accepted.0.theme_revision);
            assert_eq!(
                resources.registry().accepted_resource_identity(),
                accepted.1
            );
            assert_eq!(resources.registry().languages(), accepted.2);
            assert_eq!(resources.registry().themes(), accepted.3);
        });
        assert_eq!(
            resource.read_with(cx, |resource, cx| resource.syntax_styles(cx)),
            old_styles
        );
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.syntax_scoped_source()),
            old_cache
        );
        assert_eq!(
            rust_resource.read_with(cx, |resource, cx| resource.syntax_styles(cx)),
            old_rust_styles
        );
        assert_eq!(
            rust_resource.read_with(cx, |resource, _| resource.syntax_scoped_source()),
            old_rust_cache
        );
        assert_eq!(
            rust_editor.read_with(cx, |editor, _| editor.text().to_string()),
            old_rust_text
        );
        assert_eq!(
            std::fs::read(project_root.join("main.rs")).unwrap(),
            old_rust_text.as_bytes()
        );
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.text().to_string()),
            "hello 中文\n"
        );
        assert_eq!(
            rust_resource.read_with(cx, |resource, _| resource.editor().unwrap().entity_id()),
            rust_editor.entity_id()
        );
        assert_eq!(
            std::fs::read(project_root.join("new.bindingfixture")).unwrap(),
            "hello 中文\n".as_bytes()
        );
        std::fs::write(bad_path, good_bytes).unwrap();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("syntax-reload", cx);
        });
        cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
            resources.read(cx).status().diagnostics.is_empty() && !resources.read(cx).loading()
        })
        .await;
        let recovered = resources.read_with(cx, |resources, _| resources.status());
        match kind {
            crate::ui::syntax::ResourceKind::Syntax => {
                assert!(recovered.syntax_revision > accepted.0.syntax_revision)
            }
            crate::ui::syntax::ResourceKind::Theme => {
                assert!(recovered.theme_revision > accepted.0.theme_revision)
            }
            _ => unreachable!(),
        }
        assert_eq!(
            resource.read_with(cx, |resource, cx| resource.syntax_styles(cx)),
            old_styles
        );
    }
    let accepted = resources.read_with(cx, |resources, _| resources.status().syntax_revision);
    std::fs::write(&installed, "invalid grammar").unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-reload", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).status().diagnostics.is_empty()
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("syntax-resource-diagnostics").is_some());
    });
    assert_eq!(
        resources.read_with(cx, |resources, _| resources.status().syntax_revision),
        accepted
    );
    std::fs::write(&installed, UNKNOWN).unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-reload", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources.read(cx).status().diagnostics.is_empty() && !resources.read(cx).loading()
    })
    .await;
    std::fs::remove_file(&installed_theme).unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-reload", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources
            .read(cx)
            .registry()
            .themes()
            .iter()
            .any(|theme| theme.id == "user:Custom.tmTheme")
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("syntax-missing-theme-0").is_some());
    });
    assert!(resource.read_with(cx, |resource, _| resource.syntax_diagnostic().is_some()));
    std::fs::write(&installed_theme, palette.replace("#323232", "#112233")).unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-reload", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources
            .read(cx)
            .registry()
            .themes()
            .iter()
            .any(|theme| theme.id == "user:Custom.tmTheme")
            && resource.read(cx).syntax_diagnostic().is_none()
    })
    .await;
    // Distinct explicit dark choice, selected only through the painted control.
    let dark_index = resources.read_with(cx, |resources, _| {
        resources
            .registry()
            .themes()
            .iter()
            .position(|theme| theme.id == "builtin:base16-ocean.dark")
            .unwrap()
            + 1
    });
    reveal_settings_control(cx, "syntax-select-dark");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-select-dark", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("syntax-theme-dark-{dark_index}"), cx);
    });
    cx.update(|window, cx| {
        window.within("settings-footer").click("settings-done", cx);
        window.render_frame(cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("file-language", cx);
    });
    let plain_index = 1;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("file-language-{plain_index}"), cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        editor.read(cx).language_name().as_ref() == "text.plain"
    })
    .await;
    cx.update(|window, cx| {
        editor.read(cx).focus_handle(cx).focus(window, cx);
        window.render_frame(cx);
    });
    cx.simulate_keystrokes("cmd-a");
    cx.update(|window, cx| window.input("hello newest 中文\n", cx));
    cx.simulate_keystrokes("cmd-a");
    let editor_id = editor.entity_id();
    let retained = editor.read_with(cx, |editor, cx| {
        (
            editor.text().to_string(),
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
            editor.focus_handle(cx),
        )
    });
    view.update_in(cx, |view, window, cx| {
        view.select_appearance(crate::theme::AppearancePreference::Dark, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(editor.entity_id(), editor_id);
    assert_eq!(
        editor.read_with(cx, |editor, cx| (
            editor.text().to_string(),
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
            editor.focus_handle(cx)
        )),
        retained
    );
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        rust_resource.read(cx).syntax_styles(cx) != rust_styles
    })
    .await;
    assert_eq!(
        rust_resource.read_with(cx, |resource, _| resource.editor().unwrap().entity_id()),
        rust_editor.entity_id()
    );
    // Stock input records first-character replacement, the remaining text and
    // trailing newline as three ordinary undo groups. All must survive refresh.
    cx.simulate_keystrokes("cmd-z");
    cx.simulate_keystrokes("cmd-z");
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "hello 中文\n"
    );
    // Actual shared writer, followed by a fresh neutral read of the activated pair.
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx).syntax_settings.language_patches.len() == 1
    })
    .await;
    let writer = view.update_in(cx, |view, _, _| {
        view.saved.client_preferences.take().unwrap()
    });
    std::thread::spawn(move || writer.flush(Duration::from_secs(5)).unwrap())
        .join()
        .unwrap();
    let adopted = minipi_backend::app::read_adopted_split(
        &store,
        &crate::persistence::DraftStore::for_metadata_path(&path),
    )
    .unwrap();
    let restored = crate::persistence::ClientPreferenceStore::new(
        crate::persistence::paths_for_metadata_store(&store),
        adopted.generation,
    );
    assert_eq!(
        restored
            .load_file_languages(&workspace)
            .unwrap()
            .get(&unknown),
        Some("text.plain")
    );
    assert_eq!(
        restored.load_syntax_themes().unwrap().light.as_deref(),
        Some("user:Custom.tmTheme")
    );
    assert_eq!(
        restored.load_syntax_themes().unwrap().dark.as_deref(),
        Some("builtin:base16-ocean.dark")
    );
    assert_eq!(
        std::fs::read_to_string(project_root.join("new.bindingfixture")).unwrap(),
        "hello 中文\n"
    );
    let reopened_services = AppServices::from_config(StartupConfig {
        metadata_path: path,
        session_root_override: Some(directory.path().join("sessions")),
    });
    let reopened_slot = Rc::new(RefCell::new(None));
    let (_, reopened_cx) = cx.cx.add_window_view(|window, cx| {
        let reopened = cx.new(|cx| AppView::test_with_services(window, cx, reopened_services));
        *reopened_slot.borrow_mut() = Some(reopened.clone());
        Root::new(reopened, window, cx)
    });
    let reopened = reopened_slot.borrow().as_ref().unwrap().clone();
    let reopened_handle = reopened_cx.window_handle();
    reopened_cx
        .wait_for(reopened_handle, Duration::from_secs(10), |_, cx| {
            let view = reopened.read(cx);
            view.saved.metadata_ready
                && view.file_ui.files_surface.is_some()
                && view.syntax_settings.resources.is_some()
        })
        .await;
    reopened.read_with(reopened_cx, |view, _| {
        assert_eq!(
            view.syntax_settings.themes.light.as_deref(),
            Some("user:Custom.tmTheme")
        );
        assert_eq!(
            view.syntax_settings.themes.dark.as_deref(),
            Some("builtin:base16-ocean.dark")
        );
    });
    let reopened_surface = reopened.read_with(reopened_cx, |view, _| {
        view.file_ui.files_surface.clone().unwrap()
    });
    reopened_surface.update_in(reopened_cx, |surface, window, cx| {
        surface.open_file(&unknown, window, cx);
    });
    reopened_cx
        .wait_for(reopened_handle, Duration::from_secs(10), |_, cx| {
            reopened_surface
                .read(cx)
                .resource_for_test(&unknown, cx)
                .is_some_and(|resource| {
                    resource.read(cx).editor().is_some_and(|editor| {
                        editor.read(cx).language_name().as_ref() == "text.plain"
                    }) && resource.read(cx).language_override() == Some("text.plain")
                })
        })
        .await;
}

#[gpui_kit::test]
async fn preload_theme_controls_survive_invalid_hydration_and_restore_on_cold_start(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ui-state.json");
    let store = UiMetadataStore::new(&path);
    store.save(&UiStateV3::default()).unwrap();
    let services = AppServices::from_config(StartupConfig {
        metadata_path: path.clone(),
        session_root_override: Some(directory.path().join("sessions")),
    });
    let adopted = minipi_backend::app::activate_for_desktop(&store, &services.draft_store).unwrap();
    let preferences = crate::persistence::ClientPreferenceStore::new(
        crate::persistence::paths_for_metadata_store(&store),
        adopted.generation,
    );
    let original = std::fs::read(preferences.client_state_path()).unwrap();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    view.update_in(cx, |view, _, _| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = false;
    });
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx).syntax_settings.resources.is_some()
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings", cx);
        window.render_frame(cx);
        window.click("settings-page-syntax", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-select-light", cx);
        window.render_frame(cx);
        window.click("syntax-theme-light-1", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-select-dark", cx);
        window.render_frame(cx);
        window.click("syntax-theme-dark-2", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.syntax_settings.themes.light.as_deref(),
            Some("builtin:InspiredGitHub")
        );
        assert_eq!(
            view.syntax_settings.themes.dark.as_deref(),
            Some("builtin:base16-ocean.dark")
        );
        assert!(
            view.shell.notices.is_empty(),
            "preload choices must not report missing-writer errors"
        );
    });
    std::fs::write(preferences.client_state_path(), b"corrupt fixture").unwrap();
    view.update_in(cx, |view, window, cx| {
        view.saved.metadata_ready = true;
        view.saved.client_preferences = Some(crate::persistence::ClientPreferenceCoordinator::new(
            preferences.clone(),
        ));
        view.saved.client_preference_store = Some(preferences.clone());
        view.hydrate_syntax_preferences(window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx).syntax_settings.error.is_some()
    })
    .await;
    assert_eq!(
        std::fs::read(preferences.client_state_path()).unwrap(),
        b"corrupt fixture"
    );
    view.read_with(cx, |view, _| {
        assert!(
            view.syntax_settings.pending_light.is_some()
                && view.syntax_settings.pending_dark.is_some()
        );
        assert!(!view.shell.notices.is_empty());
    });
    std::fs::write(preferences.client_state_path(), original).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.hydrate_syntax_preferences(window, cx)
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx).syntax_settings.error.is_none()
    })
    .await;
    let expected = view.read_with(cx, |view, _| view.syntax_settings.themes.clone());
    let writer = view.update_in(cx, |view, _, _| {
        view.saved.client_preferences.take().unwrap()
    });
    std::thread::spawn(move || writer.flush(Duration::from_secs(5)).unwrap())
        .join()
        .unwrap();
    assert_eq!(preferences.load_syntax_themes().unwrap(), expected);
    let reopened_services = AppServices::from_config(StartupConfig {
        metadata_path: path,
        session_root_override: Some(directory.path().join("sessions")),
    });
    let reopened_slot = Rc::new(RefCell::new(None));
    let (_, reopened_cx) = cx.cx.add_window_view(|window, cx| {
        let reopened = cx.new(|cx| AppView::test_with_services(window, cx, reopened_services));
        *reopened_slot.borrow_mut() = Some(reopened.clone());
        Root::new(reopened, window, cx)
    });
    let reopened = reopened_slot.borrow().as_ref().unwrap().clone();
    let reopened_handle = reopened_cx.window_handle();
    reopened_cx
        .wait_for(reopened_handle, Duration::from_secs(10), |_, cx| {
            let view = reopened.read(cx);
            view.saved.metadata_ready && view.syntax_settings.themes == expected
        })
        .await;
}
