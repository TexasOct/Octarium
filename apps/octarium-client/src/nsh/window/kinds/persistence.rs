//! Persisted payload for each built-in kind: the only place that turns a live
//! tab into its stored form.
use octarium_api::WorkspaceKey;
use octarium_domain::workspace::WorkspacePanelPayload;
use octarium_store::workspaces::layout::{SessionTabLabel, SessionTabLabels};

use crate::nsh::window::{ViewState, model::Model, pane::item::PaneItem};

/// The stored payload for `item`, filling the session label map on the way.
pub(crate) fn encode(
    state: &ViewState,
    model: &Model,
    workspace: &WorkspaceKey,
    item: &PaneItem,
    saved: Option<&SessionTabLabels>,
    labels: &mut SessionTabLabels,
) -> Option<WorkspacePanelPayload> {
    if let Some(key) = item.as_session() {
        if &key.workspace != workspace {
            return None;
        }
        let cached = saved.and_then(|labels| labels.get(&key.session.0));
        let (title, agent) = model.session_tab_label(key, cached);
        // The saved label predates the key: it only ever carries an adapted
        // agent, never an ACP-only one.
        let agent = agent.and_then(|mark| mark.adapted);
        if let Some(label) = SessionTabLabel::new(&title, agent) {
            labels.insert(key.session.0.clone(), label);
        }
        return Some(WorkspacePanelPayload::Session(key.session.clone()));
    }
    if let Some(file) = item.as_file() {
        return Some(WorkspacePanelPayload::File(file.clone()));
    }
    let request = item.as_terminal()?;
    let binding = state.connection.as_ref()?.retained_terminal(request)?;
    let id = binding.scope.terminal().clone();
    let restore = binding.agent_intent.map(|intent| {
        match binding
            .controller
            .latest()
            .and_then(|view| view.resume_selection.clone())
        {
            Some(locator) => intent.with_locator(locator),
            None => intent,
        }
    });
    Some(match restore {
        Some(restore) => WorkspacePanelPayload::ManagedTerminal { id, restore },
        None => WorkspacePanelPayload::Terminal(id),
    })
}

/// The live tab for one stored payload.
///
/// Unknown kinds are dropped (`Ok(None)`); known kinds this host cannot render
/// still block the restore so the original layout is retained.
pub(crate) fn decode(
    state: &ViewState,
    workspace: &WorkspaceKey,
    decoded: octarium_domain::workspace::DecodedPanelPayload,
    unopened: &mut std::collections::HashSet<(
        WorkspaceKey,
        octarium_domain::workspace::WorkspaceFileId,
    )>,
) -> Result<Option<PaneItem>, String> {
    use octarium_domain::workspace::{DecodedPanelPayload, WorkspacePanelPayload};

    let payload = match decoded {
        DecodedPanelPayload::Unknown { .. } => return Ok(None),
        DecodedPanelPayload::Known(payload) => payload,
    };
    match payload {
        WorkspacePanelPayload::Session(session) => {
            Ok(Some(PaneItem::session(octarium_api::SessionKey {
                workspace: workspace.clone(),
                session,
            })))
        }
        WorkspacePanelPayload::File(file) => {
            unopened.insert((workspace.clone(), file.clone()));
            Ok(Some(PaneItem::file(file)))
        }
        WorkspacePanelPayload::Terminal(terminal) => {
            let binding = state
                .connection
                .as_ref()
                .ok_or("Terminal workspace unavailable")?
                .ensure_terminal(terminal)?;
            Ok(Some(PaneItem::terminal(binding.request)))
        }
        WorkspacePanelPayload::ManagedTerminal { id, restore } => {
            let binding = state
                .connection
                .as_ref()
                .ok_or("Terminal workspace unavailable")?
                .ensure_managed_terminal(id, restore)?;
            Ok(Some(PaneItem::terminal(binding.request)))
        }
        _ => Err("Saved desktop contains unsupported tabs; original layout retained".into()),
    }
}
