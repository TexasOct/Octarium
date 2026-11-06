//! File identity and close settlement at the public hosting boundary.
use gpui_kit::{App, Entity, SharedString};
use octarium_domain::workspace::{
    DecodedPanelPayload, FILE_PANEL_NAME, WorkspaceFileId, WorkspacePanelPayload,
    decode_panel_payload, encode_panel_payload,
};
use octarium_ui_framework::{
    CloseResolution, HostScope, PanelKey, PanelKind, PanelPresentation, PanelRegistration,
    PanelRegistry,
};

use crate::{FilePanel, client::CloseState};

pub fn file_key(scope: HostScope, file: &WorkspaceFileId) -> Result<PanelKey, String> {
    let payload = encode_panel_payload(&WorkspacePanelPayload::File(file.clone()));
    decode_panel_payload(&payload).map_err(|error| error.to_string())?;
    PanelKey::new(scope, PanelKind::new("file")?, file.to_string())
}
/// Pure legacy wire codec. Acquisition/hydration stays with FilesSurface and
/// the original Desktop policy factory, bound by application composition.
pub fn register_file_kind(registry: &mut PanelRegistry) -> Result<(), String> {
    registry.register_kind(
        PanelKind::new("file")?,
        FILE_PANEL_NAME,
        |scope, value| match decode_panel_payload(value).map_err(|error| error.to_string())? {
            DecodedPanelPayload::Known(WorkspacePanelPayload::File(file)) => file_key(scope, &file),
            _ => Err("expected file panel identity".into()),
        },
        |key| {
            let path = std::path::Path::new(key.id());
            let file = if path.is_absolute() {
                WorkspaceFileId::from_absolute_path(path)
            } else {
                WorkspaceFileId::new(path)
            }
            .map_err(|error| error.to_string())?;
            let payload = encode_panel_payload(&WorkspacePanelPayload::File(file));
            decode_panel_payload(&payload).map_err(|error| error.to_string())?;
            Ok(payload)
        },
    )
}
/// Retain the thin FilePanel and its original editor; no IO or new policy.
pub fn file_registration(
    scope: HostScope,
    panel: Entity<FilePanel>,
    close_label: SharedString,
    cx: &App,
) -> Result<PanelRegistration, String> {
    if !panel.read(cx).is_current(cx) {
        return Err("File editor was replaced or closed".into());
    }
    let key = file_key(scope, panel.read(cx).file())?;
    let presentation = PanelPresentation::default();
    presentation.set_close_label(close_label);
    Ok(PanelRegistration::from_panel_with_presentation(
        key,
        panel,
        presentation,
    ))
}
/// Only the original policy's durable Ready permits host removal. Decisions,
/// saves and conflict/recreate prompts keep the captured CloseRequest pending.
/// The application retains that request and the FilePanel through settlement.
pub fn file_close_resolution(state: &CloseState) -> CloseResolution {
    match state {
        CloseState::Ready => CloseResolution::Accepted,
        CloseState::Cancelled => CloseResolution::Cancelled,
        CloseState::Blocked(_) => CloseResolution::Refused,
        CloseState::Deferred
        | CloseState::DecisionRequired
        | CloseState::ConflictDecisionRequired
        | CloseState::RecreateConfirmationRequired => CloseResolution::Pending,
    }
}
#[cfg(test)]
mod tests;
