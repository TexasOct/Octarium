use crate::nsh::window::persistence::*;

#[test]
fn accepted_workspace_restores_both_selected_leaves_once_per_request() {
    tests::run(|state, a, b| {
        let directory = tempfile::tempdir().unwrap();
        let store = ClientStore::open(directory.path()).unwrap();
        let workspace = a.workspace.clone();
        let drag = state
            .capture_tab_drag(PaneItem::Session(a.clone()))
            .unwrap();
        let right = state
            .drop_tab_at(
                &drag,
                LeafId(0),
                octarium_ui_surface::dock::tiling::Edge::Right,
            )
            .unwrap();
        let saved = state.dock_snapshot(&workspace);
        ContentLayout::read(&store, &workspace)
            .commit(&mut WorkspaceController::default(), &store, &saved)
            .unwrap();
        state.clear_leaf_selections();
        let _ = state.presentation.set(store.clone());
        state.topology.set(Tiling::default());
        state.stage_workspace_frame(&workspace);
        assert!(state.topology.get_untracked().contains(right));
        assert_eq!(
            state.for_leaf(right.0).selected.get_untracked(),
            None,
            "frame staging must not adopt the session"
        );
        let mut retained = Retained::default();
        retained
            .restore_observed(&state, &store, &workspace, 7)
            .unwrap();
        assert_eq!(state.for_leaf(0).selected.get_untracked(), Some(b));
        assert_eq!(
            state.for_leaf(right.0).selected.get_untracked(),
            Some(a.clone())
        );

        state.clear_leaf_selections();
        retained
            .restore_observed(&state, &store, &workspace, 7)
            .unwrap();
        assert_eq!(state.for_leaf(right.0).selected.get_untracked(), None);
        retained
            .restore_observed(&state, &store, &workspace, 8)
            .unwrap();
        assert_eq!(state.for_leaf(right.0).selected.get_untracked(), Some(a));
    });
}

#[test]
fn unacknowledged_native_focus_is_not_replaced_by_pane_fallback() {
    tests::run(|state, selected, _| {
        let focus = LayoutFocus {
            leaf: 0,
            target: FocusTarget::Reading,
        };
        let retained = Retained {
            focus_pending: Some(focus.clone()),
            ..Default::default()
        };
        assert_eq!(
            retained
                .snapshot(&state, &selected.workspace)
                .unwrap()
                .focus,
            Some(focus)
        );
        let observed = LayoutFocus {
            leaf: 0,
            target: FocusTarget::Composer,
        };
        state
            .focused_content
            .set(Some((selected.workspace.clone(), observed.clone())));
        assert_eq!(
            retained
                .snapshot(&state, &selected.workspace)
                .unwrap()
                .focus,
            Some(observed)
        );
    });
}

#[test]
fn explicit_closed_history_survives_restore_but_new_sessions_still_append() {
    tests::run(|state, a, b| {
        state.model.update(|m| m.status = Status::Observing);
        state
            .closed_tabs
            .update(|closed| closed.push((a.workspace.clone(), PaneItem::Session(a.clone()))));
        state.placements.update(|p| {
            for tabs in p.destinations.values_mut() {
                tabs.items
                    .retain(|item| item != &PaneItem::Session(a.clone()));
                tabs.selected = Some(PaneItem::Session(b.clone()));
            }
        });
        state.selected.set(Some(b.clone()));
        let saved = state.dock_snapshot(&a.workspace);
        assert_eq!(saved.closed_session_tab_ids, vec![a.session.clone()]);
        state.closed_tabs.set(Vec::new());
        state.restore_dock(&a.workspace, &saved).unwrap();
        state.reconcile_dock_tabs();
        assert_eq!(
            Pane::new(&state).items().get(),
            vec![PaneItem::Session(b.clone())]
        );
        let mut row = state.model.get().sessions[0].clone();
        row.key.session = octarium_domain::SessionId("new-session".into());
        let new_key = row.key.clone();
        state.model.update(|m| m.sessions.push(row));
        state.reconcile_dock_tabs();
        assert_eq!(
            Pane::new(&state).items().get(),
            vec![PaneItem::Session(b), PaneItem::Session(new_key)]
        );
    });
}

#[test]
fn absent_rows_after_restart_are_not_deleted_tabs() {
    tests::run(|state, a, _| {
        let before = state.dock_snapshot(&a.workspace);
        state.model.update(|m| {
            m.sessions.clear();
            m.status = Status::OpeningWorkspace;
        });
        state.reconcile_dock_tabs();
        assert_eq!(state.dock_snapshot(&a.workspace), before);
        state.model.update(|m| m.status = Status::Observing);
        state.reconcile_dock_tabs();
        assert_eq!(state.dock_snapshot(&a.workspace), before);
    });
}

#[test]
fn confirmed_native_absence_removes_only_its_tab_but_read_failure_does_not() {
    tests::run(|state, a, b| {
        // Logical tab cleanup, not a native-editor custody fixture: populate()
        // creates proposals which cannot be adopted without mounted controls.
        state.cleanup_session_hosts();
        state.hosts.set(Vec::new());
        use octarium_api::{BackendError, ErrorCode, ServiceId, identity::ResourceKey};
        let service = ServiceId {
            backend: a.workspace.backend.clone(),
            epoch: 42,
        };
        state.model.update(|m| {
            m.status = Status::Observing;
            m.service = Some(service);
            for row in &mut m.sessions {
                row.incarnation = Some(9);
                row.generation = None;
                row.state = octarium_domain::RuntimeState::Dormant;
                let mut error = BackendError::new(ErrorCode::ReadFailed, "source unreadable");
                error.resource = Some(Box::new(ResourceKey::Session(row.key.clone())));
                row.history_error = Some(error);
            }
        });
        state.reconcile_dock_tabs();
        assert!(
            Pane::new(&state)
                .items()
                .get()
                .contains(&PaneItem::Session(a.clone()))
        );
        state.model.update(|m| {
            let row = m.sessions.iter_mut().find(|row| row.key == a).unwrap();
            row.history_error.as_mut().unwrap().code = ErrorCode::SourceMissing;
        });
        // An empty initial projection is not proof that persisted drafts are empty.
        state.reconcile_dock_tabs();
        assert!(
            Pane::new(&state)
                .items()
                .get()
                .contains(&PaneItem::Session(a.clone()))
        );
        state.model.update(|m| {
            let row = m.sessions.iter_mut().find(|row| row.key == a).unwrap();
            row.composer.durable_revision = Some(0);
            row.composer.all_drafts_empty = false; // hidden lane still contains work
        });
        state.reconcile_dock_tabs();
        assert!(
            Pane::new(&state)
                .items()
                .get()
                .contains(&PaneItem::Session(a.clone()))
        );
        state.model.update(|m| {
            let row = m.sessions.iter_mut().find(|row| row.key == a).unwrap();
            row.composer.all_drafts_empty = true;
            row.composer.text = "recoverable local draft".into();
        });
        state.reconcile_dock_tabs();
        assert!(
            Pane::new(&state)
                .items()
                .get()
                .contains(&PaneItem::Session(a.clone()))
        );
        state.model.update(|m| {
            m.sessions
                .iter_mut()
                .find(|row| row.key == a)
                .unwrap()
                .composer
                .text
                .clear()
        });
        state.reconcile_dock_tabs();
        let items = Pane::new(&state).items().get();
        assert!(!items.contains(&PaneItem::Session(a.clone())));
        assert!(items.contains(&PaneItem::Session(b)));
        assert!(
            state
                .closed_tabs
                .get()
                .contains(&(a.workspace.clone(), PaneItem::Session(a)))
        );
        state.reconcile_dock_tabs();
        assert_eq!(Pane::new(&state).items().get(), items);
    });
}

#[test]
fn cross_leaf_duplicate_does_not_publish_partial_restore() {
    tests::run(|state, a, _| {
        let before = state.dock_snapshot(&a.workspace);
        let mut invalid = before.clone();
        invalid.root = LayoutNode::Split {
            axis: octarium_store::workspaces::layout::LayoutAxis::Horizontal,
            ratio: 0.5,
            first: Box::new(before.root.clone()),
            second: Box::new(LayoutNode::Leaf {
                id: 8,
                tabs: vec![encode_panel_snapshot(&WorkspacePanelPayload::Session(
                    a.session.clone(),
                ))],
                selected: Some(0),
            }),
        };
        assert!(state.restore_dock(&a.workspace, &invalid).is_err());
        assert_eq!(state.dock_snapshot(&a.workspace), before);
    });
}
