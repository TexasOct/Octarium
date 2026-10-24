//! Lossless conversion between persisted snapshots and the live dock's wire state.

use gpui_kit::component::dock::{DockAreaState, DockPlacement, DockState, PanelInfo, PanelState};
use gpui_kit::px;

use minipi_domain::workspace::{
    DockSidePlacement, DockSnapshot, PanelSnapshot, PanelSnapshotInfo, SideDockSnapshot,
    WorkspacePanelPayload, encode_panel_payload,
};

pub fn dock_from_gpui(state: &DockAreaState) -> DockSnapshot {
    DockSnapshot {
        version: state.version,
        center: panel_from_gpui(&state.center),
        left_dock: state.left_dock.as_ref().map(side_from_gpui),
        right_dock: state.right_dock.as_ref().map(side_from_gpui),
        bottom_dock: state.bottom_dock.as_ref().map(side_from_gpui),
    }
}

pub fn dock_to_gpui(snapshot: &DockSnapshot) -> DockAreaState {
    DockAreaState {
        version: snapshot.version,
        center: panel_to_gpui(&snapshot.center),
        left_dock: snapshot.left_dock.as_ref().map(side_to_gpui),
        right_dock: snapshot.right_dock.as_ref().map(side_to_gpui),
        bottom_dock: snapshot.bottom_dock.as_ref().map(side_to_gpui),
    }
}

/// Encodes a resource leaf using the domain's persisted name and payload.
/// Recursive dock layout conversion stays with the workspace owner.
pub fn encode_panel_state(payload: &WorkspacePanelPayload) -> PanelState {
    PanelState {
        panel_name: payload.panel_name().to_owned(),
        children: Vec::new(),
        info: PanelInfo::Panel(encode_panel_payload(payload)),
    }
}

fn panel_from_gpui(state: &PanelState) -> PanelSnapshot {
    PanelSnapshot {
        panel_name: state.panel_name.clone(),
        children: state.children.iter().map(panel_from_gpui).collect(),
        info: match &state.info {
            PanelInfo::Stack { sizes, axis } => PanelSnapshotInfo::Stack {
                sizes: sizes.iter().map(|size| size.as_f32()).collect(),
                axis: *axis,
            },
            PanelInfo::Tabs { active_index } => PanelSnapshotInfo::Tabs {
                active_index: *active_index,
            },
            PanelInfo::Panel(value) => PanelSnapshotInfo::Panel(value.clone()),
        },
    }
}

fn panel_to_gpui(snapshot: &PanelSnapshot) -> PanelState {
    PanelState {
        panel_name: snapshot.panel_name.clone(),
        children: snapshot.children.iter().map(panel_to_gpui).collect(),
        info: match &snapshot.info {
            PanelSnapshotInfo::Stack { sizes, axis } => PanelInfo::Stack {
                sizes: sizes.iter().map(|size| px(*size)).collect(),
                axis: *axis,
            },
            PanelSnapshotInfo::Tabs { active_index } => PanelInfo::Tabs {
                active_index: *active_index,
            },
            PanelSnapshotInfo::Panel(value) => PanelInfo::Panel(value.clone()),
        },
    }
}

fn side_from_gpui(state: &DockState) -> SideDockSnapshot {
    SideDockSnapshot {
        panel: panel_from_gpui(state.panel()),
        placement: match state.placement() {
            DockPlacement::Center => DockSidePlacement::Center,
            DockPlacement::Left => DockSidePlacement::Left,
            DockPlacement::Bottom => DockSidePlacement::Bottom,
            DockPlacement::Right => DockSidePlacement::Right,
        },
        size: state.size().as_f32(),
        open: state.open(),
    }
}

fn side_to_gpui(snapshot: &SideDockSnapshot) -> DockState {
    DockState::new(
        panel_to_gpui(&snapshot.panel),
        match snapshot.placement {
            DockSidePlacement::Center => DockPlacement::Center,
            DockSidePlacement::Left => DockPlacement::Left,
            DockSidePlacement::Bottom => DockPlacement::Bottom,
            DockSidePlacement::Right => DockPlacement::Right,
        },
        px(snapshot.size),
        snapshot.open,
    )
}

#[cfg(test)]
mod tests;
