//! Canonical conversion from the retained Kit dump; no filesystem operations.
use minipi_backend::workspaces::dock::*;
use minipi_ui_workspace::snapshot::dock_from_gpui;
pub use minipi_ui_workspace::snapshot::dock_to_gpui;
pub(crate) fn restored_saved(
    snapshot: &WorkspaceSnapshot,
    metadata: &minipi_backend::persistence::UiStateV3,
) -> minipi_ui_app::client::RestoredWorkspace {
    restored_with_catalog(snapshot, metadata, None)
}
pub(crate) fn restored_with_catalog(
    snapshot: &WorkspaceSnapshot,
    metadata: &minipi_backend::persistence::UiStateV3,
    catalog: Option<
        &std::collections::HashMap<minipi_domain::SessionId, minipi_domain::SessionSummary>,
    >,
) -> minipi_ui_app::client::RestoredWorkspace {
    use minipi_ui_app::client::*;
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
    capture: minipi_ui_app::client::WorkspaceCapture,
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
                .map(|level| minipi_agent_protocol::ThinkingLevel::from(level.0.clone())),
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
#[path = "capture/tests.rs"]
mod tests;
