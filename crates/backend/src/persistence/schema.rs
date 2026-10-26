use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        settings::appearance::{AppearancePreference, ThemePreset},
        workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId},
    },
    workspaces::dock::WorkspaceSnapshot,
};

pub const METADATA_VERSION: u32 = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UiStateV3 {
    pub version: u32,
    #[serde(default)]
    pub appearance: AppearancePreference,
    #[serde(default)]
    pub theme_preset: ThemePreset,
    #[serde(default)]
    pub locale_override: Option<String>,
    #[serde(default)]
    pub active_workspace: Option<WorkspaceId>,
    #[serde(default)]
    pub projects: HashMap<ProjectId, ProjectMetadata>,
    #[serde(default)]
    pub project_order: Vec<ProjectId>,
    #[serde(default)]
    pub workspaces: HashMap<WorkspaceId, WorkspaceDefinition>,
    #[serde(default)]
    pub workspace_order: Vec<WorkspaceId>,
    #[serde(default)]
    pub snapshots: HashMap<WorkspaceId, WorkspaceSnapshot>,
}

impl Default for UiStateV3 {
    fn default() -> Self {
        Self {
            version: METADATA_VERSION,
            appearance: AppearancePreference::System,
            theme_preset: ThemePreset::Teal,
            locale_override: None,
            active_workspace: None,
            projects: HashMap::new(),
            project_order: Vec::new(),
            workspaces: HashMap::new(),
            workspace_order: Vec::new(),
            snapshots: HashMap::new(),
        }
    }
}
