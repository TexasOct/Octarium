//! Live locale switching acceptance: the real Language menu, retained surfaces,
//! and durable persistence across an ordinary reopen.

use super::{
    AppView, Duration, Root, TestAppContext, UiMetadataStore, UiStateV3, WorkspaceDock,
    WorkspaceFileId, WorkspaceService, init_themed_app, open_idle_session, register_test_service,
    resolve_startup_metadata, startup_fixture,
};

use crate::domain::settings::locale::{LocalePreference, SupportedLocale};
use crate::ui::sessions::resource::ComposerMode;
use gpui_kit::AppContext as _;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Context, Entity, FocusHandle, InputEvent as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, VisualContext as _, VisualTestContext, Window, div,
    point, px,
};

fn toolkit_locale() -> String {
    gpui_kit::component::locale().to_string()
}

/// Restores the process-wide toolkit locale on drop. `apply_locale_to_retained`
/// calls `gpui_kit::component::set_locale` on every real menu selection, so a
/// test that ends on `zh-CN` would otherwise leak into the next locale test.
struct ToolkitLocaleGuard(String);

impl ToolkitLocaleGuard {
    fn capture() -> Self {
        Self(gpui_kit::component::locale().to_string())
    }
}

impl Drop for ToolkitLocaleGuard {
    fn drop(&mut self) {
        gpui_kit::component::set_locale(&self.0);
    }
}

/// Traverses the real Language menu in both directions and proves the retained
/// dock, panels, scroller, file surface and drafts survive translation.
#[gpui_kit::test]
fn language_menu_switches_locale_and_retains_mounted_state(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let workspace = directory.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(workspace.join("readme.md"), "workspace file\n").unwrap();
    let service = WorkspaceService::new(&workspace).unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    cx.update(|window, cx| {
        let view = view.clone();
        window.replace_root(cx, move |window, cx| {
            let harness = cx.new(|_| LocaleSelectorHarness { view });
            Root::new(harness, window, cx)
        });
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1536.), gpui_kit::px(1000.)));

    // Mount an English workspace with a files surface, then open a dirty file.
    let surface = view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        let mut metadata = UiStateV3 {
            locale_override: Some("en-US".into()),
            ..UiStateV3::default()
        };
        register_test_service(&mut metadata, &service);
        view.saved.metadata = metadata;
        view.saved.persistence = Some(super::PersistenceCoordinator::new(UiMetadataStore::new(
            directory.path().join("ui-state.json"),
        )));
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        view.shell.shell_panels.workspace_visible = true;
        view.locale.preference = LocalePreference::Explicit(SupportedLocale::EnUs);
        view.locale.i18n.set_locale(SupportedLocale::EnUs);
        let surface = cx.new(|cx| {
            super::FilesSurface::new_manual(service.clone(), "workspace", [], window, cx).unwrap()
        });
        view.install_files_surface(surface.clone(), window, cx);
        view.apply_locale_to_retained(window, cx);
        surface
    });
    let file_id = WorkspaceFileId::new("readme.md").unwrap();
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&file_id, window, cx);
        surface.complete_manual_io(window, cx);
        surface.edit_for_test(&file_id, "changed readme\n", window, cx);
    });
    view.update_in(cx, |view, window, cx| {
        view.open_file_panel(&surface, &file_id, window, cx);
    });
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    let file_panel = surface.read_with(cx, |surface, _| surface.panel(&file_id).unwrap().clone());
    file_panel.update_in(cx, |panel, window, cx| panel.focus_panel(window, cx));
    cx.simulate_keystrokes("cmd-a");
    let editor_before = file_panel.read_with(cx, |panel, cx| panel.locale_editor_probe(cx));
    assert!(
        !editor_before.1.is_empty(),
        "loaded dirty buffer has a real selection"
    );

    // Two retained sessions; the second stays inactive until after the switch.
    let first = open_idle_session(&view, cx, service.root().to_path_buf(), "first");
    let second = open_idle_session(&view, cx, service.root().to_path_buf(), "second");
    view.read_with(cx, |view, _| view.session_resource(&second).unwrap())
        .update(cx, |resource, cx| {
            resource.set_name(None);
            cx.notify();
        });
    view.update_in(cx, |view, window, cx| {
        view.select_session(first.clone(), window, cx);
    });

    let panel_a = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(&first)
            .unwrap()
            .clone()
    });
    let panel_id = panel_a.entity_id();
    let panel_b = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(&second)
            .unwrap()
            .clone()
    });
    assert_eq!(
        panel_b
            .read_with(cx, gpui_kit::component::dock::Panel::tab_name)
            .unwrap()
            .as_ref(),
        "New session"
    );
    let scroller_id = panel_a.read_with(cx, |panel, _| panel.scroller().entity_id());
    let surface_id = surface.entity_id();
    let file_panel_id = surface.read_with(cx, |surface, _| {
        surface.panel(&file_id).unwrap().entity_id()
    });
    let dock_id = view.read_with(cx, |view, _| {
        view.workspace
            .workspace_dock
            .as_ref()
            .unwrap()
            .area()
            .entity_id()
    });

    // Populate the stream with a real thought and surrounding messages.
    // The display key is obtained after projection, then the rendered header
    // is activated before pausing within that expanded row.
    view.read_with(cx, |view, _| view.session_resource(&first).unwrap())
        .update(cx, |resource, cx| {
            resource.drafts_mut().prompt = "prompt draft".into();
            resource.drafts_mut().steer = "steer draft".into();
            resource.drafts_mut().follow_up = "follow-up draft".into();
            resource.conversation_mut().current_model = Some("model-xyz".into());
            resource.conversation_mut().current_thinking_level = Some("high".into());
            resource.set_composer_mode(ComposerMode::FollowUp);
            resource.conversation_mut().timeline =
                std::iter::once(crate::domain::TimelineItem::Message(
                    crate::domain::session::message::NormalizedMessage::new(
                        crate::domain::session::message::MessageRole::Assistant,
                        vec![crate::domain::session::message::ContentBlock::Thinking(
                            "thought selection 中文\t source\n".repeat(80),
                        )],
                        serde_json::json!({"role": "assistant"}),
                    ),
                ))
                .chain((0..80).map(|index| {
                    crate::domain::TimelineItem::Message(
                        crate::domain::session::message::NormalizedMessage::new(
                            crate::domain::session::message::MessageRole::Assistant,
                            vec![crate::domain::session::message::ContentBlock::Text(
                                format!("surrounding message {index}"),
                            )],
                            serde_json::json!({"role": "assistant"}),
                        ),
                    )
                }))
                .collect();
            cx.notify();
        });
    // Complete deferred file/dock activation before selecting the transcript.
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.select_session(first.clone(), window, cx)
    });
    panel_a.update(cx, |_, cx| cx.notify());
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    let disclosure_key = panel_a.read_with(cx, |panel, _| panel.locale_disclosure_probe(0, 0));
    panel_a.update(cx, |panel, cx| {
        panel.pause_locale_probe(gpui_kit::px(0.), cx)
    });
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    cx.update(|window, cx| window.click(format!("{disclosure_key}-header"), cx));
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    panel_a.update(cx, |panel, cx| {
        panel.pause_locale_probe(gpui_kit::px(32.), cx)
    });
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    let stream_before = panel_a.read_with(cx, |panel, cx| panel.locale_stream_probe(cx));
    assert!(!stream_before.3);
    assert!(stream_before.2 > gpui_kit::px(0.));
    panel_a.update_in(cx, |panel, window, cx| {
        panel.composer_focus_handle(cx).focus(window, cx)
    });
    cx.simulate_keystrokes("cmd-a");
    let composer_before = panel_a.read_with(cx, |panel, cx| panel.locale_composer_probe(cx));
    assert!(!composer_before.1.is_empty());
    let (thought_bounds, viewport) = cx.update(|window, _| {
        (
            window
                .within(disclosure_key.clone())
                .find("session-detail-expanded-content")
                .bounds(),
            window.find("session-conversation").bounds(),
        )
    });
    let y = thought_bounds.top().max(viewport.top()) + gpui_kit::px(36.);
    let start = gpui_kit::point(thought_bounds.left() + gpui_kit::px(1.), y);
    let end = gpui_kit::point(
        (thought_bounds.left() + gpui_kit::px(88.)).min(thought_bounds.right() - gpui_kit::px(1.)),
        y,
    );
    cx.simulate_mouse_down(
        start,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        end,
        Some(gpui_kit::MouseButton::Left),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        end,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    let selection_before = cx.update(gpui_kit::base::TextSelection::selected_text);
    assert!(
        !selection_before.is_empty(),
        "paused thought selection uses the mounted text origin"
    );
    assert_eq!(selection_before, "thought sele");
    let drafts_before = surface.read_with(cx, |surface, cx| {
        surface
            .snapshot_drafts(cx)
            .unwrap()
            .into_iter()
            .map(|draft| draft.text)
            .collect::<Vec<_>>()
    });

    // English baseline copy.
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("locale-selector").label(), Some("Language"));
        assert_eq!(window.find("new-session").label(), Some("New session"));
        assert_eq!(
            window.find("toggle-workspace-files").label(),
            Some("Hide files")
        );
        assert_eq!(
            window.find("session-composer-send").label(),
            Some("Send prompt")
        );
        assert_eq!(
            window
                .within(disclosure_key.clone())
                .find("session-detail-action-label")
                .label(),
            Some("Thinking")
        );
    });

    // Record every pointer boundary before asserting, so a failure still
    // exercises the actual menu callbacks in both directions.
    let mut menu_selections = Vec::new();
    // Traverse the real menu to Chinese.
    cx.update(|window, cx| {
        window.click("locale-selector", cx);
        menu_selections.push((
            "Chinese globe",
            gpui_kit::base::TextSelection::selected_text(window, cx),
        ));
        window.render_frame(cx);
        assert!(window.find("locale-choice-0").visible());
        assert!(window.find("locale-choice-2").visible());
        window.click("locale-choice-2", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        menu_selections.push((
            "Chinese item",
            gpui_kit::base::TextSelection::selected_text(window, cx),
        ));
        assert!(window.try_find("locale-choice-0").is_none());
        assert_eq!(window.find("locale-selector").label(), Some("语言"));
        assert_eq!(window.find("new-session").label(), Some("新建会话"));
        assert_eq!(
            window.find("toggle-workspace-files").label(),
            Some("隐藏文件")
        );
        assert_eq!(
            window.find("session-composer-send").label(),
            Some("发送提示")
        );
        assert_eq!(
            window
                .within(disclosure_key.clone())
                .find("session-detail-action-label")
                .label(),
            Some("思考中")
        );
    });

    // The toolkit process locale follows the window language.
    assert_eq!(toolkit_locale(), "zh-CN");
    assert_eq!(
        panel_a
            .read_with(cx, gpui_kit::component::dock::Panel::tab_name)
            .unwrap()
            .as_ref(),
        "first"
    );
    assert_eq!(
        panel_b
            .read_with(cx, gpui_kit::component::dock::Panel::tab_name)
            .unwrap()
            .as_ref(),
        "新会话"
    );
    // Switch back through the mounted globe and English item without
    // selecting the transcript again.
    cx.update(|window, cx| {
        window.click("locale-selector", cx);
        menu_selections.push((
            "English globe",
            gpui_kit::base::TextSelection::selected_text(window, cx),
        ));
        window.render_frame(cx);
        window.click("locale-choice-1", cx);
    });
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    menu_selections.push((
        "English item",
        cx.update(gpui_kit::base::TextSelection::selected_text),
    ));
    cx.update(|window, cx| {
        window.click("locale-selector", cx);
        window.render_frame(cx);
        window.click("locale-choice-2", cx);
    });
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    menu_selections.push((
        "Chinese round trip",
        cx.update(gpui_kit::base::TextSelection::selected_text),
    ));

    // Retained identities and state survive the switch.
    assert_eq!(panel_a.entity_id(), panel_id);
    assert_eq!(
        panel_a.read_with(cx, |panel, _| panel.scroller().entity_id()),
        scroller_id
    );
    assert_eq!(surface.entity_id(), surface_id);
    cx.update(|window, _| {
        assert_eq!(
            window.find(("workspace-tab-close", panel_id)).label(),
            Some("关闭标签页")
        );
        assert_eq!(
            window.find(("workspace-tab-close", file_panel_id)).label(),
            Some("关闭标签页")
        );
    });
    assert_eq!(
        file_panel.read_with(cx, |panel, cx| panel.locale_editor_probe(cx)),
        editor_before
    );
    assert_eq!(
        panel_a.read_with(cx, |panel, cx| panel.locale_composer_probe(cx)),
        composer_before
    );
    assert_eq!(
        surface.read_with(cx, |surface, _| surface
            .panel(&file_id)
            .unwrap()
            .entity_id()),
        file_panel_id
    );
    assert_eq!(
        view.read_with(cx, |view, _| view
            .workspace
            .workspace_dock
            .as_ref()
            .unwrap()
            .area()
            .entity_id()),
        dock_id
    );
    assert_eq!(
        surface.read_with(cx, |surface, cx| {
            surface
                .snapshot_drafts(cx)
                .unwrap()
                .into_iter()
                .map(|draft| draft.text)
                .collect::<Vec<_>>()
        }),
        drafts_before
    );
    view.read_with(cx, |view, cx| {
        let resource = view.session_resource(&first).unwrap();
        resource.read_with(cx, |resource, _| {
            assert_eq!(resource.conversation().drafts.prompt, "prompt draft");
            assert_eq!(resource.conversation().drafts.steer, "steer draft");
            assert_eq!(resource.conversation().drafts.follow_up, "follow-up draft");
            assert_eq!(
                resource.conversation().current_model.as_deref(),
                Some("model-xyz")
            );
            assert_eq!(
                resource.conversation().current_thinking_level.as_deref(),
                Some("high")
            );
            assert_eq!(resource.composer_mode(), ComposerMode::FollowUp);
            assert!(resource.is_expanded(&disclosure_key));
        });
    });
    assert_eq!(
        panel_a.read_with(cx, |panel, cx| panel.locale_stream_probe(cx)),
        stream_before,
        "actual expanded display keys and the paused logical anchor must survive translation"
    );

    // Mounting the previously inactive session after the switch uses Chinese.
    view.update_in(cx, |view, window, cx| {
        view.select_session(second.clone(), window, cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("session-composer-send").label(),
            Some("发送提示")
        );
    });

    // Switch back to English through the real menu.
    cx.update(|window, cx| {
        window.click("locale-selector", cx);
        window.render_frame(cx);
        window.click("locale-choice-1", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("locale-selector").label(), Some("Language"));
        assert_eq!(window.find("new-session").label(), Some("New session"));
        assert_eq!(
            window.find("session-composer-send").label(),
            Some("Send prompt")
        );
    });
    // The stored disclosure survives the round trip back to English as well.
    view.read_with(cx, |view, _| view.session_resource(&first).unwrap())
        .read_with(cx, |resource, _| {
            assert!(resource.is_expanded(&disclosure_key));
        });
    view.update_in(cx, |view, window, cx| {
        view.select_session(first.clone(), window, cx)
    });
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    assert_eq!(
        panel_a.read_with(cx, |panel, cx| panel.locale_stream_probe(cx)),
        stream_before
    );
    assert_eq!(toolkit_locale(), "en");
    assert_eq!(
        panel_b
            .read_with(cx, gpui_kit::component::dock::Panel::tab_name)
            .unwrap()
            .as_ref(),
        "New session"
    );
    assert_eq!(
        menu_selections,
        [
            "Chinese globe",
            "Chinese item",
            "English globe",
            "English item",
            "Chinese round trip"
        ]
        .map(|boundary| (boundary, selection_before.clone())),
        "physical Language globe and popup clicks must preserve the original transcript selection byte for byte"
    );
}

/// The menu selection reaches the activated client document, a fresh AppView
/// restores the persisted language, and the legacy rollback document is
/// untouched.
#[gpui_kit::test]
fn locale_selection_writes_durable_override(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let workspace = directory.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let service = WorkspaceService::new(&workspace).unwrap();
    let metadata_path = directory.path().join("ui-state.json");
    let store = UiMetadataStore::new(&metadata_path);
    let mut metadata = UiStateV3 {
        locale_override: Some("en-US".into()),
        ..UiStateV3::default()
    };
    register_test_service(&mut metadata, &service);
    store.save(&metadata).unwrap();

    // Activate the split pair so the locale write has a client document to
    // target, then compose the preference store exactly as startup does.
    let draft_store = crate::persistence::DraftStore::for_metadata_path(&metadata_path);
    let paths = crate::persistence::paths_for_metadata_store(&store);
    let generation = "gen-locale-test".to_owned();
    let outcome = crate::persistence::migrate(crate::persistence::MigrationRequest {
        metadata_store: &store,
        draft_store: &draft_store,
        paths: paths.clone(),
        generation: generation.clone(),
        backend_id: minipi_api::BackendId::parse("local-locale-test").unwrap(),
    })
    .unwrap();
    assert!(matches!(
        outcome,
        crate::persistence::MigrationOutcome::Activated(_)
    ));
    let preference_store = crate::persistence::ClientPreferenceStore::new(paths, generation);

    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    cx.update(|window, cx| {
        let view = view.clone();
        window.replace_root(cx, move |window, cx| {
            let harness = cx.new(|_| LocaleSelectorHarness { view });
            Root::new(harness, window, cx)
        });
    });
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = metadata.clone();
        view.saved.persistence = Some(super::PersistenceCoordinator::new(store.clone()));
        view.saved.client_preferences = Some(crate::persistence::ClientPreferenceCoordinator::new(
            preference_store.clone(),
        ));
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        view.locale.preference = LocalePreference::Explicit(SupportedLocale::EnUs);
        view.locale.i18n.set_locale(SupportedLocale::EnUs);
    });

    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-selector", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-choice-2", cx);
    });
    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        view.saved
            .client_preferences
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(2))
            .unwrap();
    });

    // The selection reaches the activated client document...
    let persisted = preference_store.load().unwrap();
    assert_eq!(persisted.locale_override.as_deref(), Some("zh-CN"));
    // ...while the legacy rollback document keeps its original locale, theme,
    // workspace selection and projects.
    let legacy = store.load().unwrap();
    assert_eq!(legacy.locale_override.as_deref(), Some("en-US"));
    assert_eq!(legacy.theme_preset, metadata.theme_preset);
    assert_eq!(legacy.active_workspace, metadata.active_workspace);
    assert_eq!(legacy.projects.len(), metadata.projects.len());
}

/// A fresh ordinary AppView resolves persisted Chinese on startup.
#[gpui_kit::test]
fn fresh_appview_restores_persisted_chinese(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    let directory = tempfile::tempdir().unwrap();
    let workspace = directory.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let service = WorkspaceService::new(&workspace).unwrap();
    let mut metadata = UiStateV3 {
        locale_override: Some("zh-CN".into()),
        ..UiStateV3::default()
    };
    register_test_service(&mut metadata, &service);
    let metadata_path = directory.path().join("ui-state.json");
    UiMetadataStore::new(metadata_path.clone())
        .save(&metadata)
        .unwrap();

    let (view, store, cx) = startup_fixture(cx, metadata_path);
    cx.update(|window, cx| {
        let view = view.clone();
        window.replace_root(cx, move |window, cx| {
            let harness = cx.new(|_| LocaleSelectorHarness { view });
            Root::new(harness, window, cx)
        });
    });
    let result = resolve_startup_metadata(1, &store, None);
    assert!(
        result.load.diagnostic.is_none(),
        "fixture must restore without recovery"
    );
    view.update_in(cx, |view, window, cx| {
        view.apply_startup_metadata(result, window, cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("locale-selector").label(), Some("语言"));
    });
    assert_eq!(
        view.read_with(cx, |view, _| view.locale.resolved_locale()),
        SupportedLocale::ZhCn
    );
}

/// The root project-removal dialog formats its copy at render time, so it
/// follows the current language instead of the strings captured when it opened.
#[gpui_kit::test]
fn project_removal_dialog_renders_current_locale(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = captured.clone();
    let (_root, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| crate::ui::test_support::app::new_isolated_app(window, cx));
        *capture.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    let project = view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        let mut metadata = UiStateV3::default();
        register_test_service(&mut metadata, &service);
        metadata.select_workspace(None).unwrap();
        view.saved.metadata = metadata;
        view.saved.persistence = Some(super::PersistenceCoordinator::new(UiMetadataStore::new(
            directory.path().join("dialog-ui-state.json"),
        )));
        view.workspace.workspace_root = None;
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        view.locale.preference = LocalePreference::Explicit(SupportedLocale::EnUs);
        view.locale.i18n.set_locale(SupportedLocale::EnUs);
        view.saved.metadata.project_order[0].clone()
    });

    // Open the removal dialog first, in English, through the real row menu.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("project-menu-{}", project.as_str()), cx);
        window.render_frame(cx);
        window.within("popup-menu").click(2usize, cx);
        window.render_frame(cx);
        let dialog = window.within("dialog-0");
        assert_eq!(dialog.find("ok").label(), Some("Remove project"));
        assert_eq!(dialog.find("cancel").label(), Some("Cancel"));
    });

    // A modal dialog occludes the globe, so this test cannot traverse the real
    // menu while the dialog is registered. It instead invokes the same
    // `select_locale` entry point the menu callback uses, with the real
    // window, and proves the still-registered builder re-formats its copy.
    view.update_in(cx, |view, window, cx| {
        view.select_locale(
            LocalePreference::Explicit(SupportedLocale::ZhCn),
            window,
            cx,
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
        let dialog = window.within("dialog-0");
        assert_eq!(dialog.find("ok").label(), Some("移除项目"));
        assert_eq!(dialog.find("cancel").label(), Some("取消"));
    });
}

/// Isolate the production page selector beside the retained workspace so the
/// existing selection controls can test menu behavior independently of modal focus.
struct LocaleSelectorHarness {
    view: Entity<AppView>,
}

impl Render for LocaleSelectorHarness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selector = self
            .view
            .update(cx, |view, cx| view.render_locale_selector(window, cx));
        div().size_full().child(self.view.clone()).child(
            div()
                .absolute()
                .left(px(80.))
                .top(px(8.))
                .w(px(200.))
                .child(selector),
        )
    }
}

/// A real AppView locale control shares a Base Root with a small selectable
/// surface. The populated-session regression above remains the retention gate.
struct LocaleControlHarness {
    view: Entity<AppView>,
    outside_focus: FocusHandle,
}

impl Render for LocaleControlHarness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.outside_focus.clone();
        let selector = self
            .view
            .update(cx, |view, cx| view.render_locale_selector(window, cx));
        div()
            .size_full()
            .child(self.view.clone())
            .child(
                div()
                    .absolute()
                    .left(px(80.))
                    .top(px(8.))
                    .w(px(200.))
                    .child(selector),
            )
            .child(
                div()
                    .absolute()
                    .left(px(320.))
                    .top(px(140.))
                    .w(px(360.))
                    .child(div().id("locale-test-selection").test_support().child(
                        gpui_kit::base::SelectableText::new(
                            "locale-test-text",
                            "thought selection 中文 source",
                        ),
                    ))
                    .child(
                        div().track_focus(&self.outside_focus).child(
                            gpui_kit::component::button::Button::new("locale-outside-focus")
                                .label("Outside locale controls")
                                .on_click(move |_, window, cx| focus.focus(window, cx)),
                        ),
                    ),
            )
    }
}

fn locale_control_fixture(
    cx: &mut TestAppContext,
    path: std::path::PathBuf,
) -> (
    Entity<AppView>,
    Entity<Root>,
    FocusHandle,
    &mut VisualTestContext,
) {
    let (view, _, cx) = startup_fixture(cx, path);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata.locale_override = Some("en-US".into());
        view.locale.preference = LocalePreference::Explicit(SupportedLocale::EnUs);
        view.locale.i18n.set_locale(SupportedLocale::EnUs);
        view.apply_locale_to_retained(window, cx);
    });
    let (root, focus) = cx.update(|window, cx| {
        let focus = cx.focus_handle();
        let content = cx.new(|_| LocaleControlHarness {
            view: view.clone(),
            outside_focus: focus.clone(),
        });
        let root = window.replace_root(cx, |window, cx| Root::new(content, window, cx));
        (root, focus)
    });
    cx.simulate_resize(gpui_kit::size(px(1536.), px(1000.)));
    locale_frames(cx);
    (view, root, focus, cx)
}

fn locale_frames(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn select_locale_test_text(cx: &mut VisualTestContext) -> String {
    let bounds = cx.update(|window, _| window.find("locale-test-selection").bounds());
    let start = point(bounds.left() + px(1.), bounds.top() + px(9.));
    let end = point(bounds.left() + px(88.), start.y);
    cx.simulate_mouse_down(start, gpui_kit::MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, Some(gpui_kit::MouseButton::Left), Default::default());
    cx.simulate_mouse_up(end, gpui_kit::MouseButton::Left, Default::default());
    locale_frames(cx);
    let selection = cx.update(gpui_kit::base::TextSelection::selected_text);
    assert!(!selection.is_empty());
    selection
}

#[gpui_kit::test]
fn locale_pointer_release_cancel_padding_and_outside_focus(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    let directory = tempfile::tempdir().unwrap();
    let (view, _root, focus, cx) = locale_control_fixture(cx, directory.path().join("ui.json"));
    let original = select_locale_test_text(cx);
    cx.update(|window, cx| focus.focus(window, cx));
    let trigger = cx.update(|window, _| window.find("locale-selector").bounds().center());
    let outside = cx.update(|window, _| window.find("locale-outside-focus").bounds().center());
    // A cancelled trigger press preserves selection without opening anything.
    cx.simulate_mouse_down(trigger, gpui_kit::MouseButton::Left, Default::default());
    assert!(cx.update(|window, _| window.try_find("locale-choice-0").is_none()));
    cx.simulate_mouse_move(
        outside,
        Some(gpui_kit::MouseButton::Left),
        Default::default(),
    );
    cx.simulate_mouse_up(outside, gpui_kit::MouseButton::Left, Default::default());
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        original
    );
    // Window deactivation cancels an unfinished press, even if release later
    // lands back on the trigger. Non-left presses keep their normal routing.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.simulate_mouse_down(trigger, gpui_kit::MouseButton::Left, Default::default());
    cx.deactivate_window();
    cx.run_until_parked();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.simulate_mouse_up(trigger, gpui_kit::MouseButton::Left, Default::default());
    locale_frames(cx);
    assert!(cx.update(|window, _| window.try_find("locale-choice-0").is_none()));
    cx.simulate_mouse_down(trigger, gpui_kit::MouseButton::Right, Default::default());
    cx.simulate_mouse_up(trigger, gpui_kit::MouseButton::Right, Default::default());
    assert!(cx.update(|window, _| window.try_find("locale-choice-0").is_none()));
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        original
    );
    // Establish the focus the menu must restore after the separate window
    // activation test, which follows the platform's own focus lifecycle.
    cx.update(|window, cx| focus.focus(window, cx));
    locale_frames(cx);
    assert!(cx.update(|window, _| focus.is_focused(window)));
    cx.update(|window, cx| window.click("locale-selector", cx));
    locale_frames(cx);
    let menu = view.read_with(cx, |view, _| view.locale_menu_probe().unwrap());
    let (english, chinese, padding) = cx.update(|window, _| {
        let english = window.find("locale-choice-1").bounds();
        let chinese = window.find("locale-choice-2").bounds();
        let bounds = window.find("locale-choice-0").bounds();
        (
            english,
            chinese,
            point(bounds.center().x, bounds.top() - px(2.)),
        )
    });
    // Padding is selection-safe but cannot choose a language.
    cx.simulate_click(padding, Default::default());
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        original
    );
    // A press on one item and release on a different item cannot activate it.
    cx.simulate_mouse_down(
        chinese.center(),
        gpui_kit::MouseButton::Left,
        Default::default(),
    );
    cx.simulate_mouse_move(
        english.center(),
        Some(gpui_kit::MouseButton::Left),
        Default::default(),
    );
    cx.simulate_mouse_up(
        english.center(),
        gpui_kit::MouseButton::Left,
        Default::default(),
    );
    assert_eq!(
        view.read_with(cx, |view, _| view.locale.resolved_locale()),
        SupportedLocale::EnUs
    );
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        original
    );
    assert!(menu.upgrade().is_some());
    // The measured row's leading inset/check region is also an item hit area.
    cx.simulate_click(
        point(chinese.left() + px(1.), chinese.center().y),
        Default::default(),
    );
    locale_frames(cx);
    assert_eq!(
        view.read_with(cx, |view, _| view.locale.resolved_locale()),
        SupportedLocale::ZhCn
    );
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        original
    );
    assert!(
        menu.upgrade().is_some(),
        "Select state is retained after dismissal"
    );
    assert!(!view.read_with(cx, |view, cx| view.locale_selector_open(cx)));
    assert!(cx.update(|window, _| focus.is_focused(window)));
    cx.update(|window, cx| window.click("locale-selector", cx));
    locale_frames(cx);
    // Outside presses retain Base's ordinary clearing and the target's focus.
    cx.update(|window, cx| window.click("locale-outside-focus", cx));
    locale_frames(cx);
    assert_eq!(cx.update(gpui_kit::base::TextSelection::selected_text), "");
    assert!(cx.update(|window, _| window.try_find("locale-choice-0").is_none()));
    assert!(cx.update(|window, _| focus.is_focused(window)));
}

#[gpui_kit::test]
fn locale_keyboard_open_choice_escape_and_cancelled_press(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    let directory = tempfile::tempdir().unwrap();
    let (view, _root, focus, cx) = locale_control_fixture(cx, directory.path().join("ui.json"));
    let original = select_locale_test_text(cx);
    cx.update(|window, cx| focus.focus(window, cx));
    // Traverse actual Root Tab bindings to the rendered trigger.
    for _ in 0..100 {
        if cx.update(|window, _| window.find("locale-selector").focused() == Some(true)) {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    assert!(cx.update(|window, _| window.find("locale-selector").focused() == Some(true)));
    let trigger_focus = cx.update(|window, cx| window.focused(cx).unwrap());
    let trigger = cx.update(|window, _| window.find("locale-selector").bounds().center());
    cx.simulate_mouse_down(trigger, gpui_kit::MouseButton::Left, Default::default());
    cx.simulate_keystrokes("enter");
    locale_frames(cx);
    // Confirm replaces the pending pointer activation. Its release must not
    // toggle the newly opened menu a second time.
    cx.simulate_mouse_up(trigger, gpui_kit::MouseButton::Left, Default::default());
    locale_frames(cx);
    assert!(cx.update(|window, _| window.find("locale-choice-0").visible()));
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        original
    );
    cx.simulate_keystrokes("down enter");
    locale_frames(cx);
    assert_eq!(
        view.read_with(cx, |view, _| view.locale.resolved_locale()),
        SupportedLocale::ZhCn
    );
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        original
    );
    assert!(cx.update(|window, _| trigger_focus.is_focused(window)));
    cx.simulate_keystrokes("space");
    locale_frames(cx);
    cx.simulate_keystrokes("up enter");
    locale_frames(cx);
    assert_eq!(
        view.read_with(cx, |view, _| view.locale.resolved_locale()),
        SupportedLocale::EnUs
    );
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        original
    );
    cx.simulate_keystrokes("enter");
    locale_frames(cx);
    let item = cx.update(|window, _| window.find("locale-choice-2").bounds().center());
    cx.simulate_mouse_down(item, gpui_kit::MouseButton::Left, Default::default());
    cx.simulate_keystrokes("escape");
    locale_frames(cx);
    cx.simulate_mouse_up(item, gpui_kit::MouseButton::Left, Default::default());
    locale_frames(cx);
    assert!(cx.update(|window, _| window.try_find("locale-choice-0").is_none()));
    assert_eq!(
        view.read_with(cx, |view, _| view.locale.resolved_locale()),
        SupportedLocale::EnUs
    );
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        original
    );
    assert!(cx.update(|window, _| trigger_focus.is_focused(window)));
}

#[gpui_kit::test]
fn locale_guards_are_per_window_and_release_pending_open_menu(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    let directory = tempfile::tempdir().unwrap();
    let (first, first_root, _, first_cx) =
        locale_control_fixture(cx, directory.path().join("first.json"));
    let first_window = first_cx.window_handle();
    let first_guard = first_root.read_with(first_cx, |root, _| {
        root.plugin::<crate::ui::settings::locale::LocaleSelectionGuard>()
            .unwrap()
            .downgrade()
    });
    let first_selection = select_locale_test_text(first_cx);
    first_cx.update(|window, cx| window.click("locale-selector", cx));
    locale_frames(first_cx);
    let first_menu = first.read_with(first_cx, |view, _| view.locale_menu_probe().unwrap());
    let (second, second_root, _, second_cx) =
        locale_control_fixture(cx, directory.path().join("second.json"));
    let second_guard = second_root.read_with(second_cx, |root, _| {
        root.plugin::<crate::ui::settings::locale::LocaleSelectionGuard>()
            .unwrap()
            .downgrade()
    });
    assert_ne!(first_guard.entity_id(), second_guard.entity_id());
    assert_eq!(
        second_cx.update(gpui_kit::base::TextSelection::selected_text),
        ""
    );
    second_cx.update(|window, cx| {
        window.click("locale-selector", cx);
        window.render_frame(cx);
        window.click("locale-choice-2", cx);
    });
    locale_frames(second_cx);
    assert_eq!(
        second.read_with(second_cx, |view, _| view.locale.resolved_locale()),
        SupportedLocale::ZhCn
    );
    cx.update_window(first_window, |_, window, cx| {
        assert_eq!(
            gpui_kit::base::TextSelection::selected_text(window, cx),
            first_selection
        );
        assert!(window.find("locale-choice-0").visible());
    })
    .unwrap();
    assert_eq!(
        first.read_with(cx, |view, _| view.locale.resolved_locale()),
        SupportedLocale::EnUs
    );
    let first_weak = first.downgrade();
    cx.update_window(first_window, |_, window, cx| {
        let point = window.find("locale-choice-2").bounds().center();
        window.dispatch_event(
            gpui_kit::MouseDownEvent {
                position: point,
                button: gpui_kit::MouseButton::Left,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.remove_window();
    })
    .unwrap();
    drop(first_root);
    drop(first);
    // Dropped entity owners are collected at App update/effect boundaries.
    // Root disposal in turn releases its plugin and application descendants.
    for _ in 0..4 {
        cx.update(|_| ());
        cx.run_until_parked();
    }
    assert!(first_guard.upgrade().is_none());
    assert!(first_menu.upgrade().is_none());
    assert!(first_weak.upgrade().is_none());
    assert!(second_guard.upgrade().is_some());
    drop(second_root);
    drop(second);
}
