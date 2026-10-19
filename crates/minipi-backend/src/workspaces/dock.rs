//! Persisted v3 dock snapshots and workspace restore validation.
//! UI owns live geometry; leaf payloads retain their complete original JSON.
use crate::domain::SessionId;
use crate::domain::workspace::{
    DecodedPanelPayload, IdentityError, MAX_EXPANDED_PATHS, MAX_LAYOUT_DEPTH, MAX_LAYOUT_NODES,
    MAX_OPEN_TABS, PanelPayloadError, ProjectId, RestorePathError, RestoredPathStatus,
    UnavailableResourceReason, WorkspaceFileId, WorkspaceId, WorkspacePanelPayload,
    WorkspaceRestoreResolver, WorkspaceTabKey, decode_panel_payload, encode_panel_payload,
};
use crate::pi::protocol::ThinkingLevel;
#[cfg(test)]
use crate::workspaces::registry::ProjectIdExt as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

pub use minipi_domain::workspace::DOCK_STATE_VERSION;
pub(crate) const STACK_PANEL_NAME: &str = "StackPanel";
pub const TAB_PANEL_NAME: &str = "TabPanel";
pub const MAX_SESSION_NAME_BYTES: usize = 256;
pub const MAX_SESSION_DRAFT_BYTES: usize = 64 * 1024;
pub const MAX_SESSION_MODEL_FIELD_BYTES: usize = 256;

pub use minipi_domain::workspace::{
    DockSidePlacement, DockSnapshot, PanelSnapshot, PanelSnapshotInfo, SideDockSnapshot,
};

pub fn encode_panel_snapshot(payload: &WorkspacePanelPayload) -> PanelSnapshot {
    PanelSnapshot {
        panel_name: payload.panel_name().to_owned(),
        children: Vec::new(),
        info: PanelSnapshotInfo::Panel(encode_panel_payload(payload)),
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigatorMode {
    #[default]
    Sessions,
    Files,
}

/// Per-session presentation retained alongside an open session leaf so a saved
/// dock restores the name, unsubmitted prompt draft, and dormant selection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionWorkspaceState {
    #[serde(default, skip_serializing_if = "SessionHistoryState::is_unknown")]
    pub history: SessionHistoryState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prompt_draft: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<SessionModelState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_level: Option<ThinkingLevel>,
}

/// Unknown retains legacy records whose history provenance was not captured.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionHistoryState {
    #[default]
    Unknown,
    Pathless,
    Saved(PathBuf),
}

impl SessionHistoryState {
    pub fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown)
    }
}

/// Model fields needed to seed a saved session's dormant selection without
/// waiting for the Pi catalog to load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionModelState {
    pub provider: String,
    #[serde(rename = "modelId", alias = "id")]
    pub id: String,
    pub name: String,
    pub reasoning: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceSnapshot {
    pub workspace_id: WorkspaceId,
    pub workspace_root: PathBuf,
    pub dock: DockSnapshot,
    #[serde(default)]
    pub navigator_mode: NavigatorMode,
    pub navigator_width: f32,
    pub navigator_visible: bool,
    #[serde(default)]
    pub files_panel_visible: bool,
    #[serde(default = "default_files_panel_width")]
    pub files_panel_width: f32,
    #[serde(default)]
    pub expanded_paths: Vec<WorkspaceFileId>,
    /// Per-session presentation keyed by the session leaf open in this dock.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub sessions: HashMap<SessionId, SessionWorkspaceState>,
}

impl WorkspaceSnapshot {
    pub fn empty(resolver: &impl WorkspaceRestoreResolver) -> Result<Self, IdentityError> {
        Ok(Self::for_workspace(
            resolver.workspace_identity()?,
            resolver.workspace_root(),
        ))
    }

    pub fn for_workspace(workspace_id: WorkspaceId, root: &Path) -> Self {
        Self {
            workspace_id,
            workspace_root: root.to_path_buf(),
            dock: empty_dock_state(),
            navigator_mode: NavigatorMode::Sessions,
            navigator_width: 280.0,
            navigator_visible: true,
            files_panel_visible: false,
            files_panel_width: 320.0,
            expanded_paths: Vec::new(),
            sessions: HashMap::new(),
        }
    }
}

pub fn empty_dock_state() -> DockSnapshot {
    DockSnapshot {
        version: Some(DOCK_STATE_VERSION),
        center: PanelSnapshot {
            panel_name: STACK_PANEL_NAME.to_owned(),
            children: Vec::new(),
            info: PanelSnapshotInfo::Stack {
                sizes: Vec::new(),
                axis: 0,
            },
        },
        left_dock: None,
        right_dock: None,
        bottom_dock: None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnavailableResourceDescriptor {
    pub tab_key: Option<WorkspaceTabKey>,
    pub original_panel: PanelSnapshot,
    pub reason: UnavailableResourceReason,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RestoredTabDescriptor {
    Available(WorkspaceTabKey),
    Unavailable(UnavailableResourceDescriptor),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValidatedWorkspaceSnapshot {
    snapshot: WorkspaceSnapshot,
    tabs: Vec<RestoredTabDescriptor>,
}

impl ValidatedWorkspaceSnapshot {
    pub fn snapshot(&self) -> &WorkspaceSnapshot {
        &self.snapshot
    }

    pub fn into_snapshot(self) -> WorkspaceSnapshot {
        self.snapshot
    }

    pub fn tabs(&self) -> &[RestoredTabDescriptor] {
        &self.tabs
    }

    pub fn into_dock_state(self) -> DockSnapshot {
        self.snapshot.dock
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorkspaceRestoreError {
    UnsupportedDockVersion(Option<usize>),
    WorkspaceIdentityMismatch,
    WorkspaceRootMismatch,
    NavigatorWidthInvalid,
    FilesPanelWidthInvalid,
    TooManyExpandedPaths,
    DuplicateExpandedPath(WorkspaceFileId),
    InvalidExpandedPath(WorkspaceFileId),
    SideDockNotSupported,
    LayoutTooDeep,
    TooManyTabs,
    TooManyLayoutNodes,
    InvalidContainer(String),
    InvalidStack,
    InvalidTabs,
    InvalidLeaf,
    InvalidPanelPayload(String),
    DuplicateLogicalTab(WorkspaceTabKey),
    PathEscapesWorkspace(WorkspaceFileId),
    TooManySessionStates,
    SessionStateWithoutTab(SessionId),
    InvalidSessionState(SessionId),
}

impl fmt::Display for WorkspaceRestoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for WorkspaceRestoreError {}

pub struct WorkspaceSnapshotAdapter;

impl WorkspaceSnapshotAdapter {
    pub fn validate_structure(
        snapshot: &WorkspaceSnapshot,
    ) -> Result<Vec<RestoredTabDescriptor>, WorkspaceRestoreError> {
        validate_snapshot(snapshot, None, |_| true)
    }

    pub fn validate_for_restore(
        snapshot: &WorkspaceSnapshot,
        resolver: &dyn WorkspaceRestoreResolver,
        session_available: impl Fn(&SessionId) -> bool,
    ) -> Result<ValidatedWorkspaceSnapshot, WorkspaceRestoreError> {
        let tabs = validate_snapshot(snapshot, Some(resolver), session_available)?;
        let available: HashSet<_> = tabs
            .iter()
            .filter_map(|tab| match tab {
                RestoredTabDescriptor::Available(
                    WorkspaceTabKey::Subagents { session_id }
                    | WorkspaceTabKey::Agent { session_id, .. },
                ) => Some(session_id.clone()),
                _ => None,
            })
            .collect();
        let mut snapshot = snapshot.clone();
        prune_subagent_panels(&mut snapshot.dock, |id| available.contains(id));
        let tabs: Vec<_> = tabs
            .into_iter()
            .filter(|tab| {
                !matches!(
                    tab,
                    RestoredTabDescriptor::Unavailable(UnavailableResourceDescriptor {
                        tab_key: Some(
                            WorkspaceTabKey::Subagents { .. } | WorkspaceTabKey::Agent { .. }
                        ),
                        ..
                    })
                )
            })
            .collect();
        let owners: HashSet<_> = tabs
            .iter()
            .filter_map(|tab| {
                let key = match tab {
                    RestoredTabDescriptor::Available(key) => Some(key),
                    RestoredTabDescriptor::Unavailable(value) => value.tab_key.as_ref(),
                };
                match key {
                    Some(
                        WorkspaceTabKey::Session { session_id }
                        | WorkspaceTabKey::Subagents { session_id }
                        | WorkspaceTabKey::Agent { session_id, .. },
                    ) => Some(session_id),
                    _ => None,
                }
            })
            .collect();
        snapshot.sessions.retain(|id, _| owners.contains(id));
        Ok(ValidatedWorkspaceSnapshot { snapshot, tabs })
    }
}

/// Remove auxiliary leaves whose owner is absent, including empty split groups.
/// Existing non-subagent leaves and their relative geometry remain intact.
pub fn prune_subagent_panels(dock: &mut DockSnapshot, available: impl Fn(&SessionId) -> bool) {
    fn has_missing(node: &PanelSnapshot, available: &impl Fn(&SessionId) -> bool) -> bool {
        if let PanelSnapshotInfo::Panel(value) = &node.info {
            return matches!(decode_panel_payload(value), Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::Subagents(id) | WorkspacePanelPayload::Agent { session_id: id, .. })) if !available(&id));
        }
        node.children
            .iter()
            .any(|child| has_missing(child, available))
    }
    if !has_missing(&dock.center, &available) {
        return;
    }
    fn prune(node: &mut PanelSnapshot, available: &impl Fn(&SessionId) -> bool) -> bool {
        match &mut node.info {
            PanelSnapshotInfo::Panel(value) => !matches!(decode_panel_payload(value),
                Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::Subagents(id) | WorkspacePanelPayload::Agent { session_id: id, .. })) if !available(&id)),
            PanelSnapshotInfo::Tabs { active_index } => {
                let active = *active_index;
                let mut kept = Vec::new();
                node.children = std::mem::take(&mut node.children)
                    .into_iter()
                    .enumerate()
                    .filter_map(|(index, mut child)| {
                        if prune(&mut child, available) {
                            kept.push(index);
                            Some(child)
                        } else {
                            None
                        }
                    })
                    .collect();
                *active_index = kept
                    .iter()
                    .position(|index| *index == active)
                    .or_else(|| kept.iter().rposition(|index| *index < active))
                    .unwrap_or(0);
                !node.children.is_empty()
            }
            PanelSnapshotInfo::Stack { sizes, .. } => {
                let old_sizes = std::mem::take(sizes);
                node.children = std::mem::take(&mut node.children)
                    .into_iter()
                    .zip(old_sizes)
                    .filter_map(|(mut child, size)| {
                        if prune(&mut child, available) {
                            sizes.push(size);
                            Some(child)
                        } else {
                            None
                        }
                    })
                    .collect();
                !node.children.is_empty()
            }
        }
    }
    prune(&mut dock.center, &available);
}

fn validate_snapshot(
    snapshot: &WorkspaceSnapshot,
    resolver: Option<&dyn WorkspaceRestoreResolver>,
    session_available: impl Fn(&SessionId) -> bool,
) -> Result<Vec<RestoredTabDescriptor>, WorkspaceRestoreError> {
    if snapshot.dock.version != Some(DOCK_STATE_VERSION) {
        return Err(WorkspaceRestoreError::UnsupportedDockVersion(
            snapshot.dock.version,
        ));
    }
    ProjectId::from_persisted_path(&snapshot.workspace_root)
        .map_err(|_| WorkspaceRestoreError::WorkspaceRootMismatch)?;
    if let Some(resolver) = resolver {
        if snapshot.workspace_root.as_os_str() != resolver.workspace_root().as_os_str() {
            return Err(WorkspaceRestoreError::WorkspaceRootMismatch);
        }
        if snapshot.workspace_id
            != resolver
                .workspace_identity()
                .map_err(|_| WorkspaceRestoreError::WorkspaceIdentityMismatch)?
        {
            return Err(WorkspaceRestoreError::WorkspaceIdentityMismatch);
        }
    }
    if !snapshot.navigator_width.is_finite()
        || !(120.0..=1200.0).contains(&snapshot.navigator_width)
    {
        return Err(WorkspaceRestoreError::NavigatorWidthInvalid);
    }
    if !snapshot.files_panel_width.is_finite()
        || !(120.0..=1200.0).contains(&snapshot.files_panel_width)
    {
        return Err(WorkspaceRestoreError::FilesPanelWidthInvalid);
    }
    if snapshot.expanded_paths.len() > MAX_EXPANDED_PATHS {
        return Err(WorkspaceRestoreError::TooManyExpandedPaths);
    }
    let mut expanded = HashSet::new();
    for path in &snapshot.expanded_paths {
        if path.as_path().is_absolute() {
            return Err(WorkspaceRestoreError::InvalidExpandedPath(path.clone()));
        }
        if !expanded.insert(path.clone()) {
            return Err(WorkspaceRestoreError::DuplicateExpandedPath(path.clone()));
        }
        if let Some(resolver) = resolver {
            match resolver.restored_path_status(path) {
                Ok(RestoredPathStatus::Directory | RestoredPathStatus::Missing) => {}
                Ok(RestoredPathStatus::File) | Err(_) => {
                    return Err(WorkspaceRestoreError::InvalidExpandedPath(path.clone()));
                }
            }
        }
    }
    if snapshot.dock.left_dock.is_some()
        || snapshot.dock.right_dock.is_some()
        || snapshot.dock.bottom_dock.is_some()
    {
        return Err(WorkspaceRestoreError::SideDockNotSupported);
    }
    if !matches!(snapshot.dock.center.info, PanelSnapshotInfo::Stack { .. }) {
        return Err(WorkspaceRestoreError::InvalidContainer(
            snapshot.dock.center.panel_name.clone(),
        ));
    }

    let mut context = ValidationContext {
        resolver,
        session_available: &session_available,
        keys: HashSet::new(),
        tabs: Vec::new(),
        panel_count: 0,
        node_count: 0,
    };
    validate_node(&snapshot.dock.center, 0, &mut context)?;
    validate_session_states(snapshot, &context.tabs)?;
    Ok(context.tabs)
}

/// A saved session state must belong to a session leaf in the same dock and
/// keep bounded, control-free fields.
fn validate_session_states(
    snapshot: &WorkspaceSnapshot,
    tabs: &[RestoredTabDescriptor],
) -> Result<(), WorkspaceRestoreError> {
    if snapshot.sessions.len() > MAX_OPEN_TABS {
        return Err(WorkspaceRestoreError::TooManySessionStates);
    }
    let mut open = HashSet::new();
    for tab in tabs {
        let key = match tab {
            RestoredTabDescriptor::Available(key) => Some(key),
            RestoredTabDescriptor::Unavailable(descriptor) => descriptor.tab_key.as_ref(),
        };
        if let Some(
            WorkspaceTabKey::Session { session_id }
            | WorkspaceTabKey::Subagents { session_id }
            | WorkspaceTabKey::Agent { session_id, .. },
        ) = key
        {
            open.insert(session_id);
        }
    }
    for (session_id, state) in &snapshot.sessions {
        if !open.contains(session_id) {
            return Err(WorkspaceRestoreError::SessionStateWithoutTab(
                session_id.clone(),
            ));
        }
        let valid_name = state.name.as_ref().is_none_or(|name| {
            !name.is_empty()
                && name.len() <= MAX_SESSION_NAME_BYTES
                && !name.chars().any(char::is_control)
        });
        let valid_draft = state.prompt_draft.len() <= MAX_SESSION_DRAFT_BYTES;
        let valid_model = state.model.as_ref().is_none_or(|model| {
            valid_session_field(&model.provider) && valid_session_field(&model.id)
        });
        let valid_thinking = state
            .thinking_level
            .as_ref()
            .is_none_or(|level| valid_session_field(level.as_str()));
        let valid_history = match &state.history {
            SessionHistoryState::Saved(path) => {
                path.is_absolute()
                    && path.to_str().is_some_and(|value| {
                        value.len() <= 4096 && !value.chars().any(char::is_control)
                    })
            }
            SessionHistoryState::Unknown | SessionHistoryState::Pathless => true,
        };
        if !(valid_name && valid_draft && valid_model && valid_thinking && valid_history) {
            return Err(WorkspaceRestoreError::InvalidSessionState(
                session_id.clone(),
            ));
        }
    }
    Ok(())
}

fn valid_session_field(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_SESSION_MODEL_FIELD_BYTES
        && !value.chars().any(char::is_control)
}

fn default_files_panel_width() -> f32 {
    320.0
}

struct ValidationContext<'a, F> {
    resolver: Option<&'a dyn WorkspaceRestoreResolver>,
    session_available: &'a F,
    keys: HashSet<WorkspaceTabKey>,
    tabs: Vec<RestoredTabDescriptor>,
    panel_count: usize,
    node_count: usize,
}

fn validate_node<F: Fn(&SessionId) -> bool>(
    node: &PanelSnapshot,
    depth: usize,
    context: &mut ValidationContext<'_, F>,
) -> Result<(), WorkspaceRestoreError> {
    if depth > MAX_LAYOUT_DEPTH {
        return Err(WorkspaceRestoreError::LayoutTooDeep);
    }
    context.node_count += 1;
    if context.node_count > MAX_LAYOUT_NODES {
        return Err(WorkspaceRestoreError::TooManyLayoutNodes);
    }
    match &node.info {
        PanelSnapshotInfo::Stack { sizes, axis } => {
            if node.panel_name != STACK_PANEL_NAME {
                return Err(WorkspaceRestoreError::InvalidContainer(
                    node.panel_name.clone(),
                ));
            }
            if (*axis != 0 && *axis != 1)
                || sizes.len() != node.children.len()
                || sizes.iter().any(|size| !size.is_finite() || *size < 0.0)
            {
                return Err(WorkspaceRestoreError::InvalidStack);
            }
            for child in &node.children {
                if matches!(child.info, PanelSnapshotInfo::Panel(_)) {
                    return Err(WorkspaceRestoreError::InvalidStack);
                }
                validate_node(child, depth + 1, context)?;
            }
        }
        PanelSnapshotInfo::Tabs { active_index } => {
            if node.panel_name != TAB_PANEL_NAME {
                return Err(WorkspaceRestoreError::InvalidContainer(
                    node.panel_name.clone(),
                ));
            }
            if (node.children.is_empty() && *active_index != 0)
                || (!node.children.is_empty() && *active_index >= node.children.len())
            {
                return Err(WorkspaceRestoreError::InvalidTabs);
            }
            for child in &node.children {
                if !matches!(child.info, PanelSnapshotInfo::Panel(_)) {
                    return Err(WorkspaceRestoreError::InvalidTabs);
                }
                validate_node(child, depth + 1, context)?;
            }
        }
        PanelSnapshotInfo::Panel(value) => {
            if !node.children.is_empty() {
                return Err(WorkspaceRestoreError::InvalidLeaf);
            }
            if node.panel_name.is_empty()
                || node.panel_name.len() > 128
                || node.panel_name.chars().any(char::is_control)
                || node.panel_name == STACK_PANEL_NAME
                || node.panel_name == TAB_PANEL_NAME
            {
                return Err(WorkspaceRestoreError::InvalidLeaf);
            }
            context.panel_count += 1;
            if context.panel_count > MAX_OPEN_TABS {
                return Err(WorkspaceRestoreError::TooManyTabs);
            }
            let decoded = decode_panel_payload(value)
                .map_err(|error| WorkspaceRestoreError::InvalidPanelPayload(error.to_string()))?;
            match decoded {
                DecodedPanelPayload::Known(payload) => {
                    if node.panel_name != payload.panel_name() {
                        return Err(WorkspaceRestoreError::InvalidPanelPayload(
                            PanelPayloadError::PanelNameMismatch.to_string(),
                        ));
                    }
                    let key = match (&payload, context.resolver) {
                        (WorkspacePanelPayload::File(path), Some(resolver)) => {
                            match resolver.canonical_file_identity(path) {
                                Ok(resolved) => WorkspaceTabKey::file(resolved),
                                // A directory keeps the stored identity; the
                                // tab is reported unavailable instead.
                                Err(RestorePathError::Unreadable(_)) => payload.key(),
                                Err(_) => {
                                    return Err(WorkspaceRestoreError::PathEscapesWorkspace(
                                        path.clone(),
                                    ));
                                }
                            }
                        }
                        _ => payload.key(),
                    };
                    if !context.keys.insert(key.clone()) {
                        return Err(WorkspaceRestoreError::DuplicateLogicalTab(key));
                    }
                    let reason = match &payload {
                        WorkspacePanelPayload::Session(session_id)
                        | WorkspacePanelPayload::Subagents(session_id)
                        | WorkspacePanelPayload::Agent { session_id, .. }
                            if !(context.session_available)(session_id) =>
                        {
                            Some(UnavailableResourceReason::MissingSession)
                        }
                        WorkspacePanelPayload::File(path) => match context.resolver {
                            Some(resolver) => match resolver.restored_path_status(path) {
                                Ok(RestoredPathStatus::File) => None,
                                Ok(RestoredPathStatus::Missing) => {
                                    Some(UnavailableResourceReason::MissingFile)
                                }
                                Ok(RestoredPathStatus::Directory) => {
                                    Some(UnavailableResourceReason::FileIsNotRegular)
                                }
                                Err(_) => {
                                    return Err(WorkspaceRestoreError::PathEscapesWorkspace(
                                        path.clone(),
                                    ));
                                }
                            },
                            None => None,
                        },
                        _ => None,
                    };
                    if let Some(reason) = reason {
                        context.tabs.push(RestoredTabDescriptor::Unavailable(
                            UnavailableResourceDescriptor {
                                tab_key: Some(key),
                                original_panel: node.clone(),
                                reason,
                            },
                        ));
                    } else {
                        context.tabs.push(RestoredTabDescriptor::Available(key));
                    }
                }
                DecodedPanelPayload::Unknown { kind, raw } => {
                    if let (Some(resolver), Some(path)) =
                        (context.resolver, raw.get("path").and_then(Value::as_str))
                    {
                        let path = WorkspaceFileId::new(path).map_err(|error| {
                            WorkspaceRestoreError::InvalidPanelPayload(error.to_string())
                        })?;
                        resolver
                            .restored_path_status(&path)
                            .map_err(|_| WorkspaceRestoreError::PathEscapesWorkspace(path))?;
                    }
                    context.tabs.push(RestoredTabDescriptor::Unavailable(
                        UnavailableResourceDescriptor {
                            tab_key: None,
                            original_panel: node.clone(),
                            reason: UnavailableResourceReason::UnknownPanel {
                                panel_name: node.panel_name.clone(),
                                kind,
                            },
                        },
                    ));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use std::collections::HashMap;
    use tempfile::{TempDir, tempdir};

    use super::*;
    use crate::workspaces::registry::{OpenTabRegistry, OpenTabResult};

    /// Scripted results exercise restore behavior without duplicating path security.
    #[derive(Clone, Debug)]
    struct FakeResolver {
        id: WorkspaceId,
        root: PathBuf,
        statuses: HashMap<PathBuf, RestoredPathStatus>,
        canonical: HashMap<PathBuf, PathBuf>,
        denied: HashSet<PathBuf>,
    }

    impl FakeResolver {
        fn new(root: &Path) -> Self {
            Self {
                id: WorkspaceId::new(),
                root: root.canonicalize().unwrap(),
                statuses: HashMap::new(),
                canonical: HashMap::new(),
                denied: HashSet::new(),
            }
        }

        fn with_status(mut self, path: &str, status: RestoredPathStatus) -> Self {
            self.statuses.insert(PathBuf::from(path), status);
            self
        }

        fn with_alias(mut self, path: &str, canonical: &str) -> Self {
            self.canonical
                .insert(PathBuf::from(path), PathBuf::from(canonical));
            self
        }

        fn with_denied(mut self, path: &str) -> Self {
            self.denied.insert(PathBuf::from(path));
            self
        }
    }

    impl WorkspaceRestoreResolver for FakeResolver {
        fn workspace_root(&self) -> &Path {
            &self.root
        }

        fn workspace_identity(&self) -> Result<WorkspaceId, IdentityError> {
            Ok(self.id.clone())
        }

        fn canonical_file_identity(
            &self,
            path: &WorkspaceFileId,
        ) -> Result<WorkspaceFileId, RestorePathError> {
            if self.denied.contains(path.as_path()) {
                return Err(RestorePathError::Denied);
            }
            if self.statuses.get(path.as_path()) == Some(&RestoredPathStatus::Directory) {
                return Err(RestorePathError::Unreadable(
                    "workspace file path points to a directory".into(),
                ));
            }
            match self.canonical.get(path.as_path()) {
                Some(target) => WorkspaceFileId::new(target).map_err(|_| RestorePathError::Denied),
                None => Ok(path.clone()),
            }
        }

        fn restored_path_status(
            &self,
            path: &WorkspaceFileId,
        ) -> Result<RestoredPathStatus, RestorePathError> {
            if self.denied.contains(path.as_path()) {
                return Err(RestorePathError::Denied);
            }
            Ok(self
                .statuses
                .get(path.as_path())
                .copied()
                .unwrap_or(RestoredPathStatus::Missing))
        }
    }

    fn resolver(directory: &TempDir) -> FakeResolver {
        FakeResolver::new(directory.path())
    }

    fn tabs(children: Vec<PanelSnapshot>, active_index: usize) -> PanelSnapshot {
        PanelSnapshot {
            panel_name: TAB_PANEL_NAME.into(),
            children,
            info: PanelSnapshotInfo::Tabs { active_index },
        }
    }

    fn snapshot(resolver: &FakeResolver, children: Vec<PanelSnapshot>) -> WorkspaceSnapshot {
        let mut state = WorkspaceSnapshot::empty(resolver).unwrap();
        state.dock.center.children = vec![tabs(children, 0)];
        state.dock.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![400.0],
            axis: 0,
        };
        state
    }

    #[test]
    fn identities_are_stable_and_paths_are_normalized() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        assert_eq!(
            WorkspaceSnapshot::empty(&resolver).unwrap().workspace_id,
            resolver.workspace_identity().unwrap()
        );
        assert_eq!(
            WorkspaceFileId::new("src/./main.rs").unwrap(),
            WorkspaceFileId::new("src/main.rs").unwrap()
        );
        assert!(WorkspaceId::new() != WorkspaceId::new());
        assert!(WorkspaceFileId::new("../outside").is_err());
        assert!(WorkspaceFileId::new("/absolute").is_err());
    }

    #[test]
    fn project_identity_survives_a_missing_root() {
        let directory = tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let missing = root.join("gone");

        assert_eq!(
            ProjectId::from_canonical_root(&root).unwrap().as_path(),
            root
        );
        assert_eq!(
            ProjectId::from_canonical_root(&missing),
            Err(IdentityError::WorkspaceRootNotCanonical)
        );
        std::fs::write(root.join("regular.txt"), "content").unwrap();
        assert_eq!(
            ProjectId::from_canonical_root(&root.join("regular.txt")),
            Err(IdentityError::WorkspaceRootNotCanonical)
        );

        // A persisted identity is structural, so a missing root still loads.
        let persisted = ProjectId::from_persisted_path(&missing).unwrap();
        assert_eq!(persisted.as_path(), missing.as_path());
        let encoded = serde_json::to_string(missing.to_str().unwrap()).unwrap();
        assert_eq!(
            serde_json::from_str::<ProjectId>(&encoded).unwrap(),
            persisted
        );

        assert!(ProjectId::from_persisted_path(Path::new("relative/root")).is_err());
        assert!(ProjectId::from_persisted_path(&root.join("..")).is_err());
        assert!(serde_json::from_str::<ProjectId>("\"relative/root\"").is_err());
        assert!(serde_json::from_str::<ProjectId>("\"/nested/../root\"").is_err());
    }

    #[test]
    fn workset_id_round_trips_and_snapshot_checks_id_and_root_independently() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let mut snapshot = WorkspaceSnapshot::empty(&resolver).unwrap();
        let encoded = serde_json::to_string(&snapshot.workspace_id).unwrap();
        assert_eq!(
            serde_json::from_str::<WorkspaceId>(&encoded).unwrap(),
            snapshot.workspace_id
        );
        assert!(WorkspaceId::parse(" ").is_err());
        assert!(WorkspaceId::parse("x".repeat(129)).is_err());
        assert!(
            WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &resolver, |_| true).is_ok()
        );
        snapshot.workspace_id = WorkspaceId::new();
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &resolver, |_| true),
            Err(WorkspaceRestoreError::WorkspaceIdentityMismatch)
        );
        snapshot.workspace_id = resolver.id.clone();
        snapshot.workspace_root = directory.path().join("elsewhere");
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &resolver, |_| true),
            Err(WorkspaceRestoreError::WorkspaceRootMismatch)
        );
    }

    #[test]
    fn registry_opens_once_and_focuses_existing_handle() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let key = WorkspaceTabKey::session(SessionId::new("session-1"));
        let mut registry = OpenTabRegistry::new(&resolver);
        assert!(matches!(
            registry.open_or_focus(key.clone(), |_| 41),
            Ok(OpenTabResult::Opened(41))
        ));
        assert!(matches!(
            registry.open_or_focus(key.clone(), |_| 99),
            Ok(OpenTabResult::FocusExisting(41))
        ));
        assert_eq!(registry.lookup(&key).unwrap(), Some(&41));
        assert_eq!(registry.unregister(&key).unwrap(), Some(41));
    }

    #[test]
    fn scripted_aliases_share_one_registry_and_restore_identity() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory).with_alias("alias/file.rs", "actual/file.rs");
        let mut registry = OpenTabRegistry::new(&resolver);
        let actual = WorkspaceTabKey::file(WorkspaceFileId::new("actual/file.rs").unwrap());

        assert!(matches!(
            registry.open_or_focus(
                WorkspaceTabKey::file(WorkspaceFileId::new("alias/file.rs").unwrap()),
                |_| 41
            ),
            Ok(OpenTabResult::Opened(41))
        ));
        assert!(matches!(
            registry.open_or_focus(actual.clone(), |_| 99),
            Ok(OpenTabResult::FocusExisting(41))
        ));
        assert_eq!(registry.lookup(&actual).unwrap(), Some(&41));
        assert_eq!(registry.len(), 1);

        // The same alias identity drives restore validation.
        let state = snapshot(
            &resolver,
            vec![
                encode_panel_snapshot(&WorkspacePanelPayload::File(
                    WorkspaceFileId::new("alias/file.rs").unwrap(),
                )),
                encode_panel_snapshot(&WorkspacePanelPayload::File(
                    WorkspaceFileId::new("actual/file.rs").unwrap(),
                )),
            ],
        );
        assert!(matches!(
            WorkspaceSnapshotAdapter::validate_for_restore(&state, &resolver, |_| true),
            Err(WorkspaceRestoreError::DuplicateLogicalTab(_))
        ));
    }

    #[test]
    fn scripted_denial_is_reported_as_an_escaping_path() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory).with_denied("escape/missing.rs");
        let path = WorkspaceFileId::new("escape/missing.rs").unwrap();
        let mut state = snapshot(
            &resolver,
            vec![encode_panel_snapshot(&WorkspacePanelPayload::File(
                path.clone(),
            ))],
        );
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_for_restore(&state, &resolver, |_| true),
            Err(WorkspaceRestoreError::PathEscapesWorkspace(path.clone()))
        );
        state.dock = empty_dock_state();
        state.expanded_paths.push(path.clone());
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_for_restore(&state, &resolver, |_| true),
            Err(WorkspaceRestoreError::InvalidExpandedPath(path))
        );
    }

    #[test]
    fn panel_payloads_round_trip_and_unknown_kinds_remain_describable() {
        let payload =
            WorkspacePanelPayload::File(WorkspaceFileId::new("src/workspace_state.rs").unwrap());
        assert_eq!(
            decode_panel_payload(&encode_panel_payload(&payload)).unwrap(),
            DecodedPanelPayload::Known(payload)
        );
        assert!(matches!(
            decode_panel_payload(&json!({"kind": "future", "id": "1"})).unwrap(),
            DecodedPanelPayload::Unknown { kind, .. } if kind == "future"
        ));
        assert!(decode_panel_payload(&json!({"kind": "file", "path": "../bad"})).is_err());
        assert!(decode_panel_payload(&json!({"kind": "future", "unsaved": "secret"})).is_err());
    }

    #[test]
    fn dock_state_round_trips_and_reports_missing_resources() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory)
            .with_status("src", RestoredPathStatus::Directory)
            .with_status("src/main.rs", RestoredPathStatus::File);
        let mut state = snapshot(
            &resolver,
            vec![
                encode_panel_snapshot(&WorkspacePanelPayload::Session(SessionId::new("missing"))),
                encode_panel_snapshot(&WorkspacePanelPayload::File(
                    WorkspaceFileId::new("src/main.rs").unwrap(),
                )),
                encode_panel_snapshot(&WorkspacePanelPayload::File(
                    WorkspaceFileId::new("src/missing.rs").unwrap(),
                )),
            ],
        );
        state.dock.center.children[0].info = PanelSnapshotInfo::Tabs { active_index: 2 };
        state.navigator_mode = NavigatorMode::Files;
        state.navigator_width = 360.0;
        state
            .expanded_paths
            .push(WorkspaceFileId::new("src").unwrap());
        let encoded = serde_json::to_vec(&state).unwrap();
        let decoded: WorkspaceSnapshot = serde_json::from_slice(&encoded).unwrap();
        let validated =
            WorkspaceSnapshotAdapter::validate_for_restore(&decoded, &resolver, |_| false).unwrap();
        assert_eq!(validated.tabs().len(), 3);
        assert!(matches!(
            validated.tabs()[0],
            RestoredTabDescriptor::Unavailable(_)
        ));
        assert!(matches!(
            validated.tabs()[1],
            RestoredTabDescriptor::Available(_)
        ));
        assert!(matches!(
            validated.tabs()[2],
            RestoredTabDescriptor::Unavailable(_)
        ));
        let PanelSnapshotInfo::Tabs { active_index } =
            &validated.snapshot().dock.center.children[0].info
        else {
            panic!("expected restored tab group");
        };
        assert_eq!(*active_index, 2);
        assert_eq!(validated.snapshot().navigator_mode, NavigatorMode::Files);
        assert_eq!(validated.snapshot().navigator_width, 360.0);
        assert_eq!(validated.snapshot().expanded_paths.len(), 1);
        let keys: Vec<_> = validated
            .tabs()
            .iter()
            .map(|tab| match tab {
                RestoredTabDescriptor::Available(key) => Some(key.clone()),
                RestoredTabDescriptor::Unavailable(descriptor) => descriptor.tab_key.clone(),
            })
            .collect();
        assert!(matches!(keys[0], Some(WorkspaceTabKey::Session { .. })));
        assert!(matches!(keys[1], Some(WorkspaceTabKey::File { .. })));
    }

    #[test]
    fn unknown_future_panel_becomes_an_unavailable_descriptor() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let future = PanelSnapshot {
            panel_name: "FuturePanel".into(),
            children: Vec::new(),
            info: PanelSnapshotInfo::Panel(json!({"kind": "future_resource", "id": "42"})),
        };
        let state = snapshot(&resolver, vec![future.clone()]);
        let validated =
            WorkspaceSnapshotAdapter::validate_for_restore(&state, &resolver, |_| true).unwrap();
        assert_eq!(
            validated.tabs(),
            &[RestoredTabDescriptor::Unavailable(
                UnavailableResourceDescriptor {
                    tab_key: None,
                    original_panel: future,
                    reason: UnavailableResourceReason::UnknownPanel {
                        panel_name: "FuturePanel".into(),
                        kind: "future_resource".into(),
                    },
                }
            )]
        );
    }

    #[test]
    fn duplicate_logical_tabs_are_rejected_before_dock_load() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let panel = encode_panel_snapshot(&WorkspacePanelPayload::Session(SessionId::new("same")));
        let state = snapshot(&resolver, vec![panel.clone(), panel]);
        assert!(matches!(
            WorkspaceSnapshotAdapter::validate_for_restore(&state, &resolver, |_| true),
            Err(WorkspaceRestoreError::DuplicateLogicalTab(_))
        ));
    }

    #[test]
    fn invalid_layout_and_escaping_paths_are_rejected() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let mut state = snapshot(&resolver, Vec::new());
        state.dock.center.children[0] = tabs(Vec::new(), 1);
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_for_restore(&state, &resolver, |_| true),
            Err(WorkspaceRestoreError::InvalidTabs)
        );

        let raw = serde_json::to_value(WorkspaceSnapshot::empty(&resolver).unwrap()).unwrap();
        let mut raw = raw.as_object().unwrap().clone();
        raw.insert("expandedPaths".into(), json!(["../outside"]));
        assert!(serde_json::from_value::<WorkspaceSnapshot>(Value::Object(raw)).is_err());
    }

    #[test]
    fn invalid_dock_version_and_invalid_split_sizes_are_rejected() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let mut state = WorkspaceSnapshot::empty(&resolver).unwrap();
        state.dock.version = None;
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_structure(&state),
            Err(WorkspaceRestoreError::UnsupportedDockVersion(None))
        );

        state.dock.version = Some(DOCK_STATE_VERSION);
        state.dock.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![200.0],
            axis: 0,
        };
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_structure(&state),
            Err(WorkspaceRestoreError::InvalidStack)
        );
    }

    #[test]
    fn session_workspace_state_round_trips_and_requires_an_open_tab() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let session = SessionId::new("restored");
        let mut state = snapshot(
            &resolver,
            vec![encode_panel_snapshot(&WorkspacePanelPayload::Session(
                session.clone(),
            ))],
        );
        let saved = SessionWorkspaceState {
            history: SessionHistoryState::Unknown,
            name: Some("Saved name".into()),
            prompt_draft: "half a prompt".into(),
            model: Some(SessionModelState {
                provider: "p".into(),
                id: "m".into(),
                name: "Model".into(),
                reasoning: true,
            }),
            thinking_level: Some(ThinkingLevel::High),
        };
        state.sessions.insert(session.clone(), saved.clone());
        let encoded = serde_json::to_value(&state).unwrap();
        assert_eq!(
            encoded["sessions"]["restored"]["promptDraft"],
            "half a prompt"
        );
        assert_eq!(encoded["sessions"]["restored"]["thinkingLevel"], "high");
        assert_eq!(encoded["sessions"]["restored"]["model"]["modelId"], "m");
        let decoded: WorkspaceSnapshot = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.sessions.get(&session), Some(&saved));
        assert!(
            WorkspaceSnapshotAdapter::validate_for_restore(&decoded, &resolver, |_| true).is_ok()
        );

        // The nested record rejects an unknown extra field.
        let mut raw = serde_json::to_value(&state).unwrap();
        raw["sessions"]["restored"]["extra"] = json!(true);
        assert!(serde_json::from_value::<WorkspaceSnapshot>(raw).is_err());

        // A record whose session leaf is not open in the dock is rejected.
        let mut orphan = state.clone();
        orphan.sessions.clear();
        orphan
            .sessions
            .insert(SessionId::new("closed"), saved.clone());
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_structure(&orphan),
            Err(WorkspaceRestoreError::SessionStateWithoutTab(
                SessionId::new("closed")
            ))
        );

        // A malformed bounded field is rejected.
        let mut invalid = state;
        invalid.sessions.insert(
            session.clone(),
            SessionWorkspaceState {
                name: Some("bad\nname".into()),
                ..saved
            },
        );
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_structure(&invalid),
            Err(WorkspaceRestoreError::InvalidSessionState(session))
        );
    }

    #[test]
    fn empty_root_is_a_valid_dock_snapshot() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let state = WorkspaceSnapshot::empty(&resolver).unwrap();
        let validated =
            WorkspaceSnapshotAdapter::validate_for_restore(&state, &resolver, |_| true).unwrap();
        assert!(validated.tabs().is_empty());
    }

    #[test]
    fn session_history_provenance_reads_legacy_and_validates_saved_paths() {
        let legacy: SessionWorkspaceState =
            serde_json::from_value(json!({"promptDraft":"legacy"})).unwrap();
        assert_eq!(legacy.history, super::SessionHistoryState::Unknown);
        assert!(
            serde_json::to_value(&legacy)
                .unwrap()
                .get("history")
                .is_none()
        );
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let id = SessionId::new("known");
        for history in [
            super::SessionHistoryState::Pathless,
            super::SessionHistoryState::Saved(directory.path().join("missing.jsonl")),
        ] {
            let saved = SessionWorkspaceState {
                history,
                ..Default::default()
            };
            assert_eq!(
                serde_json::from_value::<SessionWorkspaceState>(
                    serde_json::to_value(&saved).unwrap()
                )
                .unwrap(),
                saved
            );
            let mut state = snapshot(
                &resolver,
                vec![encode_panel_snapshot(&WorkspacePanelPayload::Session(
                    id.clone(),
                ))],
            );
            state.sessions.insert(id.clone(), saved);
            assert!(WorkspaceSnapshotAdapter::validate_structure(&state).is_ok());
        }
        for path in [
            super::PathBuf::from("relative.jsonl"),
            super::PathBuf::from(""),
            super::PathBuf::from("/bad\npath"),
        ] {
            let mut state = snapshot(
                &resolver,
                vec![encode_panel_snapshot(&WorkspacePanelPayload::Session(
                    id.clone(),
                ))],
            );
            state.sessions.insert(
                id.clone(),
                SessionWorkspaceState {
                    history: super::SessionHistoryState::Saved(path),
                    ..Default::default()
                },
            );
            assert_eq!(
                WorkspaceSnapshotAdapter::validate_structure(&state),
                Err(WorkspaceRestoreError::InvalidSessionState(id.clone()))
            );
        }
    }

    #[test]
    fn missing_subagent_owner_prunes_its_group_and_preserves_legacy_active_tab() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let missing = SessionId::new("missing-agent-owner");
        let session =
            encode_panel_snapshot(&WorkspacePanelPayload::Session(SessionId::new("keep")));
        let terminal = encode_panel_snapshot(&WorkspacePanelPayload::Terminal(
            crate::domain::workspace::WorkspaceTerminalId::parse("keep-terminal").unwrap(),
        ));
        let auxiliary = encode_panel_snapshot(&WorkspacePanelPayload::Subagents(missing.clone()));
        let mut state = snapshot(&resolver, vec![session.clone(), terminal.clone()]);
        state.dock.center.children[0].info = PanelSnapshotInfo::Tabs { active_index: 1 };
        state.dock.center.children.push(tabs(vec![auxiliary], 0));
        state.dock.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![640., 320.],
            axis: 0,
        };
        state
            .sessions
            .insert(missing.clone(), SessionWorkspaceState::default());
        let before = state.clone();
        let validated =
            WorkspaceSnapshotAdapter::validate_for_restore(&state, &resolver, |id| id != &missing)
                .unwrap();
        assert_eq!(state, before);
        assert_eq!(validated.snapshot().dock.center.children.len(), 1);
        assert_eq!(
            validated.snapshot().dock.center.children[0].children,
            vec![session, terminal]
        );
        assert_eq!(
            validated.snapshot().dock.center.children[0].info,
            PanelSnapshotInfo::Tabs { active_index: 1 }
        );
        assert_eq!(
            validated.snapshot().dock.center.info,
            PanelSnapshotInfo::Stack {
                sizes: vec![640.],
                axis: 0
            }
        );
        assert!(!validated.snapshot().sessions.contains_key(&missing));
        assert_eq!(validated.tabs().len(), 2);
    }

    #[test]
    fn subagent_only_dock_retains_headless_owner_state_and_round_trips_identity() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let owner = SessionId::new("headless-owner");
        let mut state = snapshot(
            &resolver,
            vec![encode_panel_snapshot(&WorkspacePanelPayload::Subagents(
                owner.clone(),
            ))],
        );
        state.sessions.insert(
            owner.clone(),
            SessionWorkspaceState {
                prompt_draft: "retained draft".into(),
                ..Default::default()
            },
        );
        let wire = serde_json::to_value(&state).unwrap();
        assert_eq!(
            wire["dock"]["center"]["children"][0]["children"][0]["info"]["panel"],
            json!({"kind":"subagents", "sessionId":"headless-owner"})
        );
        let decoded: WorkspaceSnapshot = serde_json::from_value(wire).unwrap();
        let validated =
            WorkspaceSnapshotAdapter::validate_for_restore(&decoded, &resolver, |_| true).unwrap();
        assert_eq!(validated.snapshot(), &state);
        assert_eq!(
            validated.tabs(),
            &[RestoredTabDescriptor::Available(
                WorkspaceTabKey::subagents(owner)
            )]
        );
    }
    #[test]
    fn workspace_browser_restores_without_any_session_and_is_never_pruned() {
        let directory = tempdir().unwrap();
        let resolver = resolver(&directory);
        let panel = encode_panel_snapshot(&WorkspacePanelPayload::SubagentsBrowser);
        let state = snapshot(&resolver, vec![panel.clone()]);
        let wire = serde_json::to_value(&state).unwrap();
        assert_eq!(
            wire["dock"]["center"]["children"][0]["children"][0]["info"]["panel"],
            json!({"kind":"subagents_browser"})
        );
        let decoded: WorkspaceSnapshot = serde_json::from_value(wire).unwrap();
        let validated =
            WorkspaceSnapshotAdapter::validate_for_restore(&decoded, &resolver, |_| false).unwrap();
        assert_eq!(
            validated.tabs(),
            &[RestoredTabDescriptor::Available(
                WorkspaceTabKey::SubagentsBrowser
            )]
        );
        assert_eq!(validated.snapshot(), &state);
        assert!(validated.snapshot().sessions.is_empty());
        let mut pruned = state.dock.clone();
        prune_subagent_panels(&mut pruned, |_| false);
        assert_eq!(pruned, state.dock);
        let duplicate = snapshot(&resolver, vec![panel.clone(), panel]);
        assert!(matches!(
            WorkspaceSnapshotAdapter::validate_structure(&duplicate),
            Err(WorkspaceRestoreError::DuplicateLogicalTab(
                WorkspaceTabKey::SubagentsBrowser
            ))
        ));
    }
}
