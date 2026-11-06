use super::*;

#[gpui_kit::test]
fn selected_material_uses_closed_catalog_and_admission_error_is_inert(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let spy = Arc::new(Mutex::new(Spy::default()));
    let key = WorkspaceKey {
        backend: BackendId::parse("root-controlled").unwrap(),
        workspace: octarium_domain::workspace::WorkspaceId::parse("selected").unwrap(),
    };
    let resources = Resources {
        restored: None,
        binding: Binding { key: key.clone() },
        spy: spy.clone(),
        preferences: StartupPreferences {
            preferences: Preferences {
                appearance: Default::default(),
                theme_preset: Default::default(),
                locale_override: Some("zh-CN".into()),
            },
            fonts: Default::default(),
            syntax: Default::default(),
            diagnostic: None,
            metadata_changed: false,
        },
        workspaces: StartupWorkspaces {
            projects: vec![],
            workspaces: vec![],
            navigation: Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: Some(key.workspace.clone()),
            },
        },
    };
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let pane = cx.new(|_| ButtonPane(None));
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            ShellView::new(
                octarium_ui_shell::ShellSlots {
                    navigator: pane.clone().into(),
                    center: pane.into(),
                    workspace: None,
                },
                octarium_ui_shell::ShellLabels {
                    sessions: "Sessions".into(),
                    files: "Files".into(),
                    settings: "Settings".into(),
                    dismiss: "Dismiss".into(),
                    new_session: "New session".into(),
                    subagents: "Subagents".into(),
                },
                cx,
            )
        });
        let root = cx.new(|cx| {
            AppView::<Resources, TerminalFixture>::new(
                shell,
                settings,
                || octarium_domain::settings::locale::SupportedLocale::EnUs,
                window,
                cx,
            )
        });
        root.update(cx, |root, cx| {
            root.begin_startup(1, Startup(resources), window, cx)
        });
        *slot.borrow_mut() = Some(root.clone());
        gpui_kit::component::Root::new(root, window, cx)
    });
    let root = slot.borrow().as_ref().unwrap().clone();
    cx.run_until_parked();
    root.read_with(cx, |root, _| {
        assert!(
            root.catalog
                .sessions
                .contains_key(&octarium_domain::SessionId::new("closed"))
        );
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .resource(&octarium_domain::SessionId::new("closed"))
                .is_none()
        );
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1000.)));
    root.update_in(cx, |root, window, cx| {
        root.apply_locale(
            octarium_domain::settings::locale::SupportedLocale::ZhCn,
            window,
            cx,
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("fixture-new-session", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        spy.lock().unwrap().inputs,
        vec![(key, vec![octarium_domain::SessionId::new("closed")])]
    );
    let before = root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let id = octarium_domain::SessionId::new("created");
        assert!(features.sessions.read().resource(&id).is_some());
        assert!(features.sessions.read().panel(&id).is_some());
        let panel = features.sessions.read().panel(&id).unwrap().clone();
        assert_eq!(
            gpui_kit::component::dock::Panel::tab_name(panel.read(cx), cx)
                .unwrap()
                .as_ref(),
            "新会话",
            "new panels inherit the already selected locale"
        );
        let navigator = features
            .navigator
            .clone()
            .downcast::<ButtonPane>()
            .ok()
            .unwrap();
        let area = navigator.read(cx).0.as_ref().unwrap().2.clone();
        let captured_group = navigator.read(cx).0.as_ref().unwrap().1;
        assert_eq!(
            area.read(cx)
                .layout(gpui_kit::component::dock::DockPlacement::Center)
                .unwrap()
                .find_panel_node(panel.entity_id().into()),
            Some(captured_group),
            "panel must occupy original captured tab group after asynchronous admission"
        );
        let mounted = area.read(cx).panel(panel.entity_id().into()).unwrap();
        assert_eq!(
            mounted.view().entity_id(),
            panel.entity_id(),
            "Dock adopts the exact retained SessionPanel"
        );
        assert_eq!(root.catalog.selected, Some(id));
        (
            root.catalog.sessions.clone(),
            root.catalog.active_order.clone(),
            root.catalog.selected.clone(),
            features.sessions.read().open_ids(),
            format!("{:?}", features.dock.capture(cx)),
        )
    });
    spy.lock().unwrap().fail = true;
    root.update(cx, |root, cx| {
        root.set_closing(true, cx);
        root.set_closing(false, cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("fixture-new-session", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        spy.lock().unwrap().inputs.len(),
        2,
        "cancel resumes same Material callback"
    );
    let after = root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        (
            root.catalog.sessions.clone(),
            root.catalog.active_order.clone(),
            root.catalog.selected.clone(),
            features.sessions.read().open_ids(),
            format!("{:?}", features.dock.capture(cx)),
        )
    });
    assert_eq!(
        before, after,
        "registration error leaves catalog, open resources and Dock unchanged"
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("shell-toasts").is_some(),
            "original admission error reaches actual Shell feedback"
        );
    });
    let edited_id = octarium_domain::SessionId::new("created");
    let late_id = octarium_domain::SessionId::new("late");
    let original = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        features
            .sessions
            .set_draft(
                &edited_id,
                octarium_domain::session::DraftMode::Prompt,
                "user edit".into(),
                cx,
            )
            .unwrap();
        let identity = features
            .sessions
            .read()
            .resource(&edited_id)
            .unwrap()
            .entity_id();
        use gpui_kit::Focusable as _;
        let focus = features
            .sessions
            .panel(&edited_id)
            .unwrap()
            .read(cx)
            .focus_handle(cx);
        window.focus(&focus, cx);
        let mut saved = features.dock.capture(cx);
        let leaf = octarium_ui_framework::encode_panel_state(
            &octarium_domain::workspace::WorkspacePanelPayload::Session(late_id.clone()),
        );
        fn append(
            state: &mut gpui_kit::component::dock::PanelState,
            leaf: gpui_kit::component::dock::PanelState,
        ) -> bool {
            if matches!(
                state.info,
                gpui_kit::component::dock::PanelInfo::Tabs { .. }
            ) {
                state.children.push(leaf);
                return true;
            }
            for child in &mut state.children {
                if append(child, leaf.clone()) {
                    return true;
                }
            }
            false
        }
        assert!(append(&mut saved.center, leaf));
        let current_without_removed = saved.clone();
        let removed_id = octarium_domain::SessionId::new("removed");
        assert!(append(
            &mut saved.center,
            octarium_ui_framework::encode_panel_state(
                &octarium_domain::workspace::WorkspacePanelPayload::Session(removed_id.clone())
            )
        ));
        let report = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert!(contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(removed_id.clone()),
            cx
        ));
        let report = features
            .dock
            .restore(&current_without_removed, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert!(!contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(removed_id),
            cx
        ));
        assert!(contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(late_id.clone()),
            cx
        ));
        let placement = format!("{:?}", features.dock.capture(cx));
        root.set_closing(true, cx);
        (identity, focus, placement)
    });
    let seed = |id: &str, prompt: &str| SessionCapture {
        id: octarium_domain::SessionId::new(id),
        summary: summary(id),
        prompt: prompt.into(),
        displayed: None,
    };
    spy.lock().unwrap().readback = Some(DiscoveryReadback {
        catalog: DiscoveredCatalog {
            owned: vec![summary("late"), summary("removed")],
            unowned: vec![],
        },
        eligible: vec![
            seed("late", "restored draft"),
            seed("late", "duplicate must not overwrite"),
            seed("created", "must not overwrite"),
            seed("removed", "removed draft"),
        ],
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(4));
    cx.run_until_parked();
    root.read_with(cx, |root, _| {
        assert!(!root.pending_eligible.is_empty());
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .resource(&late_id)
                .is_none()
        );
    });
    let held_sessions = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let read_lease = held_sessions.read();
    root.update(cx, |root, cx| root.set_closing(false, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    root.read_with(cx, |root, _| {
        assert!(
            !root.pending_eligible.is_empty(),
            "Busy preserves the sole eligible result"
        )
    });
    drop(read_lease);
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let read = features.sessions.read();
        assert_eq!(
            read.resource(&late_id)
                .unwrap()
                .read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "restored draft"
        );
        assert!(
            read.resource(&octarium_domain::SessionId::new("removed"))
                .is_none(),
            "removed saved slot is never reopened"
        );
        let edited = read.resource(&edited_id).unwrap();
        assert_eq!(edited.entity_id(), original.0);
        assert_eq!(
            edited.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "user edit"
        );
        assert_eq!(
            read.focused(),
            Some(&edited_id),
            "late retained-open does not select"
        );
        assert_eq!(root.catalog.selected, Some(edited_id.clone()));
        assert!(root.pending_eligible.is_empty());
        assert_eq!(
            format!("{:?}", features.dock.capture(cx)),
            original.2,
            "late fill preserves current placement, active tab and order"
        );
        let panel = features.sessions.panel(&late_id).unwrap();
        let navigator = features
            .navigator
            .clone()
            .downcast::<ButtonPane>()
            .ok()
            .unwrap();
        let area = navigator.read(cx).0.as_ref().unwrap().2.clone();
        assert_eq!(
            area.read(cx)
                .panel(panel.entity_id().into())
                .unwrap()
                .view()
                .entity_id(),
            panel.entity_id()
        );
    });
    cx.update(|window, _| {
        assert!(
            original.1.is_focused(window),
            "late placeholder fill preserves actual editor focus"
        )
    });
    let navigator = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .navigator
            .clone()
            .downcast::<ButtonPane>()
            .ok()
            .unwrap()
    });
    cx.update(|window, cx| {
        let (callback, _, area) = navigator.read(cx).0.as_ref().unwrap().clone();
        let target = current_target(&area, cx);
        (callback.0)(
            crate::client::MaterialIntent::NewTerminal { target },
            window,
            cx,
        );
    });
    assert_eq!(
        spy.lock().unwrap().terminal_calls,
        1,
        "Root forwards its actual resource to terminal admission"
    );
    let runtime = Arc::new(TerminalFixture {
        writes: Default::default(),
        term: Mutex::new(alacritty_terminal::Term::new(
            alacritty_terminal::term::Config::default(),
            &octarium_ui_terminal::runtime::TerminalSize::default(),
            super::super::startup_controls::Events,
        )),
        requests: Default::default(),
        starts: Default::default(),
        exited: Default::default(),
        reaped: Default::default(),
        restore_requests: Default::default(),
        agent: Default::default(),
        agent_revision: Default::default(),
    });
    spy.lock().unwrap().terminal = Some(runtime.clone());
    cx.update(|window, cx| {
        let (callback, _, area) = navigator.read(cx).0.as_ref().unwrap().clone();
        let target = current_target(&area, cx);
        (callback.0)(
            crate::client::MaterialIntent::NewTerminal { target },
            window,
            cx,
        );
    });
    // Lose the adopted UI continuation before its admitted background job runs.
    root.update(cx, |root, _| {
        root.startup = None;
        root.selected = None;
        root.terminals = Default::default();
    });
    assert_eq!(spy.lock().unwrap().retired, 0);
    cx.run_until_parked();
    assert_eq!(runtime.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        runtime.requests.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    assert_eq!(
        spy.lock().unwrap().retired,
        0,
        "failed physical cleanup retains original resource owner"
    );
    runtime
        .reaped
        .store(true, std::sync::atomic::Ordering::SeqCst);
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(4));
    cx.run_until_parked();
    assert_eq!(
        spy.lock().unwrap().retired,
        1,
        "owner retires only after physical completion"
    );
}

#[gpui_kit::test]
fn visible_stream_stays_mounted_through_input_delivery_and_resync(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = octarium_domain::SessionId::new("anchor");
    let (panel, resource) = root.read_with(cx, |root, _| {
        let sessions = &root.selected.as_ref().unwrap().sessions;
        (
            sessions.panel(&id).unwrap(),
            sessions.read().resource(&id).unwrap(),
        )
    });
    let assert_mounted = |cx: &mut gpui_kit::VisualTestContext| {
        cx.run_until_parked();
        poll_app(&root, cx);
        assert!(panel.read_with(cx, |p, _| p.is_active()));
        resource.read_with(cx, |r, _| assert!(r.mounts_conversation()));
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("session-conversation").visible());
        });
    };
    assert_mounted(cx);
    cx.update(|window, cx| panel.read(cx).composer_focus_handle(cx).focus(window, cx));
    cx.simulate_input("keep streaming after input");
    assert_mounted(cx);
    cx.simulate_keystrokes("enter");
    let request = backend.next();
    let Command::PromptWithImages { session, text, .. } = &request.payload else {
        panic!("expected composer prompt, got {:?}", request.payload);
    };
    assert_eq!(session.session, id);
    assert_eq!(text, "keep streaming after input\n");
    assert_mounted(cx);
    let receipt = octarium_api::commands::DeliveryReceipt {
        lease: octarium_api::identity::RuntimeLease {
            service: backend.service.clone(),
            session: session.clone(),
            generation: 1,
        },
        request: request.completion.id().clone(),
        prompt_version: None,
    };
    request
        .completion
        .complete(Ok(CommandResult::Delivered(receipt)))
        .unwrap();
    assert_mounted(cx);
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    Arc::make_mut(&mut snapshot.sessions[0]).runtime = octarium_domain::RuntimeState::Running;
    Arc::make_mut(&mut snapshot.sessions[0]).generation = Some(1);
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
    assert_mounted(cx);
    resource.read_with(cx, |r, _| {
        assert_eq!(r.runtime_generation(), Some(1));
        assert_eq!(
            r.summary().runtime_state,
            octarium_domain::RuntimeState::Running
        );
    });
}

#[gpui_kit::test]
fn opening_split_stream_preserves_running_peer_and_live_updates(cx: &mut TestAppContext) {
    use gpui_kit::component::dock::{DockArea, DockPlacement, InsertTarget};
    use octarium_domain::session::{
        conversation::TimelineItem,
        message::{ContentBlock, MessageRole, NormalizedMessage},
    };

    let backend = ClosingBackend::new(true);
    let a = octarium_domain::SessionId::new("anchor");
    let b = octarium_domain::SessionId::new("B");
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let mut second = snapshot.sessions[0].clone();
    Arc::make_mut(&mut second).key.session = b.clone();
    Arc::make_mut(&mut second).summary = summary("B");
    Arc::make_mut(&mut second).runtime = octarium_domain::RuntimeState::Idle;
    snapshot.sessions.push(second);
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let right = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.sessions
            .open_retained(summary("B"), None, window, cx)
            .unwrap();
        f.open_session(&b, None, window, cx).unwrap();
        let area = f.dock.mount().downcast::<DockArea>().ok().unwrap();
        let panel_id = |id| {
            let key = octarium_ui_sessions::session_key(f.dock.registry().scope(), id).unwrap();
            f.dock.registry().get(&key).unwrap().panel_id(cx)
        };
        let aid = panel_id(&a);
        let bid = panel_id(&b);
        let left = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(aid)
            .unwrap();
        area.update(cx, |area, cx| {
            area.move_panel(
                bid,
                InsertTarget::Split {
                    node: left,
                    placement: gpui_kit::base::Placement::Right,
                    size: None,
                },
                window,
                cx,
            );
        });
        let tree = area.read(cx).layout(DockPlacement::Center).unwrap();
        let right = tree.find_panel_node(bid).unwrap();
        assert_ne!(tree.find_panel_node(aid).unwrap(), right);
        right
    });
    cx.run_until_parked();
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_session(&a, None, window, cx)
            .unwrap();
    });
    cx.run_until_parked();
    poll_app(&root, cx);
    let panels = root.read_with(cx, |root, _| {
        let sessions = &root.selected.as_ref().unwrap().sessions;
        [a.clone(), b.clone()].map(|id| {
            let panel = sessions.panel(&id).unwrap();
            let resource = sessions.read().resource(&id).unwrap();
            (id, panel, resource)
        })
    });
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_session(&b, Some(right), window, cx)
            .unwrap();
    });
    cx.run_until_parked();
    poll_app(&root, cx);
    for (id, panel, resource) in &panels {
        assert!(panel.read_with(cx, |panel, _| panel.is_active()));
        resource.read_with(cx, |r, _| {
            assert!(r.is_active(), "visible stream {id:?} must stay active");
            assert!(r.mounts_conversation());
        });
        backend
            .hub
            .publish(|state| {
                let session = state
                    .sessions
                    .iter_mut()
                    .find(|s| s.key.session == *id)
                    .unwrap();
                Arc::make_mut(session)
                    .conversation
                    .timeline
                    .push(TimelineItem::Message(NormalizedMessage::new(
                        MessageRole::Assistant,
                        vec![ContentBlock::Text("live update".into())],
                        Default::default(),
                    )));
                octarium_api::events::BackendEvent::SessionChanged(session.clone())
            })
            .unwrap();
    }
    poll_app(&root, cx);
    for (id, panel, resource) in &panels {
        resource.read_with(cx, |r, _| {
            assert!(r.mounts_conversation());
            assert!(r.conversation().unwrap().timeline.iter().any(|item| {
                matches!(item, TimelineItem::Message(message) if message.plain_text() == "live update")
            }));
            if *id == a {
                assert_eq!(r.summary().runtime_state, octarium_domain::RuntimeState::Running);
            }
        });
        root.read_with(cx, |root, _| {
            let sessions = &root.selected.as_ref().unwrap().sessions;
            assert_eq!(sessions.panel(id).unwrap().entity_id(), panel.entity_id());
            assert_eq!(sessions.read().focused(), Some(&b));
        });
    }
}
