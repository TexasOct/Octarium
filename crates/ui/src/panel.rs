//! Shared conversion of neutral resource identities to dock leaf state.

use gpui_kit::component::dock::{PanelInfo, PanelState};
use minipi_domain::workspace::{WorkspacePanelPayload, encode_panel_payload};

/// Encodes a resource leaf using the domain's persisted name and payload.
/// Recursive dock layout conversion stays with the workspace owner.
pub fn encode_panel_state(payload: &WorkspacePanelPayload) -> PanelState {
    PanelState {
        panel_name: payload.panel_name().to_owned(),
        children: Vec::new(),
        info: PanelInfo::Panel(encode_panel_payload(payload)),
    }
}
