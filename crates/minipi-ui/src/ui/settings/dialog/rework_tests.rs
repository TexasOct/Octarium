//! Painted controls for the two independent REWORK findings.
use crate::domain::settings::locale::{LocalePreference, SupportedLocale};
use crate::domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceFileId};
use crate::persistence::{UiMetadataStore, UiStateV3};
use crate::ui::app::AppView;
use crate::workspaces::registry::ProjectIdExt as _;
use gpui_kit::component::{Root, WindowExt as _};
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Entity, Focusable as _, TestAppContext, VisualContext as _, VisualTestContext,
    point, px, size,
};
use minipi_backend::app::{AppServices, StartupConfig};
use std::{cell::RefCell, rc::Rc, time::Duration};

fn fixture<'a>(
    cx: &'a mut TestAppContext,
    directory: &std::path::Path,
    service: Option<&crate::files::WorkspaceService>,
    missing: Option<String>,
) -> (Entity<AppView>, &'a mut VisualTestContext, UiMetadataStore) {
    crate::ui::test_support::app::init_themed_app(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut metadata = UiStateV3 {
        locale_override: Some("en-US".into()),
        ..Default::default()
    };
    if let Some(service) = service {
        let workspace = service.workspace_id().unwrap();
        let project = ProjectId::from_canonical_root(service.root()).unwrap();
        metadata.projects.insert(
            project.clone(),
            ProjectMetadata {
                id: project.clone(),
                display_name: "Rework".into(),
                description: None,
            },
        );
        metadata.project_order.push(project.clone());
        metadata.workspaces.insert(
            workspace.clone(),
            WorkspaceDefinition {
                id: workspace.clone(),
                project_id: project,
                name: "Rework".into(),
                session_ids: vec![],
            },
        );
        metadata.workspace_order.push(workspace.clone());
        metadata.active_workspace = Some(workspace.clone());
        metadata.snapshots.insert(
            workspace,
            crate::workspaces::dock::WorkspaceSnapshot::empty(service).unwrap(),
        );
    }
    let store = UiMetadataStore::new(directory.join("ui-state.json"));
    store.save(&metadata).unwrap();
    let services = AppServices::from_config(StartupConfig {
        metadata_path: store.path().into(),
        session_root_override: Some(directory.join("sessions")),
    });
    let adopted = minipi_backend::app::activate_for_desktop(&store, &services.draft_store).unwrap();
    if let Some(missing) = missing {
        crate::persistence::ClientPreferenceStore::new(
            crate::persistence::paths_for_metadata_store(&store),
            adopted.generation,
        )
        .apply_syntax_theme_patch(crate::domain::settings::syntax::SyntaxThemePatch::Light(
            Some(missing),
        ))
        .unwrap();
    }
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(size(px(1200.), px(1000.)));
    (view, cx, store)
}

async fn ready(view: &Entity<AppView>, cx: &mut VisualTestContext) {
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(15), |_, cx| {
        let view = view.read(cx);
        view.saved.metadata_ready && view.syntax_settings.resources.is_some()
    })
    .await;
}

fn reveal(cx: &mut VisualTestContext, id: &str) {
    let chrome = cx.update(|window, cx| {
        window.render_frame(cx);
        (
            window.find("settings-categories").bounds(),
            window.find("settings-footer").bounds(),
        )
    });
    for step in 0..32 {
        let (target, content, visible) = cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(
                (
                    window.find("settings-categories").bounds(),
                    window.find("settings-footer").bounds()
                ),
                chrome,
                "wheel scroll must keep categories/footer fixed"
            );
            let target = window.find(id.to_owned());
            (
                target.bounds(),
                window.find("settings-content").bounds(),
                target.visible(),
            )
        });
        if visible
            && target.top() >= content.top() + px(8.)
            && target.bottom() <= content.bottom() - px(8.)
        {
            return;
        }
        if step == 31 {
            eprintln!("unreached {id}: target {target:?}, content {content:?}, visible {visible}");
        }
        cx.simulate_event(gpui_kit::ScrollWheelEvent {
            position: point(content.right() - px(8.), content.center().y),
            delta: gpui_kit::ScrollDelta::Pixels(point(
                px(0.),
                if target.top() < content.top() + px(8.) {
                    px(80.)
                } else {
                    px(-80.)
                },
            )),
            ..Default::default()
        });
    }
    panic!("{id} did not become reachable through real wheel input");
}

fn geometry(cx: &mut VisualTestContext, id: &str, expected: &str) {
    reveal(cx, id);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let outer = window.find(id.to_owned());
        assert!(outer.visible());
        assert!(outer.bounds().size.width > px(0.));
        assert!(outer.bounds().right() <= window.find("settings-content").bounds().right());
        if id.starts_with("syntax-") {
            assert_eq!(outer.label(), Some(expected));
        }
    });
}

#[gpui_kit::test]
async fn rework_long_external_and_missing_labels_keep_real_chevron_reserve(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let missing = format!("missing:opaque-{}", "unbreakable-ID-".repeat(40));
    let (view, cx, _) = fixture(cx, directory.path(), None, Some(missing.clone()));
    ready(&view, cx).await;
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx).syntax_settings.themes.light.as_deref() == Some(&missing)
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-syntax", cx);
    });
    for width in [1200., 760., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        geometry(cx, "syntax-select-light", &missing);
    }
    cx.simulate_resize(size(px(1200.), px(1000.)));
    let long_name = format!("External {}", "very-long-theme-name-".repeat(40));
    let theme = directory.path().join("Long.tmTheme");
    let palette = include_str!("../../../../resources/syntax/themes/InspiredGitHub.tmTheme");
    std::fs::write(
        &theme,
        palette.replace(
            "<string>GitHub</string>",
            &format!("<string>{long_name}</string>"),
        ),
    )
    .unwrap();
    reveal(cx, "syntax-import");
    cx.update(|window, cx| window.click("syntax-import", cx));
    assert!(cx.cx.did_prompt_for_paths());
    cx.cx.simulate_path_prompt_response(|_| Some(vec![theme]));
    let resources = view.read_with(cx, |view, _| {
        view.syntax_settings.resources.clone().unwrap()
    });
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources
            .read(cx)
            .registry()
            .themes()
            .iter()
            .any(|theme| theme.id == "user:Long.tmTheme")
    })
    .await;
    let index = resources.read_with(cx, |resources, _| {
        resources
            .registry()
            .themes()
            .iter()
            .position(|theme| theme.id == "user:Long.tmTheme")
            .unwrap()
            + 1
    });
    reveal(cx, "syntax-select-light");
    cx.update(|window, cx| window.click("syntax-select-light", cx));
    cx.wait_for(handle, Duration::from_secs(10), |window, cx| {
        window.render_frame(cx);
        window
            .try_find(format!("syntax-theme-light-{index}"))
            .is_some_and(|item| item.visible())
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("syntax-theme-light-{index}"), cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |window, cx| {
        window.render_frame(cx);
        view.read(cx).syntax_settings.themes.light.as_deref() == Some("user:Long.tmTheme")
            && window.find("syntax-select-light").label() == Some(long_name.as_str())
    })
    .await;
    for width in [1200., 760., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        geometry(cx, "syntax-select-light", &long_name);
        cx.update(|window, cx| window.click("settings-page-language", cx));
        cx.update(|window, cx| window.render_frame(cx));
        geometry(cx, "locale-selector", "English (United States)");
        cx.update(|window, cx| window.click("settings-page-syntax", cx));
    }
    gpui_kit::component::set_locale("en");
}

#[gpui_kit::test]
async fn rework_open_language_menu_rebuilds_through_real_startup_adoption(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, cx, store) = fixture(cx, directory.path(), None, None);
    ready(&view, cx).await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-language", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-selector", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("locale-choice-1-checked").visible());
        assert_eq!(
            window.find("locale-choice-0-label").label(),
            Some("System default")
        );
    });
    let menu = view.read_with(cx, |view, _| {
        view.locale_menu_probe().unwrap().upgrade().unwrap()
    });
    let focus = menu.read_with(cx, |menu, cx| menu.focus_handle(cx));
    let preferences = view.read_with(cx, |view, _| {
        view.saved.client_preference_store.clone().unwrap()
    });
    for (request, locale, label, checked) in [
        (73, "zh-CN", "系统默认", 2),
        (74, "en-US", "System default", 1),
    ] {
        let mut loaded = preferences.load().unwrap();
        loaded.locale_override = Some(locale.into());
        preferences.apply(&loaded).unwrap();
        let result = crate::ui::shell::persistence::resolve_startup_metadata(request, &store, None);
        view.update_in(cx, |view, window, cx| {
            // Correlate a genuine resolver result; no page/preference assignment.
            view.saved.startup_metadata_request = Some(request);
            view.apply_startup_metadata(result, window, cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("locale-choice-0").visible());
            assert_eq!(window.find("locale-choice-0-label").label(), Some(label));
            assert!(
                window
                    .find(format!("locale-choice-{checked}-checked"))
                    .visible()
            );
            assert!(
                window
                    .try_find(format!(
                        "locale-choice-{}-checked",
                        if checked == 2 { 1 } else { 2 }
                    ))
                    .is_none()
            );
            assert!(focus.contains_focused(window, cx));
        });
        assert_eq!(
            view.read_with(cx, |view, _| view
                .locale_menu_probe()
                .unwrap()
                .upgrade()
                .unwrap()
                .entity_id()),
            menu.entity_id()
        );
    }
    // The rebuilt, still-open row executes its original guarded callback.
    cx.update(|window, cx| window.click("locale-choice-2", cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.locale.preference,
            LocalePreference::Explicit(SupportedLocale::ZhCn)
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("locale-choice-0").is_none());
        assert!(window.has_active_dialog(cx));
    });
    gpui_kit::component::set_locale("en");
}

#[gpui_kit::test]
async fn rework_real_file_keeps_nonzero_wheel_selection_and_undo_through_settings(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let source = format!(
        "// original 中文🌈\n{}",
        "let value = 123; // long retained file\n".repeat(300)
    );
    std::fs::write(project.join("main.rs"), &source).unwrap();
    let service = crate::files::WorkspaceService::new(&project).unwrap();
    let (view, cx, _) = fixture(cx, directory.path(), Some(&service), None);
    ready(&view, cx).await;
    cx.simulate_resize(size(px(1200.), px(700.)));
    let surface = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    let file = WorkspaceFileId::new("main.rs").unwrap();
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&file, window, cx)
    });
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |window, cx| {
        window.render_frame(cx);
        window
            .try_find("file-editor-viewport")
            .is_some_and(|viewport| viewport.visible())
    })
    .await;
    let resource = surface.read_with(cx, |surface, cx| {
        surface.resource_for_test(&file, cx).unwrap()
    });
    let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("cmd-a left");
    cx.update(|window, cx| window.input("X", cx));
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        format!("X{source}")
    );
    cx.simulate_keystrokes("cmd-a");
    let viewport = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("file-editor-viewport").bounds()
    });
    let before_wheel = editor.read_with(cx, |editor, _| editor.scroll_offset());
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-600.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.render_frame(cx));
    let retained = editor.read_with(cx, |editor, cx| {
        (
            editor.text().to_string(),
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
            editor.focus_handle(cx),
        )
    });
    assert_ne!(
        retained.3, before_wheel,
        "actual wheel moves the mounted editor"
    );
    assert!(retained.3.y < px(0.));
    assert_eq!(retained.1, 0..retained.0.len());
    assert!(retained.0[retained.1.clone()].contains("中文🌈"));
    let editor_id = editor.entity_id();
    let assert_retained = |cx: &mut VisualTestContext| {
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.editor().unwrap().entity_id()),
            editor_id
        );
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
    };
    cx.update(|window, cx| window.click("settings", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-dark", cx);
    });
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx).saved.metadata.appearance == crate::theme::AppearancePreference::Dark
    })
    .await;
    assert_retained(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-language", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-selector", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-choice-2", cx);
    });
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx).locale.preference == LocalePreference::Explicit(SupportedLocale::ZhCn)
    })
    .await;
    assert_retained(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-syntax", cx);
    });
    let resources = view.read_with(cx, |view, _| {
        view.syntax_settings.resources.clone().unwrap()
    });
    let theme = directory.path().join("Retained.tmTheme");
    let palette = include_str!("../../../../resources/syntax/themes/InspiredGitHub.tmTheme");
    std::fs::write(&theme, palette).unwrap();
    reveal(cx, "syntax-import");
    cx.update(|window, cx| window.click("syntax-import", cx));
    cx.cx.simulate_path_prompt_response(|_| Some(vec![theme]));
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources
            .read(cx)
            .registry()
            .themes()
            .iter()
            .any(|theme| theme.id == "user:Retained.tmTheme")
    })
    .await;
    assert_retained(cx);
    let index = resources.read_with(cx, |resources, _| {
        resources
            .registry()
            .themes()
            .iter()
            .position(|theme| theme.id == "user:Retained.tmTheme")
            .unwrap()
            + 1
    });
    reveal(cx, "syntax-select-dark");
    cx.update(|window, cx| window.click("syntax-select-dark", cx));
    let handle = cx.window_handle();
    let item = format!("syntax-theme-dark-{index}");
    cx.wait_for(handle, Duration::from_secs(10), |window, cx| {
        window.render_frame(cx);
        window
            .try_find(item.clone())
            .is_some_and(|row| row.visible())
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("syntax-theme-dark-{index}"), cx);
    });
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        view.read(cx).syntax_settings.themes.dark.as_deref() == Some("user:Retained.tmTheme")
    })
    .await;
    assert_retained(cx);
    let installed = resources.read_with(cx, |resources, _| {
        resources.directory().join("Retained.tmTheme")
    });
    let revision = resources.read_with(cx, |resources, _| resources.status().theme_revision);
    std::fs::write(installed, palette.replace("#323232", "#224422")).unwrap();
    reveal(cx, "syntax-reload");
    cx.update(|window, cx| window.click("syntax-reload", cx));
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources.read(cx).status().theme_revision > revision
    })
    .await;
    assert_retained(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-done", cx);
    });
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(1), |window, cx| {
        !window.has_active_dialog(cx)
    })
    .await;
    assert_retained(cx);
    cx.update(|window, _| {
        assert!(
            retained.4.is_focused(window),
            "actual prior editor focus returns"
        )
    });
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        source,
        "ordinary undo history survives all settings operations"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("main.rs")).unwrap(),
        source
    );
    gpui_kit::component::set_locale("en");
}
