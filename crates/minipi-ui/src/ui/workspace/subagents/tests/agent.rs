use super::*;
use minipi_domain::session::subagents::observation::{ObservationEvent, ObservationIdentity};

fn identity(id: &SessionId, run: &str) -> ObservationIdentity {
    ObservationIdentity {
        owner_session_uuid: id.0.clone(),
        provider_id: "pi-subagents".into(),
        run_id: run.into(),
        node_id: "child:0".into(),
    }
}
fn observe(view: &Entity<AppView>, id: &SessionId, cx: &mut VisualTestContext) {
    let snapshot=serde_json::from_value(json!({"kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":id.0,"epoch":"history","revision":1,
        "coverage":{"complete":false,"modes":[],"limitations":[]},"roots":[
            {"identity":identity(id,"one"),"kind":"agent","label":"same worker","state":"complete","freshness":"last-known","children":[]},
            {"identity":identity(id,"two"),"kind":"agent","label":"same worker","state":"complete","freshness":"last-known","children":[]}],
        "activeExecutions":0,"omitted":{"roots":0,"nodes":0,"history":0}})).unwrap();
    view.update(cx, |view, cx| {
        view.session_resource(id)
            .unwrap()
            .update(cx, |resource, cx| {
                resource
                    .conversation_mut()
                    .apply(PiEvent::Subagents(SubagentEvent::Observation(
                        ObservationEvent::Snapshot(Some(Box::new(snapshot))),
                    )));
                cx.notify();
            })
    });
}

#[gpui_kit::test]
fn agent_tabs_reuse_exact_execution_keep_independent_drafts_and_close_only_view(
    cx: &mut TestAppContext,
) {
    let (view, _dir, id, cx) = setup(cx);
    observe(&view, &id, cx);
    let one = WorkspaceTabKey::agent(id.clone(), identity(&id, "one"));
    let two = WorkspaceTabKey::agent(id.clone(), identity(&id, "two"));
    view.update_in(cx, |view, window, cx| {
        for run in ["one", "two"] {
            view.open_agent_panel(
                &id,
                identity(&id, run),
                "same worker".into(),
                true,
                window,
                cx,
            );
        }
    });
    draw(cx);
    let (first, second) = view.read_with(cx, |view, _| {
        (
            view.subagent_ui.agent_surfaces[&one].clone(),
            view.subagent_ui.agent_surfaces[&two].clone(),
        )
    });
    assert_ne!(first.entity_id(), second.entity_id());
    let draft = first.read_with(cx, |surface, _| surface.agent_draft());
    draft.update_in(cx, |draft, window, cx| {
        draft.set_value("first independent draft", window, cx)
    });
    view.update_in(cx, |view, window, cx| {
        view.close_agent_panel(&one, window, cx);
        assert!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&two)
        );
        view.open_agent_panel(
            &id,
            identity(&id, "one"),
            "same worker".into(),
            true,
            window,
            cx,
        );
    });
    draw(cx);
    view.read_with(cx, |view, cx| {
        assert_eq!(
            view.subagent_ui.agent_surfaces[&one].entity_id(),
            first.entity_id()
        );
        assert_eq!(draft.read(cx).value().as_str(), "first independent draft");
        assert!(second.read(cx).agent_draft().read(cx).value().is_empty());
        assert_eq!(
            view.session_resource(&id).unwrap().read(cx).drafts().prompt,
            "unsent draft"
        );
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&WorkspaceTabKey::session(id.clone()))
        );
        let dump = view.workspace.workspace_dock.as_ref().unwrap().dump(cx);
        assert!(
            serde_json::to_string(&dump)
                .unwrap()
                .contains("MiniPiAgentPanel")
        );
    });
}

#[gpui_kit::test]
fn restored_agent_only_slot_binds_its_owner_without_stream_or_runtime_start(
    cx: &mut TestAppContext,
) {
    let (view, _dir, id, cx) = setup(cx);
    observe(&view, &id, cx);
    let key = WorkspaceTabKey::agent(id.clone(), identity(&id, "one"));
    view.update_in(cx, |view, window, cx| {
        let mut saved = view.workspace.workspace_dock.as_ref().unwrap().dump(cx);
        saved.center = crate::workspaces::dock::PanelSnapshot {
            panel_name: "TabPanel".into(),
            children: vec![crate::workspaces::dock::encode_panel_snapshot(
                &crate::domain::workspace::WorkspacePanelPayload::Agent {
                    session_id: id.clone(),
                    identity: identity(&id, "one"),
                },
            )],
            info: crate::workspaces::dock::PanelSnapshotInfo::Tabs { active_index: 0 },
        };
        view.workspace
            .workspace_dock
            .as_mut()
            .unwrap()
            .load(saved, window, cx)
            .unwrap();
        view.bind_restored_session_panel(&id, window, cx);
    });
    draw(cx);
    view.read_with(cx, |view, cx| {
        let dock = view.workspace.workspace_dock.as_ref().unwrap();
        assert!(dock.is_registered(&key));
        assert!(!dock.has_saved_slot(&key));
        assert!(!dock.is_registered(&WorkspaceTabKey::session(id.clone())));
        assert_eq!(
            view.session_resource(&id)
                .unwrap()
                .read(cx)
                .runtime_generation(),
            None
        );
        assert_eq!(
            view.session_resource(&id).unwrap().read(cx).drafts().prompt,
            "unsent draft"
        );
    });
}

#[gpui_kit::test]
fn empty_conversation_opens_workspace_selector_and_explicit_scope_survives_main_selection(
    cx: &mut TestAppContext,
) {
    let (view, _dir, id, cx) = setup_docked(cx);
    view.update_in(cx, |view, window, cx| {
        view.session_resource(&id)
            .unwrap()
            .update(cx, |resource, cx| {
                resource
                    .conversation_mut()
                    .apply(PiEvent::Subagents(SubagentEvent::Snapshot(None)));
                cx.notify();
            });
        view.reconcile_subagents(window, cx);
        assert!(view.selected_subagents(cx).is_some());
        view.place_subagents(id.clone(), SubagentPlacement::Dock, window, cx);
    });
    draw(cx);
    let browser = view.read_with(cx, |view, _| {
        view.subagent_ui.browsers.values().next().unwrap().clone()
    });
    cx.update(|window, cx| {
        window.click("sa-conversation-selector", cx);
        window.press("up", cx);
        window.press("enter", cx);
    });
    draw(cx);
    assert_eq!(
        browser.read_with(cx, |browser, _| browser.test_scope()),
        None
    );
    view.update_in(cx, |view, window, cx| {
        view.session_ui.catalog.selected = None;
        view.reconcile_subagents(window, cx);
    });
    draw(cx);
    view.read_with(cx, |view, cx| {
        assert_eq!(
            view.subagent_ui
                .browsers
                .values()
                .next()
                .unwrap()
                .entity_id(),
            browser.entity_id()
        );
        assert_eq!(browser.read(cx).test_scope(), None);
        let choices = browser.read(cx).test_choices();
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].0, None);
        assert_eq!(choices[1].0, Some(id));
    });
}

#[gpui_kit::test]
fn workspace_aggregate_excludes_foreign_sessions_and_agent_open_refuses_foreign_owner(
    cx: &mut TestAppContext,
) {
    let (view, _dir, id, cx) = setup_docked(cx);
    let second = SessionId::new("same-name-second-owner");
    let foreign = SessionId::new("foreign-unassigned-owner");
    view.update_in(cx, |view, window, cx| {
        let workspace = view.saved.metadata.active_workspace.clone().unwrap();
        view.saved
            .metadata
            .assign_session(&workspace, second.clone())
            .unwrap();
        let controller = view.session_ui.sessions.as_ref().unwrap();
        for owner in [&second, &foreign] {
            controller.borrow_mut().open_retained(
                crate::ui::test_support::pi::session_summary(&owner.0),
                window,
                cx,
            );
        }
        view.bind_session_panel(&second, window, cx);
        view.bind_session_panel(&foreign, window, cx);
        view.reconcile_subagents(window, cx);
        view.place_subagents(id.clone(), SubagentPlacement::Dock, window, cx);
    });
    draw(cx);
    observe(&view, &id, cx);
    observe(&view, &second, cx);
    let browser = view.read_with(cx, |view, _| {
        view.subagent_ui.browsers.values().next().unwrap().clone()
    });
    assert_eq!(
        browser.read_with(cx, |browser, _| browser
            .test_choices()
            .into_iter()
            .filter_map(|(id, _)| id)
            .collect::<Vec<_>>()),
        vec![id.clone(), second.clone()]
    );
    view.update_in(cx, |view, window, cx| {
        view.open_agent_panel(
            &id,
            identity(&second, "one"),
            "same worker".into(),
            true,
            window,
            cx,
        );
        view.open_agent_panel(
            &foreign,
            identity(&foreign, "one"),
            "same worker".into(),
            true,
            window,
            cx,
        );
        assert!(view.subagent_ui.agent_surfaces.is_empty());
        for owner in [&id, &second] {
            view.open_agent_panel(
                owner,
                identity(owner, "one"),
                "same worker".into(),
                true,
                window,
                cx,
            );
        }
    });
    draw(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.subagent_ui.agent_surfaces.len(), 2);
        assert!(
            view.subagent_ui
                .agent_surfaces
                .contains_key(&WorkspaceTabKey::agent(id.clone(), identity(&id, "one")))
        );
        assert!(
            view.subagent_ui
                .agent_surfaces
                .contains_key(&WorkspaceTabKey::agent(
                    second.clone(),
                    identity(&second, "one")
                ))
        );
    });
}

#[gpui_kit::test]
fn selector_tracks_only_main_dock_tabs_and_all_scope_skips_undocked_history(
    cx: &mut TestAppContext,
) {
    let (view, _dir, id, cx) = setup_docked(cx);
    let retained = SessionId::new("retained-without-tab");
    let agent_only = SessionId::new("agent-view-only");
    let tracker_only = SessionId::new("tracker-view-only");
    let unopened = SessionId::new("unopened-history");
    view.update_in(cx, |view, window, cx| {
        let workspace = view.saved.metadata.active_workspace.clone().unwrap();
        for owner in [&retained, &agent_only, &tracker_only, &unopened] {
            view.saved
                .metadata
                .assign_session(&workspace, owner.clone())
                .unwrap();
            let summary = crate::ui::test_support::pi::session_summary(&owner.0);
            view.session_ui.catalog.insert_new(summary.clone());
            if owner != &unopened {
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow_mut()
                    .open_retained(summary, window, cx);
            }
        }
        view.reconcile_subagents(window, cx);
        view.place_subagents(id.clone(), SubagentPlacement::Dock, window, cx);
        view.open_agent_panel(
            &agent_only,
            identity(&agent_only, "one"),
            "same worker".into(),
            true,
            window,
            cx,
        );
        view.place_subagents(tracker_only.clone(), SubagentPlacement::Dock, window, cx);
    });
    draw(cx);
    let browser = view.read_with(cx, |view, _| {
        view.subagent_ui.browsers.values().next().unwrap().clone()
    });
    assert_eq!(
        browser.read_with(cx, |browser, _| browser
            .test_choices()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>()),
        vec![None, Some(id.clone())]
    );
    view.update_in(cx, |view, window, cx| {
        view.hydrate_subagent_scope(None, window, cx);
        assert!(
            !view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&unopened)
        );
        // Leave both auxiliary tabs and all retained resources open. Neither
        // makes a conversation eligible after its main tab is removed.
        view.workspace.workspace_dock.as_mut().unwrap().remove(
            &WorkspaceTabKey::session(id.clone()),
            window,
            cx,
        );
        view.reconcile_subagents(window, cx);
    });
    draw(cx);
    browser.read_with(cx, |browser, _| {
        assert_eq!(browser.test_scope(), Some(id.clone()));
        assert_eq!(browser.test_choices().len(), 1);
        assert_eq!(browser.test_choices()[0].0, None);
    });
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&id, window, cx)
    });
    draw(cx);
    browser.read_with(cx, |browser, _| {
        assert_eq!(browser.test_scope(), Some(id.clone()));
        assert_eq!(browser.test_choices()[1].0, Some(id.clone()));
    });
    view.read_with(cx, |view, cx| {
        let dock = view.workspace.workspace_dock.as_ref().unwrap();
        assert!(dock.is_registered(&WorkspaceTabKey::agent(
            agent_only.clone(),
            identity(&agent_only, "one")
        )));
        assert!(dock.is_registered(&WorkspaceTabKey::subagents(tracker_only.clone())));
        for owner in [&id, &retained, &agent_only, &tracker_only] {
            let resource = view.session_resource(owner).unwrap();
            assert!(!resource.read(cx).has_runtime());
        }
        assert_eq!(
            view.session_resource(&id).unwrap().read(cx).drafts().prompt,
            "unsent draft"
        );
    });
}

#[gpui_kit::test]
fn all_conversations_hides_empty_groups_and_updates_when_runs_arrive(cx: &mut TestAppContext) {
    let (view, _directory, id, cx) = setup_docked(cx);
    let empty = SessionId::new("initially-empty-conversation");
    view.update_in(cx, |view, window, cx| {
        let workspace = view.saved.metadata.active_workspace.clone().unwrap();
        view.saved
            .metadata
            .assign_session(&workspace, empty.clone())
            .unwrap();
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .open_retained(
                crate::ui::test_support::pi::session_summary(&empty.0),
                window,
                cx,
            );
        view.bind_session_panel(&empty, window, cx);
        view.place_subagents(id.clone(), SubagentPlacement::Dock, window, cx);
    });
    draw(cx);
    let browser = view.read_with(cx, |view, _| {
        view.subagent_ui.browsers.values().next().unwrap().clone()
    });
    cx.update(|window, cx| {
        window.click("sa-conversation-selector", cx);
        window.press("up", cx);
        window.press("enter", cx);
    });
    draw(cx);
    assert_eq!(
        browser.read_with(cx, |browser, _| browser.test_scope()),
        None
    );
    cx.update(|window, _| {
        assert!(
            window
                .try_find(format!("sa-conversation-{}", id.0))
                .is_some()
        );
        assert!(
            window
                .try_find(format!("sa-conversation-{}", empty.0))
                .is_none()
        );
    });

    let mut sources = view.read_with(cx, |view, cx| view.subagent_sources(cx));
    sources
        .iter_mut()
        .find(|source| source.id == id)
        .unwrap()
        .title = format!(
        "{}\nsecond line",
        "Long conversation title 中文 ".repeat(30)
    );
    browser.update_in(cx, |browser, window, cx| {
        browser.update_sources(sources.clone(), window, cx)
    });
    draw(cx);
    let long_title = cx.update(|window, _| window.find("sa-conversation-title").bounds());
    cx.update(|window, _| {
        let group = window.find(format!("sa-conversation-{}", id.0)).bounds();
        assert!(long_title.left() >= group.left() && long_title.right() <= group.right());
    });
    sources
        .iter_mut()
        .find(|source| source.id == id)
        .unwrap()
        .title = "Short title".into();
    browser.update_in(cx, |browser, window, cx| {
        browser.update_sources(sources, window, cx)
    });
    draw(cx);
    assert_eq!(
        long_title.size.height,
        cx.update(|window, _| window.find("sa-conversation-title").bounds().size.height)
    );

    // No source replacement or main-tab selection is needed for a previously
    // empty surface to enter the aggregate after its resource receives runs.
    observe(&view, &empty, cx);
    draw(cx);
    cx.update(|window, _| {
        assert!(
            window
                .try_find(format!("sa-conversation-{}", empty.0))
                .is_some()
        )
    });
    view.update(cx, |view, cx| {
        view.session_resource(&id)
            .unwrap()
            .update(cx, |resource, cx| {
                resource
                    .conversation_mut()
                    .apply(PiEvent::Subagents(SubagentEvent::Snapshot(None)));
                cx.notify();
            });
    });
    draw(cx);
    cx.update(|window, _| {
        assert!(
            window
                .try_find(format!("sa-conversation-{}", id.0))
                .is_none()
        );
        assert!(
            window
                .try_find(format!("sa-conversation-{}", empty.0))
                .is_some()
        );
    });
    view.read_with(cx, |view, cx| {
        for owner in [&id, &empty] {
            assert!(!view.session_resource(owner).unwrap().read(cx).has_runtime());
        }
    });
}

#[gpui_kit::test]
fn pending_main_dock_tab_is_eligible_for_history_hydration_without_runtime(
    cx: &mut TestAppContext,
) {
    let (view, _dir, id, cx) = setup_docked(cx);
    let pending = SessionId::new("pending-main-history");
    view.update_in(cx, |view, window, cx| {
        let workspace = view.saved.metadata.active_workspace.clone().unwrap();
        view.saved
            .metadata
            .assign_session(&workspace, pending.clone())
            .unwrap();
        view.session_ui
            .catalog
            .insert_new(crate::ui::test_support::pi::session_summary(&pending.0));
        let mut saved = view.workspace.workspace_dock.as_ref().unwrap().dump(cx);
        saved.center = crate::workspaces::dock::PanelSnapshot {
            panel_name: "TabPanel".into(),
            children: [&id, &pending]
                .into_iter()
                .map(|owner| {
                    crate::workspaces::dock::encode_panel_snapshot(
                        &crate::domain::workspace::WorkspacePanelPayload::Session(owner.clone()),
                    )
                })
                .collect(),
            info: crate::workspaces::dock::PanelSnapshotInfo::Tabs { active_index: 0 },
        };
        view.workspace
            .workspace_dock
            .as_mut()
            .unwrap()
            .load(saved, window, cx)
            .unwrap();
        let dock = view.workspace.workspace_dock.as_ref().unwrap();
        assert!(dock.has_saved_slot(&WorkspaceTabKey::session(pending.clone())));
        assert!(!dock.is_registered(&WorkspaceTabKey::session(pending.clone())));
        assert_eq!(
            view.subagent_sources(cx)
                .into_iter()
                .map(|source| source.id)
                .collect::<Vec<_>>(),
            vec![id, pending.clone()]
        );
        view.hydrate_subagent_scope(None, window, cx);
        assert!(
            !view
                .session_resource(&pending)
                .unwrap()
                .read(cx)
                .has_runtime()
        );
    });
}

#[gpui_kit::test]
fn locale_change_updates_all_choice_without_retargeting_scope_or_agent_draft(
    cx: &mut TestAppContext,
) {
    let (view, _dir, id, cx) = setup_docked(cx);
    observe(&view, &id, cx);
    let key = WorkspaceTabKey::agent(id.clone(), identity(&id, "one"));
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id.clone(), SubagentPlacement::Dock, window, cx);
        view.open_agent_panel(&id, identity(&id, "one"), "worker".into(), true, window, cx);
    });
    draw(cx);
    let (browser, surface) = view.read_with(cx, |view, _| {
        (
            view.subagent_ui.browsers.values().next().unwrap().clone(),
            view.subagent_ui.agent_surfaces[&key].clone(),
        )
    });
    let draft = surface.read_with(cx, |surface, _| surface.agent_draft());
    draft.update_in(cx, |draft, window, cx| {
        draft.set_value("retained locale draft", window, cx)
    });
    let before = browser.read_with(cx, |browser, _| browser.test_scope());
    view.update_in(cx, |view, window, cx| {
        view.select_locale(
            minipi_domain::settings::locale::LocalePreference::Explicit(
                minipi_domain::settings::locale::SupportedLocale::ZhCn,
            ),
            window,
            cx,
        );
    });
    draw(cx);
    browser.read_with(cx, |browser, _| {
        assert_eq!(browser.test_scope(), before);
        assert_eq!(browser.test_choices()[0].1, "全部对话");
    });
    assert_eq!(
        draft.read_with(cx, |draft, _| draft.value().to_string()),
        "retained locale draft"
    );
}
