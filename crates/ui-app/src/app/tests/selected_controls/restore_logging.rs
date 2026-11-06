use super::*;

#[gpui_kit::test]
fn logging_actual_dock_restore_seals_one_batch_without_claiming_hydration(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _spy, cx) = mounted_app(cx, backend.clone(), None);
    let logs = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let id = octarium_domain::SessionId::new("PRIVATE_restore");
    root.update_in(cx, |root, window, cx| {
        root.set_logger(Some(logger.clone()));
        let features = root.selected.as_mut().unwrap();
        let mut saved = features.dock.capture(cx);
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
            state
                .children
                .iter_mut()
                .any(|child| append(child, leaf.clone()))
        }
        assert!(append(
            &mut saved.center,
            octarium_ui_framework::encode_panel_state(
                &octarium_domain::workspace::WorkspacePanelPayload::Session(id.clone())
            )
        ));
        let report = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty() && report.admission_errors.is_empty());
        let request = features
            .restores
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.key().id() == id.0)
            .unwrap()
            .clone();
        assert!(features.dock.is_restore_current(&request, cx));
        // Queue remains live while discovery has not supplied the original seed.
        root.drain_eligible(window, cx);
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .panel(&id)
                .is_none()
        );
        root.pending_eligible.push((
            root.selected_scope.clone().unwrap(),
            vec![SessionCapture {
                id: id.clone(),
                summary: summary(&id.0),
                prompt: "PRIVATE_draft".into(),
                displayed: None,
            }],
        ));
        root.drain_eligible(window, cx);
        let features = root.selected.as_ref().unwrap();
        assert!(features.sessions.panel(&id).is_some());
        assert!(features.restores.lock().unwrap().is_empty());
        // No service snapshot was published for this ID. Receipt is sufficient
        // only for the logging batch, not the existing hydration predicate.
        assert!(!features.sessions.read().initial_sessions_ready());
    });
    for _ in 0..3 {
        poll_app(&root, cx);
    }
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(
        guard
            .shutdown(std::time::Duration::from_millis(500))
            .is_completed()
    );
    let records: Vec<serde_json::Value> = std::fs::read_dir(directory)
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .flat_map(|entry| {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains("PRIVATE"));
            text.lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    let own: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "workspace.sessions.restore.summary")
        .collect();
    assert_eq!(own.len(), 1);
    assert_eq!(own[0]["fields"]["total"], 1);
    assert_eq!(own[0]["fields"]["opened"], 1);
    assert_eq!(own[0]["fields"]["failed"], 0);
    assert_eq!(own[0]["fields"]["abandoned"], 0);
    assert_eq!(own[0]["fields"]["membership_closed"], true);
    assert_eq!(own[0]["fields"]["boundary"], "backend_open_receipt");
    assert_eq!(own[0]["fields"]["scope"], "attempted_opens");
    assert_eq!(own[0]["fields"]["attempts_observed"], true);
    assert!(own[0]["context"]["operation_id"].is_string());
}
