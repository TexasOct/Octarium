//! Terminal hosting adapts the original entity; runtime settlement stays local.
use gpui_kit::{Entity, SharedString};
use octarium_domain::workspace::{
    DecodedPanelPayload, TERMINAL_PANEL_NAME, WorkspacePanelPayload, WorkspaceTerminalId,
    decode_panel_payload, encode_panel_payload,
};
use octarium_ui_framework::{
    HostScope, PanelKey, PanelKind, PanelPresentation, PanelRegistration, PanelRegistry,
};

use crate::{TerminalPanel, runtime::TerminalRuntime};

pub fn terminal_key(scope: HostScope, id: &WorkspaceTerminalId) -> Result<PanelKey, String> {
    PanelKey::new(scope, PanelKind::new("terminal")?, id.as_str())
}

/// Acquisition remains bound by the application to its original runtime owner.
pub fn register_terminal_kind(registry: &mut PanelRegistry) -> Result<(), String> {
    registry.register_kind(
        PanelKind::new("terminal")?,
        TERMINAL_PANEL_NAME,
        |scope, value| match decode_panel_payload(value).map_err(|error| error.to_string())? {
            DecodedPanelPayload::Known(
                WorkspacePanelPayload::Terminal(id)
                | WorkspacePanelPayload::ManagedTerminal { id, .. },
            ) => terminal_key(scope, &id),
            _ => Err("expected terminal panel identity".into()),
        },
        |key| {
            let id = WorkspaceTerminalId::parse(key.id()).map_err(|error| error.to_string())?;
            Ok(encode_panel_payload(&WorkspacePanelPayload::Terminal(id)))
        },
    )
}

/// Retain the live runtime title and terminal focus instead of copying either.
pub fn terminal_registration<R: TerminalRuntime>(
    scope: HostScope,
    id: &WorkspaceTerminalId,
    panel: Entity<TerminalPanel<R>>,
    close_label: SharedString,
) -> Result<PanelRegistration, String> {
    let presentation = PanelPresentation::default();
    presentation.set_close_label(close_label);
    Ok(PanelRegistration::from_panel_with_presentation(
        terminal_key(scope, id)?,
        panel,
        presentation,
    ))
}

#[cfg(test)]
mod tests;
