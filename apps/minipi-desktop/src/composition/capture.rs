//! Canonical conversion from the retained Kit dump; no filesystem operations.
use minipi_backend::workspaces::dock::*;
use minipi_workspace_ui::snapshot::dock_from_gpui;
pub use minipi_workspace_ui::snapshot::dock_to_gpui;
pub(crate) fn restored_saved(
    snapshot: &WorkspaceSnapshot,
    metadata: &minipi_backend::persistence::UiStateV3,
) -> minipi_app_ui::client::RestoredWorkspace {
    restored_with_catalog(snapshot, metadata, None)
}
pub(crate) fn restored_with_catalog(
    snapshot: &WorkspaceSnapshot,
    metadata: &minipi_backend::persistence::UiStateV3,
    catalog: Option<
        &std::collections::HashMap<minipi_domain::SessionId, minipi_domain::SessionSummary>,
    >,
) -> minipi_app_ui::client::RestoredWorkspace {
    use minipi_app_ui::client::*;
    fn slot(panel: &PanelSnapshot, id: &minipi_domain::SessionId) -> bool {
        use minipi_domain::workspace::{
            DecodedPanelPayload, WorkspacePanelPayload, decode_panel_payload,
        };
        if let PanelSnapshotInfo::Panel(value) = &panel.info {
            matches!(decode_panel_payload(value), Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::Session(found) | WorkspacePanelPayload::Subagents(found) | WorkspacePanelPayload::Agent { session_id: found, .. })) if &found == id)
        } else {
            panel.children.iter().any(|child| slot(child, id))
        }
    }
    let sessions = snapshot
        .sessions
        .iter()
        .filter_map(|(id, record)| {
            if metadata.session_owner(id) != Some(&snapshot.workspace_id)
                || !slot(&snapshot.dock.center, id)
            {
                return None;
            }
            let discovered = catalog.and_then(|catalog| catalog.get(id));
            let path = match &record.history {
                SessionHistoryState::Saved(path) => Some(path.clone()),
                SessionHistoryState::Pathless if catalog.is_some() => None,
                SessionHistoryState::Unknown
                    if catalog.is_some()
                        && id.0.strip_prefix("minipi-").is_some_and(|suffix| {
                            let fields: Vec<_> = suffix.split('-').collect();
                            fields.len() == 3
                                && fields.iter().all(|field| {
                                    !field.is_empty()
                                        && field.bytes().all(|byte| byte.is_ascii_hexdigit())
                                })
                        }) =>
                {
                    None
                }
                _ if discovered.is_some() => {
                    discovered.and_then(|summary| summary.session_file.clone())
                }
                _ => return None,
            };
            let model = record
                .model
                .as_ref()
                .map(|model| minipi_api::snapshots::SelectedModel {
                    identity: minipi_api::commands::ModelChoice {
                        provider: model.provider.clone(),
                        id: model.id.clone(),
                    },
                    name: model.name.clone(),
                    reasoning: model.reasoning,
                    context_window: None,
                });
            Some(SessionCapture {
                id: id.clone(),
                summary: discovered
                    .cloned()
                    .unwrap_or_else(|| minipi_domain::SessionSummary {
                        id: id.clone(),
                        session_file: path,
                        workspace_root: snapshot.workspace_root.clone(),
                        name: record.name.clone(),
                        name_display: None,
                        first_message: None,
                        last_activity: 0,
                        runtime_state: Default::default(),
                        unread_activity: false,
                    }),
                prompt: record.prompt_draft.clone(),
                displayed: Some(minipi_api::snapshots::Selection {
                    model: model.as_ref().map(|model| model.identity.clone()),
                    selected_model: model,
                    thinking: record
                        .thinking_level
                        .clone()
                        .map(|level| minipi_api::commands::ThinkingChoice(String::from(level))),
                }),
            })
        })
        .collect();
    RestoredWorkspace {
        layout: WorkspaceLayoutCapture {
            workspace: snapshot.workspace_id.clone(),
            dock: dock_to_gpui(&snapshot.dock),
            expanded_paths: snapshot.expanded_paths.clone(),
            session_width: snapshot.navigator_width,
            session_visible: snapshot.navigator_visible,
            files_width: snapshot.files_panel_width,
            files_visible: snapshot.files_panel_visible,
        },
        sessions,
    }
}
pub(crate) fn capture(
    metadata: &minipi_backend::persistence::UiStateV3,
    capture: minipi_app_ui::client::WorkspaceCapture,
) -> Result<WorkspaceSnapshot, String> {
    use minipi_domain::workspace::{
        DecodedPanelPayload, WorkspacePanelPayload, decode_panel_payload,
    };
    fn ids(panel: &PanelSnapshot, out: &mut Vec<minipi_domain::SessionId>) {
        match &panel.info {
            PanelSnapshotInfo::Panel(value) => {
                if let Ok(DecodedPanelPayload::Known(
                    WorkspacePanelPayload::Session(id)
                    | WorkspacePanelPayload::Subagents(id)
                    | WorkspacePanelPayload::Agent { session_id: id, .. },
                )) = decode_panel_payload(value)
                {
                    out.push(id);
                }
            }
            _ => {
                for child in &panel.children {
                    ids(child, out);
                }
            }
        }
    }
    let mut snapshot = metadata
        .snapshots
        .get(&capture.layout.workspace)
        .cloned()
        .ok_or("workspace snapshot is unavailable")?;
    snapshot.dock = dock_from_gpui(&capture.layout.dock);
    let mut open = Vec::new();
    ids(&snapshot.dock.center, &mut open);
    snapshot.sessions.retain(|id, _| open.contains(id));
    for session in capture
        .sessions
        .into_iter()
        .filter(|session| open.contains(&session.id))
    {
        let valid = |value: &str| {
            !value.is_empty()
                && value.len() <= MAX_SESSION_MODEL_FIELD_BYTES
                && !value.chars().any(char::is_control)
        };
        let displayed = session.displayed.as_ref();
        let state = SessionWorkspaceState {
            history: match session.summary.session_file {
                Some(path) => SessionHistoryState::Saved(path),
                None if snapshot
                    .sessions
                    .get(&session.id)
                    .is_some_and(|record| record.history.is_unknown()) =>
                {
                    SessionHistoryState::Unknown
                }
                None => SessionHistoryState::Pathless,
            },
            name: session
                .summary
                .name
                .filter(|name| valid(name) && name.len() <= MAX_SESSION_NAME_BYTES),
            prompt_draft: if session.prompt.len() <= MAX_SESSION_DRAFT_BYTES {
                session.prompt
            } else {
                String::new()
            },
            model: displayed
                .and_then(|s| s.selected_model.as_ref())
                .filter(|model| valid(&model.identity.provider) && valid(&model.identity.id))
                .map(|model| SessionModelState {
                    provider: model.identity.provider.clone(),
                    id: model.identity.id.clone(),
                    name: model.name.clone(),
                    reasoning: model.reasoning,
                }),
            thinking_level: displayed
                .and_then(|s| s.thinking.as_ref())
                .filter(|level| valid(&level.0))
                .map(|level| minipi_pi::protocol::ThinkingLevel::from(level.0.clone())),
        };
        snapshot.sessions.insert(session.id, state);
    }
    snapshot.expanded_paths = capture.layout.expanded_paths;
    snapshot.navigator_width = capture.layout.session_width;
    snapshot.navigator_visible = capture.layout.session_visible;
    snapshot.files_panel_width = capture.layout.files_width;
    snapshot.files_panel_visible = capture.layout.files_visible;
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use minipi_app_ui::client::*;
    use minipi_domain::workspace::{WorkspaceId, WorkspacePanelPayload};
    use minipi_domain::{SessionId, SessionSummary};
    #[test]
    fn initial_readback_preserves_slots_but_only_seeds_owned_saved_history() {
        use minipi_domain::workspace::*;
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
        let mut metadata = minipi_backend::persistence::UiStateV3::default();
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
        assert_eq!(restored.sessions.len(), 1);
        assert_eq!(restored.sessions[0].id, ids[0]);
        assert_eq!(restored.sessions[0].prompt, "draft λ");
        assert_eq!(
            restored.sessions[0].summary.session_file,
            Some(root.join("history.jsonl"))
        );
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
        let provisional = minipi_domain::SessionId::new_provisional();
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
            snapshot.dock.center.children.push(encode_panel_snapshot(
                &WorkspacePanelPayload::Session(id.clone()),
            ));
        }
        let dock = serde_json::from_value(serde_json::to_value(&snapshot.dock).unwrap()).unwrap();
        let mut metadata = minipi_backend::persistence::UiStateV3::default();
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
}
