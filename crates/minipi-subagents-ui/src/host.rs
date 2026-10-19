//! Direct overview/child registrations over retained Subagents surfaces.
use crate::SubagentDockPanel;
use gpui_kit::{App, Entity, SharedString};
use minipi_domain::workspace::{
    AGENT_PANEL_NAME, DecodedPanelPayload, SUBAGENTS_PANEL_NAME, WorkspacePanelPayload,
    decode_panel_payload, encode_panel_payload,
};
use minipi_domain::{SessionId, session::subagents::observation::ObservationIdentity};
use minipi_ui_framework::{
    HostScope, PanelKey, PanelKind, PanelPresentation, PanelRegistration, PanelRegistry,
};

pub fn subagents_key(scope: HostScope, session: &SessionId) -> Result<PanelKey, String> {
    let payload = encode_panel_payload(&WorkspacePanelPayload::Subagents(session.clone()));
    decode_panel_payload(&payload).map_err(|error| error.to_string())?;
    PanelKey::new(scope, PanelKind::new("subagents")?, session.0.clone())
}
/// Exact owner/provider/run/node identity. Canonical JSON is unambiguous even
/// when fields contain separators; display names and transient epochs are not
/// logical view identity. Backend still admits every read/steer against epoch.
pub fn agent_key(
    scope: HostScope,
    session: &SessionId,
    identity: &ObservationIdentity,
) -> Result<PanelKey, String> {
    let payload = encode_panel_payload(&WorkspacePanelPayload::Agent {
        session_id: session.clone(),
        identity: identity.clone(),
    });
    decode_panel_payload(&payload).map_err(|error| error.to_string())?;
    PanelKey::new(
        scope,
        PanelKind::new("agent")?,
        serde_json::to_string(&payload).map_err(|error| error.to_string())?,
    )
}
/// Both codecs preserve original panel names/payloads. Factories are separately
/// bound by composition to original SessionsHandle/retained surface owners.
pub fn register_subagents_kind(registry: &mut PanelRegistry) -> Result<(), String> {
    registry.register_kind(
        PanelKind::new("subagents")?,
        SUBAGENTS_PANEL_NAME,
        |scope, value| match decode_panel_payload(value).map_err(|error| error.to_string())? {
            DecodedPanelPayload::Known(WorkspacePanelPayload::Subagents(id)) => {
                subagents_key(scope, &id)
            }
            _ => Err("expected subagents panel identity".into()),
        },
        |key| {
            let payload =
                encode_panel_payload(&WorkspacePanelPayload::Subagents(SessionId::new(key.id())));
            decode_panel_payload(&payload).map_err(|error| error.to_string())?;
            Ok(payload)
        },
    )
}

pub fn register_agent_kind(registry: &mut PanelRegistry) -> Result<(), String> {
    registry.register_kind(
        PanelKind::new("agent")?,
        AGENT_PANEL_NAME,
        |scope, value| match decode_panel_payload(value).map_err(|error| error.to_string())? {
            DecodedPanelPayload::Known(WorkspacePanelPayload::Agent {
                session_id,
                identity,
            }) => agent_key(scope, &session_id, &identity),
            _ => Err("expected exact agent panel identity".into()),
        },
        |key| {
            let value = serde_json::from_str(key.id()).map_err(|error| error.to_string())?;
            match decode_panel_payload(&value).map_err(|error| error.to_string())? {
                DecodedPanelPayload::Known(payload @ WorkspacePanelPayload::Agent { .. }) => {
                    Ok(encode_panel_payload(&payload))
                }
                _ => Err("expected exact agent panel identity".into()),
            }
        },
    )
}
/// No close hook stops a runtime or withdraws accepted steering. Host removal
/// invokes the existing panel's view deactivation; drafts/resources stay owned
/// by the original retained SubagentsSurface, including Dock/drawer moves.
pub fn subagent_registration(
    scope: HostScope,
    panel: Entity<SubagentDockPanel>,
    close_label: SharedString,
    cx: &App,
) -> Result<PanelRegistration, String> {
    let payload = panel.read(cx).host_payload(cx)?;
    let key = match payload {
        WorkspacePanelPayload::Subagents(id) => subagents_key(scope, &id)?,
        WorkspacePanelPayload::Agent {
            session_id,
            identity,
        } => agent_key(scope, &session_id, &identity)?,
        _ => unreachable!("SubagentDockPanel has only overview and agent presentations"),
    };
    let presentation = PanelPresentation::default();
    presentation.set_close_label(close_label);
    Ok(PanelRegistration::from_panel_with_presentation(
        key,
        panel,
        presentation,
    ))
}
#[cfg(test)]
mod tests;

/// HostScope supplies workspace identity; the local ID is a browser role, never
/// a fabricated SessionId. Legacy overview/Agent keys keep their existing wire.
pub fn browser_key(scope: HostScope) -> Result<PanelKey, String> {
    PanelKey::new(scope, PanelKind::new("subagents_browser")?, "browser")
}
pub fn register_browser_kind(registry: &mut PanelRegistry) -> Result<(), String> {
    registry.register_kind(
        PanelKind::new("subagents_browser")?,
        minipi_domain::workspace::SUBAGENTS_BROWSER_PANEL_NAME,
        |scope, value| match decode_panel_payload(value).map_err(|e| e.to_string())? {
            DecodedPanelPayload::Known(WorkspacePanelPayload::SubagentsBrowser) => {
                browser_key(scope)
            }
            _ => Err("expected workspace browser".into()),
        },
        |key| {
            if key.id() != "browser" {
                return Err("invalid workspace browser key".into());
            }
            Ok(encode_panel_payload(
                &WorkspacePanelPayload::SubagentsBrowser,
            ))
        },
    )
}
pub fn browser_registration(
    scope: HostScope,
    panel: Entity<crate::WorkspaceBrowserPanel>,
    close_label: SharedString,
) -> Result<PanelRegistration, String> {
    let presentation = PanelPresentation::default();
    presentation.set_close_label(close_label);
    Ok(PanelRegistration::from_panel_with_presentation(
        browser_key(scope)?,
        panel,
        presentation,
    ))
}
