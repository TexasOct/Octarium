use super::{AppView, TestAppContext, UiStateV3, WorkspaceDock, register_test_service};
use crate::domain::SessionId;
use crate::domain::session::message::{ContentBlock, MessageDelta, MessageRole, NormalizedMessage};
use crate::domain::workspace::{WorkspacePanelPayload, WorkspaceTabKey};
use crate::pi::protocol::{DecodedRecord, PiEvent};
use crate::pi::runtime::{RuntimeEvent, RuntimeEventKind, RuntimeSupervisor};
use crate::ui::sessions::controller::{OpeningJobs, SessionController};
use crate::ui::sessions::resource::RoutedEvent;
use crate::ui::test_support::{app::init_themed_app, pi::session_summary};
use crate::workspaces::dock::{
    PanelSnapshot, PanelSnapshotInfo, empty_dock_state, encode_panel_snapshot,
};
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, VisualTestContext, px};
use minipi_backend::app::{AppServices, StartupConfig};
use std::{cell::RefCell, rc::Rc, sync::Arc};

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    }
    cx.run_until_parked();
}

fn tabs(ids: &[SessionId], active_index: usize) -> PanelSnapshot {
    PanelSnapshot {
        panel_name: "TabPanel".into(),
        children: ids
            .iter()
            .map(|id| encode_panel_snapshot(&WorkspacePanelPayload::Session(id.clone())))
            .collect(),
        info: PanelSnapshotInfo::Tabs { active_index },
    }
}

fn assert_mounted(
    view: &Entity<AppView>,
    ids: &[SessionId],
    expected: &[bool],
    cx: &mut VisualTestContext,
) {
    settle(cx);
    view.read_with(cx, |view, cx| {
        for (id, expected) in ids.iter().zip(expected) {
            assert_eq!(
                view.session_resource(id)
                    .unwrap()
                    .read(cx)
                    .mounts_conversation(),
                *expected,
                "mount state of {} must follow its own dock group",
                id.0,
            );
        }
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let conversations: Vec<_> = gpui_kit::base::test_support::snapshots(window)
            .into_iter()
            .filter(|element| {
                element.path().last() == Some(&"session-conversation".into()) && element.visible()
            })
            .collect();
        assert_eq!(
            conversations.len(),
            expected.iter().filter(|active| **active).count()
        );
        for conversation in conversations {
            assert!(conversation.bounds().size.width > px(100.));
            assert!(conversation.bounds().size.height > px(100.));
        }
    });
}

#[gpui_kit::test]
fn split_streams_remain_mounted_through_selection_creation_and_live_updates(
    cx: &mut TestAppContext,
) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let session_root = directory.path().join("sessions");
    std::fs::create_dir(&session_root).unwrap();
    let services = AppServices::from_config(StartupConfig {
        metadata_path: directory.path().join("metadata.json"),
        session_root_override: Some(session_root.clone()),
    });
    services.metadata_store.save(&UiStateV3::default()).unwrap();
    let (view, cx) =
        cx.add_window_view(move |window, cx| AppView::test_with_services(window, cx, services));
    cx.update(|window, cx| {
        let view = view.clone();
        window.replace_root(cx, move |window, cx| Root::new(view, window, cx));
    });
    cx.simulate_resize(gpui_kit::size(px(1600.), px(1000.)));
    let ids = ["left", "right-top", "right-bottom", "hidden"].map(SessionId::new);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.workspace.restore_pending_sessions.clear();
        view.shell.shell_panels.session_visible = false;
        view.shell.shell_panels.workspace_visible = false;
        let service = crate::files::WorkspaceService::new(directory.path()).unwrap();
        register_test_service(&mut view.saved.metadata, &service);
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.session_root = Some(session_root.clone());
        view.session_ui.catalog = Default::default();
        view.session_ui.bound_panels.clear();
        view.session_ui.sessions = Some(Rc::new(RefCell::new(SessionController::with_opening_io(
            RuntimeSupervisor::new(directory.path().join("never-execute-pi")),
            session_root,
            Arc::new(|_| Err("controlled offline reader".into())),
            OpeningJobs::default(),
        ))));
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        let mut state = empty_dock_state();
        state.center.children = vec![
            tabs(&[ids[0].clone(), ids[3].clone()], 0),
            PanelSnapshot {
                panel_name: "StackPanel".into(),
                children: vec![tabs(&ids[1..2], 0), tabs(&ids[2..3], 0)],
                info: PanelSnapshotInfo::Stack {
                    sizes: vec![480., 480.],
                    axis: 1,
                },
            },
        ];
        state.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![780., 780.],
            axis: 0,
        };
        view.workspace
            .workspace_dock
            .as_mut()
            .unwrap()
            .load(state, window, cx)
            .unwrap();
        let workspace_id = view.saved.metadata.active_workspace.clone().unwrap();
        let controller = view.session_ui.sessions.clone().unwrap();
        // Fill saved slots through the production restoration path, including
        // a retained hidden tab, before testing explicit session selection.
        for id in &ids {
            let mut summary = session_summary(&id.0);
            summary.workspace_root = service.root().to_path_buf();
            view.saved
                .metadata
                .assign_session(&workspace_id, id.clone())
                .unwrap();
            view.session_ui.catalog.insert_new(summary.clone());
            controller.borrow_mut().open_retained(summary, window, cx);
            view.bind_session_panel(id, window, cx);
        }
        cx.notify();
    });
    assert_mounted(&view, &ids, &[true, true, true, false], cx);
    let panels = view.read_with(cx, |view, _| {
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        ids.each_ref()
            .map(|id| controller.panel(id).unwrap().clone())
    });
    let scrollers = panels
        .each_ref()
        .map(|panel| panel.read_with(cx, |panel, _| panel.scroller().entity_id()));

    for id in &ids[..3] {
        view.update_in(cx, |view, window, cx| {
            view.select_session(id.clone(), window, cx)
        });
        assert_mounted(&view, &ids, &[true, true, true, false], cx);
        view.read_with(cx, |view, _| {
            assert_eq!(
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .focused(),
                Some(id)
            );
        });
    }
    // Pointer tab selection uses the stock Dock handler. Click the title just
    // before its uniquely identified close button to stay inside that tab.
    for selected in [3, 0] {
        let target = cx.update(|window, _| {
            let close = window
                .find(("workspace-tab-close", panels[selected].entity_id()))
                .bounds();
            gpui_kit::point(close.left() - px(16.), close.center().y)
        });
        cx.simulate_click(target, Default::default());
        let expected = if selected == 3 {
            [false, true, true, true]
        } else {
            [true, true, true, false]
        };
        assert_mounted(&view, &ids, &expected, cx);
    }

    // Runtime events pass the production identity and generation guards. This
    // tests presentation without launching a Pi subprocess.
    let resources = ids
        .each_ref()
        .map(|id| view.read_with(cx, |view, _| view.session_resource(id).unwrap()));
    for (index, resource) in resources.iter().enumerate() {
        resource.update(cx, |resource, cx| {
            resource.attach_runtime(1).unwrap();
            for event in [
                PiEvent::AgentStart,
                PiEvent::MessageStart {
                    message: NormalizedMessage::new(
                        MessageRole::Assistant,
                        vec![],
                        serde_json::Value::Null,
                    ),
                },
                PiEvent::MessageUpdate {
                    delta: MessageDelta::Text {
                        index: 0,
                        delta: format!("stream {index}: first"),
                    },
                },
            ] {
                assert!(matches!(
                    resource.route_runtime_event(RuntimeEvent {
                        session_id: ids[index].clone(),
                        generation: 1,
                        kind: RuntimeEventKind::Record(DecodedRecord::Event(Box::new(event))),
                    }),
                    RoutedEvent::Applied
                ));
            }
            cx.notify();
        });
    }
    assert_mounted(&view, &ids, &[true, true, true, false], cx);
    let renders = resources.each_ref().map(|resource| {
        resource.read_with(cx, |resource, _| {
            resource.performance().active_renders.get()
        })
    });
    for (index, resource) in resources.iter().enumerate() {
        resource.update(cx, |resource, cx| {
            assert!(matches!(
                resource.route_runtime_event(RuntimeEvent {
                    session_id: ids[index].clone(),
                    generation: 1,
                    kind: RuntimeEventKind::Record(DecodedRecord::Event(Box::new(
                        PiEvent::MessageUpdate {
                            delta: MessageDelta::Text {
                                index: 0,
                                delta: " + next".into()
                            },
                        }
                    ))),
                }),
                RoutedEvent::Applied
            ));
            cx.notify();
        });
    }
    assert_mounted(&view, &ids, &[true, true, true, false], cx);
    for (index, resource) in resources.iter().enumerate() {
        resource.read_with(cx, |resource, _| {
            assert_eq!(
                resource
                    .conversation()
                    .streaming
                    .as_ref()
                    .unwrap()
                    .blocks
                    .get(&0),
                Some(&ContentBlock::Text(format!("stream {index}: first + next")))
            );
            if index < 3 {
                assert!(resource.performance().active_renders.get() > renders[index]);
            } else {
                assert_eq!(resource.performance().active_renders.get(), renders[index]);
            }
        });
    }

    view.update_in(cx, |view, window, cx| {
        view.select_session(ids[3].clone(), window, cx)
    });
    assert_mounted(&view, &ids, &[false, true, true, true], cx);
    view.update_in(cx, |view, window, cx| view.create_session(window, cx));
    let created = view.read_with(cx, |view, _| {
        view.session_ui.catalog.selected.clone().unwrap()
    });
    assert!(!ids.contains(&created));
    settle(cx);
    // A new tab replaces only its destination group's active tab. The two
    // other visible streams remain mounted regardless of the selected session.
    view.read_with(cx, |view, cx| {
        let active: Vec<_> = ids
            .iter()
            .filter(|id| {
                view.session_resource(id)
                    .unwrap()
                    .read(cx)
                    .mounts_conversation()
            })
            .collect();
        assert_eq!(active.len(), 2);
        assert!(
            view.session_resource(&created)
                .unwrap()
                .read(cx)
                .mounts_conversation()
        );
        assert!(
            !view
                .session_resource(&created)
                .unwrap()
                .read(cx)
                .has_runtime()
        );
        for (index, panel) in panels.iter().enumerate() {
            assert_eq!(panel.read(cx).scroller().entity_id(), scrollers[index]);
            assert_eq!(
                panel.entity_id(),
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .panel(&ids[index])
                    .unwrap()
                    .entity_id()
            );
        }
    });
    // Select the tab from a different split again after creating the new one.
    view.update_in(cx, |view, window, cx| {
        view.select_session(ids[1].clone(), window, cx)
    });
    settle(cx);
    view.read_with(cx, |view, cx| {
        assert!(
            view.session_resource(&created)
                .unwrap()
                .read(cx)
                .mounts_conversation()
        );
        assert!(
            view.session_resource(&ids[1])
                .unwrap()
                .read(cx)
                .mounts_conversation()
        );
        assert!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&WorkspaceTabKey::session(created))
        );
    });
}
