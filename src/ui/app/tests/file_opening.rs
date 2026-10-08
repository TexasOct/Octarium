use super::{
    AppView, FilesSurface, Root, SessionId, TestAppContext, UiMetadataStore, UiStateV3,
    WorkspaceDock, WorkspaceFileId, WorkspaceService, drain_until, init_themed_app,
    open_idle_session, register_test_service,
};
use crate::domain::TimelineItem;
use crate::domain::workspace::WorkspaceTabKey;
use crate::pi::protocol::{ContentBlock, MessageRole, NormalizedMessage};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, VisualTestContext, point, px};

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..5 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn setup(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<AppView>,
    Entity<FilesSurface>,
    SessionId,
    &mut VisualTestContext,
) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir(directory.path().join("src")).unwrap();
    std::fs::write(directory.path().join("src/go.mod"), "module example\n").unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let (view, cx) = cx.add_window_view(AppView::new);
    cx.update(|window, cx| {
        let view = view.clone();
        window.replace_root(cx, move |window, cx| Root::new(view, window, cx));
    });
    cx.simulate_resize(gpui_kit::size(px(1536.), px(1000.)));
    let surface = view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        register_test_service(&mut view.saved.metadata, &service);
        view.saved.persistence = Some(super::PersistenceCoordinator::new(UiMetadataStore::new(
            directory.path().join("ui-state.json"),
        )));
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        let surface =
            cx.new(|cx| FilesSurface::new(service.clone(), "workspace", [], window, cx).unwrap());
        view.install_files_surface(surface.clone(), window, cx);
        surface
    });
    let session = open_idle_session(&view, cx, service.root().to_path_buf(), "file-links");
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&session, window, cx)
    });
    draw(cx);
    (directory, view, surface, session, cx)
}

fn show(
    view: &Entity<AppView>,
    session: &SessionId,
    block: ContentBlock,
    cx: &mut VisualTestContext,
) {
    view.read_with(cx, |view, _| view.session_resource(session).unwrap())
        .update(cx, |resource, cx| {
            resource.conversation_mut().timeline =
                vec![TimelineItem::Message(NormalizedMessage::new(
                    MessageRole::Assistant,
                    vec![block],
                    serde_json::Value::Null,
                ))];
            cx.notify();
        });
    view.update_in(cx, |view, window, cx| {
        view.workspace.workspace_dock.as_ref().unwrap().select(
            &WorkspaceTabKey::session(session.clone()),
            window,
            cx,
        );
    });
    draw(cx);
}

fn click_link(cx: &mut VisualTestContext, stage: &str) {
    let position = cx.update(|window, _| {
        if stage == "mixed retained" {
            let bounds = window.find("html-literals-0").bounds();
            return bounds.origin + point(px(8.), px(12.));
        }
        let underline = window
            .painted_underlines()
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("{stage}: stream link must paint"));
        let scale = window.scale_factor();
        point(
            px(underline.bounds.center().x.0 / scale),
            px(underline.bounds.top().0 / scale - 6.),
        )
    });
    cx.simulate_click(position, gpui_kit::Modifiers::default());
    draw(cx);
}

fn saved_slot(view: &Entity<AppView>, session: &SessionId, cx: &mut VisualTestContext) {
    use crate::domain::workspace::WorkspacePanelPayload;
    use crate::workspaces::dock::{PanelSnapshot, PanelSnapshotInfo, encode_panel_snapshot};
    view.update_in(cx, |view, window, cx| {
        let dock = view.workspace.workspace_dock.as_mut().unwrap();
        let mut state = dock.dump(cx);
        state.center = PanelSnapshot {
            panel_name: "TabPanel".into(),
            children: vec![
                encode_panel_snapshot(&WorkspacePanelPayload::Session(session.clone())),
                encode_panel_snapshot(&WorkspacePanelPayload::File(
                    WorkspaceFileId::new("src/go.mod").unwrap(),
                )),
            ],
            info: PanelSnapshotInfo::Tabs { active_index: 0 },
        };
        dock.load(state, window, cx).unwrap();
        assert!(dock.has_saved_slot(&WorkspaceTabKey::file(
            WorkspaceFileId::new("src/go.mod").unwrap()
        )));
    });
    draw(cx);
}

#[gpui_kit::test]
fn stream_file_opening_explicit_saved_slot_selects_and_focuses_editor(cx: &mut TestAppContext) {
    let (_directory, view, surface, session, cx) = setup(cx);
    saved_slot(&view, &session, cx);
    show(
        &view,
        &session,
        ContentBlock::Text("[go.mod](src/go.mod:1)".into()),
        cx,
    );
    click_link(cx, "saved slot");
    cx.update(|window, cx| window.click("markdown-open-file", cx));
    let file = WorkspaceFileId::new("src/go.mod").unwrap();
    drain_until(&view, cx, |_, cx| {
        surface.read_with(cx, |surface, _| surface.panel(&file).is_some())
    });
    draw(cx);
    assert_eq!(
        view.read_with(cx, |view, cx| view
            .workspace
            .workspace_dock
            .as_ref()
            .unwrap()
            .dump(cx)
            .center
            .children[0]
            .info
            .clone()),
        crate::workspaces::dock::PanelSnapshotInfo::Tabs { active_index: 1 }
    );
    cx.update(|window, _| {
        window.find("file-panel-body");
    });
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("saved-slot draft");
    cx.simulate_keystrokes("cmd-a cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text()),
        Some("saved-slot draft".into())
    );
}

#[gpui_kit::test]
fn stream_file_opening_background_restore_preserves_saved_active_tab(cx: &mut TestAppContext) {
    let (_directory, view, surface, session, cx) = setup(cx);
    saved_slot(&view, &session, cx);
    let file = WorkspaceFileId::new("src/go.mod").unwrap();
    surface.update_in(cx, |surface, window, cx| {
        assert!(surface.restore_file(&file, window, cx));
    });
    drain_until(&view, cx, |_, cx| {
        surface.read_with(cx, |surface, _| surface.panel(&file).is_some())
    });
    draw(cx);
    assert_eq!(
        view.read_with(cx, |view, cx| view
            .workspace
            .workspace_dock
            .as_ref()
            .unwrap()
            .dump(cx)
            .center
            .children[0]
            .info
            .clone()),
        crate::workspaces::dock::PanelSnapshotInfo::Tabs { active_index: 0 }
    );
    cx.update(|window, _| {
        assert!(window.try_find("file-panel-body").is_none());
    });
}

#[gpui_kit::test]
fn stream_file_opening_dialog_routes_absolute_locations_and_retains_dirty_buffer(
    cx: &mut TestAppContext,
) {
    let (_directory, view, surface, session, cx) = setup(cx);
    let target = view.read_with(cx, |view, _| {
        format!(
            "{}/src/go.mod:1:2",
            view.workspace.workspace_root.as_ref().unwrap().display()
        )
    });
    show(
        &view,
        &session,
        ContentBlock::Text(format!("[go.mod]({target})")),
        cx,
    );
    click_link(cx, "absolute");
    cx.update(|window, cx| {
        assert_eq!(
            window.find("markdown-link-target").label(),
            Some(target.as_str())
        );
        window.click("markdown-copy-target", cx);
    });
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text()),
        Some(target.clone())
    );
    cx.update(|window, cx| window.click("markdown-open-file", cx));
    let file = WorkspaceFileId::new("src/go.mod").unwrap();
    drain_until(&view, cx, |_, cx| {
        surface.read_with(cx, |surface, _| surface.panel(&file).is_some())
    });
    draw(cx);
    let panel = surface.read_with(cx, |surface, _| surface.panel(&file).unwrap());
    let editor = panel.read_with(cx, |panel, cx| panel.locale_editor_probe(cx).0);
    assert!(view.read_with(cx, |view, _| {
        view.workspace
            .workspace_dock
            .as_ref()
            .unwrap()
            .is_registered(&WorkspaceTabKey::file(file.clone()))
    }));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("unsaved 中文\n");
    draw(cx);
    show(
        &view,
        &session,
        ContentBlock::Text("[relative][r] <b>raw</b>\n\n[r]: src/go.mod:1".into()),
        cx,
    );
    click_link(cx, "mixed retained");
    cx.update(|window, cx| window.click("markdown-open-file", cx));
    drain_until(&view, cx, |_, cx| {
        surface.read_with(cx, |surface, _| surface.active_file() == Some(&file))
    });
    draw(cx);
    let reopened = surface.read_with(cx, |surface, _| surface.panel(&file).unwrap());
    assert_eq!(reopened.entity_id(), panel.entity_id());
    assert_eq!(
        reopened.read_with(cx, |panel, cx| panel.locale_editor_probe(cx).0),
        editor
    );
    cx.simulate_keystrokes("cmd-a cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text()),
        Some("unsaved 中文\n".into())
    );
}

#[gpui_kit::test]
fn stream_file_opening_read_edit_write_controls_do_not_toggle_disclosure(cx: &mut TestAppContext) {
    let (_directory, view, surface, session, cx) = setup(cx);
    let file = WorkspaceFileId::new("src/go.mod").unwrap();
    let mut retained = None;
    for name in ["read", "edit", "write"] {
        show(
            &view,
            &session,
            ContentBlock::ToolCall {
                id: format!("call-{name}"),
                name: name.into(),
                arguments: serde_json::json!({"path":"src/go.mod:1"}),
                argument_buffer: String::new(),
            },
            cx,
        );
        let key = cx.update(|window, _| window.find("session-row-0").label().unwrap().to_owned());
        cx.update(|window, cx| window.click("stream-open-file", cx));
        drain_until(&view, cx, |_, cx| {
            surface.read_with(cx, |surface, _| surface.panel(&file).is_some())
        });
        draw(cx);
        let identity =
            surface.read_with(cx, |surface, _| surface.panel(&file).unwrap().entity_id());
        if let Some(retained) = retained {
            assert_eq!(identity, retained);
        }
        retained = Some(identity);
        assert!(!view.read_with(cx, |view, cx| {
            view.session_resource(&session)
                .unwrap()
                .read(cx)
                .is_expanded(&key)
        }));
    }
}

#[gpui_kit::test]
fn stream_file_opening_stale_workspace_dialog_cannot_open_in_replacement(cx: &mut TestAppContext) {
    let (_directory, view, _surface, session, cx) = setup(cx);
    show(
        &view,
        &session,
        ContentBlock::Text("[go.mod](src/go.mod:1)".into()),
        cx,
    );
    click_link(cx, "stale");
    let target = super::begin_test_workspace_switch(&view, cx);
    drain_until(&view, cx, |view, _| {
        view.saved.metadata.active_workspace.as_ref() == Some(&target)
    });
    draw(cx);
    cx.update(|window, cx| window.click("markdown-open-file", cx));
    draw(cx);
    assert!(view.read_with(cx, |view, cx| {
        view.file_ui
            .files_surface
            .as_ref()
            .unwrap()
            .read(cx)
            .active_file()
            .is_none()
    }));
    cx.update(|window, cx| window.click("markdown-copy-target", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text()),
        Some("src/go.mod:1".into())
    );
}

#[gpui_kit::test]
fn stream_file_opening_rejected_path_keeps_exact_copy_and_localized_failure(
    cx: &mut TestAppContext,
) {
    let (_directory, view, surface, session, cx) = setup(cx);
    let target = "/outside-workspace/go.mod:1";
    show(
        &view,
        &session,
        ContentBlock::Text(format!("[outside]({target})")),
        cx,
    );
    click_link(cx, "outside");
    cx.update(|window, cx| window.click("markdown-open-file", cx));
    draw(cx);
    assert!(view.read_with(cx, |view, _| {
        view.shell
            .banner
            .as_ref()
            .is_some_and(|banner| banner.contains(target))
    }));
    assert!(surface.read_with(cx, |surface, _| surface.active_file().is_none()));
    cx.update(|window, cx| window.click("markdown-copy-target", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text()),
        Some(target.into())
    );
}

#[gpui_kit::test]
fn stream_file_opening_closed_owner_dialog_cannot_mount_file(cx: &mut TestAppContext) {
    let (_directory, view, surface, session, cx) = setup(cx);
    show(
        &view,
        &session,
        ContentBlock::Text("[go.mod](src/go.mod:1)".into()),
        cx,
    );
    click_link(cx, "closed");
    view.update(cx, |view, cx| view.request_session_close(&session, cx));
    draw(cx);
    cx.update(|window, cx| window.click("markdown-open-file", cx));
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| surface.active_file().is_none()));
    cx.update(|window, cx| window.click("markdown-copy-target", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text()),
        Some("src/go.mod:1".into())
    );
}
