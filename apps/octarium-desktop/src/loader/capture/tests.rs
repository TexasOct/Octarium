use octarium_domain::{
    SessionId, SessionSummary,
    workspace::{WorkspaceId, WorkspacePanelPayload},
};
use octarium_ui_app::client::*;

use super::*;
#[test]
fn initial_readback_seeds_owned_saved_and_pathless_history_without_discovery() {
    use octarium_domain::workspace::*;
    let root = std::env::current_dir().unwrap();
    let workspace = WorkspaceId::parse("readback").unwrap();
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let ids: Vec<_> = ["saved", "pathless", "unknown", "closed", "foreign"]
        .into_iter()
        .map(|id| SessionId(id.into()))
        .collect();
    let mut snapshot = WorkspaceSnapshot::for_workspace(workspace.clone(), &root);
    for (index, id) in ids.iter().enumerate() {
        snapshot.sessions.insert(
            id.clone(),
            SessionWorkspaceState {
                history: match index {
                    1 => SessionHistoryState::Pathless,
                    2 => SessionHistoryState::Unknown,
                    _ => SessionHistoryState::Saved(root.join("history.jsonl")),
                },
                name: Some("Original".into()),
                prompt_draft: "draft λ".into(),
                model: None,
                thinking_level: None,
            },
        );
        if index != 3 {
            snapshot.dock.center.children.push(encode_panel_snapshot(
                &WorkspacePanelPayload::Session(id.clone()),
            ));
        }
    }
    let mut metadata = octarium_store::persistence::UiStateV3::default();
    metadata.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace,
            project_id: project,
            name: "readback".into(),
            session_ids: ids[..4].to_vec(),
        },
    );
    let restored = restored_saved(&snapshot, &metadata);
    assert_eq!(dock_from_gpui(&restored.layout.dock), snapshot.dock);
    assert_eq!(restored.sessions.len(), 2);
    let saved = restored
        .sessions
        .iter()
        .find(|seed| seed.id == ids[0])
        .unwrap();
    assert!(
        restored
            .sessions
            .iter()
            .any(|seed| seed.id == ids[1] && seed.summary.session_file.is_none())
    );
    assert_eq!(saved.prompt, "draft λ");
    assert_eq!(saved.summary.session_file, Some(root.join("history.jsonl")));
    assert_eq!(
        snapshot.sessions[&ids[1]].history,
        SessionHistoryState::Pathless
    );
    assert!(snapshot.sessions[&ids[2]].history.is_unknown());
    let catalog = std::collections::HashMap::new();
    let later = restored_with_catalog(&snapshot, &metadata, Some(&catalog));
    assert_eq!(later.sessions.len(), 2);
    assert!(
        later
            .sessions
            .iter()
            .any(|seed| seed.id == ids[1] && seed.summary.session_file.is_none())
    );
    assert!(!later.sessions.iter().any(|seed| seed.id == ids[2]));
    let provisional = octarium_domain::SessionId::new_provisional();
    snapshot
        .sessions
        .insert(provisional.clone(), snapshot.sessions[&ids[2]].clone());
    snapshot
        .dock
        .center
        .children
        .push(encode_panel_snapshot(&WorkspacePanelPayload::Session(
            provisional.clone(),
        )));
    metadata
        .workspaces
        .get_mut(&snapshot.workspace_id)
        .unwrap()
        .session_ids
        .push(provisional.clone());
    assert!(
        !restored_saved(&snapshot, &metadata)
            .sessions
            .iter()
            .any(|seed| seed.id == provisional)
    );
    assert!(
        restored_with_catalog(&snapshot, &metadata, Some(&catalog))
            .sessions
            .iter()
            .any(|seed| seed.id == provisional && seed.summary.session_file.is_none())
    );
    assert!(snapshot.sessions[&provisional].history.is_unknown());
}
#[test]
fn inverse_preserves_all_sides_versions_axes_sizes_and_future_payloads() {
    let leaf = PanelSnapshot {
        panel_name: "future-panel".into(),
        children: vec![],
        info: PanelSnapshotInfo::Panel(
            serde_json::json!({"version":999,"future":{"nested":[null, "λ", 3]}}),
        ),
    };
    for version in [None, Some(1), Some(999)] {
        for axis in [0, 1] {
            let center = PanelSnapshot {
                panel_name: "StackPanel".into(),
                children: vec![PanelSnapshot {
                    panel_name: "TabPanel".into(),
                    children: vec![leaf.clone()],
                    info: PanelSnapshotInfo::Tabs { active_index: 0 },
                }],
                info: PanelSnapshotInfo::Stack {
                    sizes: vec![233.5],
                    axis,
                },
            };
            let snapshot = DockSnapshot {
                version,
                center,
                left_dock: Some(SideDockSnapshot {
                    panel: leaf.clone(),
                    placement: DockSidePlacement::Left,
                    size: 321.25,
                    open: true,
                }),
                right_dock: Some(SideDockSnapshot {
                    panel: leaf.clone(),
                    placement: DockSidePlacement::Right,
                    size: 222.5,
                    open: false,
                }),
                bottom_dock: Some(SideDockSnapshot {
                    panel: leaf.clone(),
                    placement: DockSidePlacement::Bottom,
                    size: 109.75,
                    open: true,
                }),
            };
            assert_eq!(dock_from_gpui(&dock_to_gpui(&snapshot)), snapshot);
        }
    }
}
#[test]
fn open_released_records_and_unknown_provenance_survive_live_overlay() {
    let workspace = WorkspaceId::parse("merge").unwrap();
    let root = std::env::current_dir().unwrap();
    let ids: Vec<_> = ["unknown", "released", "closed", "pathless"]
        .into_iter()
        .map(|id| SessionId(id.into()))
        .collect();
    let mut snapshot = WorkspaceSnapshot::for_workspace(workspace.clone(), &root);
    for id in &ids[..3] {
        snapshot.sessions.insert(
            id.clone(),
            SessionWorkspaceState {
                history: SessionHistoryState::Unknown,
                name: Some("retained".into()),
                prompt_draft: "draft".into(),
                model: None,
                thinking_level: None,
            },
        );
    }
    for id in [&ids[0], &ids[1], &ids[3]] {
        snapshot
            .dock
            .center
            .children
            .push(encode_panel_snapshot(&WorkspacePanelPayload::Session(
                id.clone(),
            )));
    }
    let dock = serde_json::from_value(serde_json::to_value(&snapshot.dock).unwrap()).unwrap();
    let mut metadata = octarium_store::persistence::UiStateV3::default();
    metadata.snapshots.insert(workspace.clone(), snapshot);
    let sessions = [&ids[0], &ids[3]]
        .into_iter()
        .map(|id| SessionCapture {
            id: id.clone(),
            summary: SessionSummary {
                id: id.clone(),
                session_file: None,
                workspace_root: root.clone(),
                name: Some("bad\nname".into()),
                name_display: None,
                first_message: None,
                last_activity: 0,
                runtime_state: Default::default(),
                unread_activity: false,
            },
            prompt: "x".repeat(MAX_SESSION_DRAFT_BYTES + 1),
            displayed: None,
        })
        .collect();
    let result = capture(
        &metadata,
        WorkspaceCapture {
            layout: WorkspaceLayoutCapture {
                workspace,
                dock,
                expanded_paths: vec![],
                session_width: 280.0,
                session_visible: true,
                files_width: 320.0,
                files_visible: false,
            },
            sessions,
        },
    )
    .unwrap();
    assert!(result.sessions[&ids[0]].history.is_unknown());
    assert_eq!(result.sessions[&ids[1]].prompt_draft, "draft");
    assert!(!result.sessions.contains_key(&ids[2]));
    assert_eq!(
        result.sessions[&ids[3]].history,
        SessionHistoryState::Pathless
    );
    assert!(result.sessions[&ids[0]].name.is_none());
    assert!(result.sessions[&ids[0]].prompt_draft.is_empty());
}
