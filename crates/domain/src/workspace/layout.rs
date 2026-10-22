//! Resource-neutral persisted Dock wire values.
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DOCK_STATE_VERSION: usize = 1;

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct DockSnapshot {
    #[serde(default)]
    pub version: Option<usize>,
    pub center: PanelSnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_dock: Option<SideDockSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right_dock: Option<SideDockSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom_dock: Option<SideDockSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PanelSnapshot {
    pub panel_name: String,
    pub children: Vec<PanelSnapshot>,
    pub info: PanelSnapshotInfo,
}

impl Default for PanelSnapshot {
    fn default() -> Self {
        Self {
            panel_name: String::new(),
            children: Vec::new(),
            info: PanelSnapshotInfo::Panel(Value::Null),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PanelSnapshotInfo {
    #[serde(rename = "stack")]
    Stack { sizes: Vec<f32>, axis: usize },
    #[serde(rename = "tabs")]
    Tabs { active_index: usize },
    #[serde(rename = "panel")]
    Panel(Value),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SideDockSnapshot {
    pub panel: PanelSnapshot,
    pub placement: DockSidePlacement,
    pub size: f32,
    pub open: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum DockSidePlacement {
    Center,
    Left,
    Bottom,
    Right,
}
