//! Session identity and retained presentation at the generic hosting boundary.
use gpui_kit::{Entity, SharedString};
use octarium_domain::{
    SessionId,
    workspace::{
        DecodedPanelPayload, SESSION_PANEL_NAME, WorkspacePanelPayload, decode_panel_payload,
        encode_panel_payload,
    },
};
use octarium_ui_framework::{
    HostScope, PanelKey, PanelKind, PanelPresentation, PanelRegistration, PanelRegistry,
};

use crate::SessionPanel;

pub fn session_key(scope: HostScope, id: &SessionId) -> Result<PanelKey, String> {
    let payload = encode_panel_payload(&WorkspacePanelPayload::Session(id.clone()));
    decode_panel_payload(&payload).map_err(|error| error.to_string())?;
    PanelKey::new(scope, PanelKind::new("session")?, id.0.clone())
}

/// Register only the persisted identity codec. The application binds acquisition
/// to its original workspace resources separately through `register_factory`.
pub fn register_session_kind(registry: &mut PanelRegistry) -> Result<(), String> {
    registry.register_kind(
        PanelKind::new("session")?,
        SESSION_PANEL_NAME,
        |scope, value| match decode_panel_payload(value).map_err(|error| error.to_string())? {
            DecodedPanelPayload::Known(WorkspacePanelPayload::Session(id)) => {
                session_key(scope, &id)
            }
            _ => Err("expected session panel identity".into()),
        },
        |key| {
            let payload =
                encode_panel_payload(&WorkspacePanelPayload::Session(SessionId::new(key.id())));
            decode_panel_payload(&payload).map_err(|error| error.to_string())?;
            Ok(payload)
        },
    )
}

/// Preserve the original dynamic title, focus, draft and activation callbacks.
/// Admission checks the key against the panel's own persisted identity.
pub fn session_registration(
    scope: HostScope,
    id: &SessionId,
    panel: Entity<SessionPanel>,
    close_label: SharedString,
) -> Result<PanelRegistration, String> {
    // Rename is an object command: expose it on the tab, not the group menu.
    let presentation = PanelPresentation::default().group_menu(false);
    presentation.set_close_label(close_label);
    Ok(PanelRegistration::from_panel_with_presentation(
        session_key(scope, id)?,
        panel,
        presentation,
    ))
}

#[cfg(test)]
mod tests;
