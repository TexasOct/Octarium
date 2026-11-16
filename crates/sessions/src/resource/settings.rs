//! Confirmed runtime selection is independent of recorded history markers.
use std::time::Instant;

use octarium_agent_protocol::{
    AvailableModel, ModelIdentity, RecordedSelection, SessionSelection as SelectionSnapshot,
    ThinkingLevel,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsIntent {
    Refresh,
    Model(ModelIdentity),
    Thinking(ThinkingLevel),
    Retry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsStage {
    Loading,
    Setting,
    Synchronizing,
}

#[derive(Clone, Debug)]
pub struct SettingsOperation {
    pub stage: SettingsStage,
    pub deadline: Instant,
    pub state_done: bool,
    pub levels_done: bool,
    pub history_done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsFailureKind {
    Read,
    Rejected,
    Sync,
    UnknownOutcome,
    Busy,
}

#[derive(Clone, Debug)]
pub struct SettingsFailure {
    pub kind: SettingsFailureKind,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct DeferredSettingsRead {
    pub lease: octarium_api::identity::RuntimeLease,
    pub context: u64,
    pub deadline: Instant,
    pub command: octarium_agent_protocol::SessionIntent,
    pub bootstrap: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SessionSettings {
    pub bootstrap_read: Option<(u64, u64, String)>,
    pub unsent_reads: Vec<DeferredSettingsRead>,
    pub context: u64,
    pub confirmed: Option<SelectionSnapshot>,
    pub runtime_confirmed: bool,
    /// Only a fully settled correlated selection/levels operation (and history
    /// when attachment explicitly requires it) sets
    /// this generation-local admission fact. Notifications never do.
    pub synchronized: bool,
    /// Transient tab choices. Only correlated runtime reads confirm a runtime.
    pub local: Option<SelectionSnapshot>,
    pub local_explicit: bool,
    pub recorded: Option<RecordedSelection>,
    pub local_capabilities: Vec<octarium_agent_protocol::ModelCapabilities>,
    pub local_default: Option<octarium_agent_protocol::ModelDefaults>,
    pub models: Vec<AvailableModel>,
    pub levels: Vec<ThinkingLevel>,
    pub levels_model: Option<ModelIdentity>,
    pub operation: Option<SettingsOperation>,
    pub failure: Option<SettingsFailure>,
    /// Only the explicitly requested recovery of this exact settings context
    /// may clear a settled uncertain setter outcome.
    pub(crate) recovery_context: Option<u64>,
    pub catalog_loading: bool,
    pub catalog_error: Option<String>,
    pub catalog_loaded: bool,
}

impl SessionSettings {
    pub fn displayed(&self) -> Option<&SelectionSnapshot> {
        if self.runtime_confirmed {
            self.confirmed.as_ref()
        } else {
            self.local.as_ref()
        }
    }

    pub fn recorded_model(&self) -> Option<&ModelIdentity> {
        octarium_agent_protocol::ModelCatalog::recorded_identity(
            &self.local_capabilities,
            self.recorded.as_ref(),
        )
    }

    pub fn startup_selection(&self) -> RecordedSelection {
        // Session-only observations are not an offline launch selection. Their
        // opaque values must be rediscovered in a new connection, never replayed.
        if self
            .displayed()
            .is_some_and(|selection| selection.settings.is_some())
        {
            return RecordedSelection::default();
        }
        if let Some(displayed) = self.displayed() {
            return RecordedSelection {
                model: displayed.model.as_ref().map(AvailableModel::identity),
                thinking: displayed.thinking_level.clone(),
                ..RecordedSelection::default()
            };
        }
        if self.catalog_error.is_some() {
            // Without catalog facts, the agent must resolve saved virtual routing and
            // fallback parameters when it opens the actual runtime.
            return RecordedSelection::default();
        }
        self.recorded.clone().unwrap_or_default()
    }

    pub fn sync_local_levels(&mut self) {
        let model = self
            .local
            .as_ref()
            .and_then(|s| s.model.as_ref())
            .map(AvailableModel::identity);
        self.levels = self
            .local_capabilities
            .iter()
            .find(|c| Some(&c.model) == model.as_ref())
            .map(|c| c.levels.clone())
            .unwrap_or_default();
        self.levels_model = model;
    }

    pub fn begin(&mut self, stage: SettingsStage, now: Instant) -> u64 {
        self.bootstrap_read = None;
        self.unsent_reads.clear();
        self.context = self.context.wrapping_add(1).max(1);
        if !self.uncertain() {
            self.failure = None;
        }
        self.recovery_context = None;
        self.operation = Some(SettingsOperation {
            stage,
            deadline: now + std::time::Duration::from_secs(30),
            state_done: false,
            levels_done: false,
            // History has its own read lane. Attachment bootstrap explicitly
            // opts into its first-history fence; ordinary settings never do.
            history_done: true,
        });
        self.context
    }
    pub fn fail(&mut self, kind: SettingsFailureKind, detail: impl Into<String>) {
        self.bootstrap_read = None;
        self.unsent_reads.clear();
        self.operation = None;
        self.catalog_loading = false;
        self.recovery_context = None;
        self.synchronized = false;
        if !self.uncertain() {
            self.failure = Some(SettingsFailure {
                kind,
                detail: detail.into(),
            });
        }
    }
    pub fn uncertain(&self) -> bool {
        self.failure.as_ref().is_some_and(|failure| {
            matches!(
                failure.kind,
                SettingsFailureKind::Sync | SettingsFailureKind::UnknownOutcome
            )
        })
    }
    pub fn arm_explicit_recovery(&mut self) {
        if self.uncertain() && self.operation.is_some() {
            self.recovery_context = Some(self.context);
        }
    }
    pub fn finish_explicit_recovery(&mut self) {
        if self.recovery_context == Some(self.context)
            && self
                .confirmed
                .as_ref()
                .and_then(|selection| selection.settings.as_ref())
                .is_none_or(|facts| facts.can_resolve_uncertainty)
        {
            self.failure = None;
            self.recovery_context = None;
        }
    }
    pub fn finish_if_ready(&mut self) {
        if self
            .operation
            .as_ref()
            .is_some_and(|op| op.state_done && op.levels_done && op.history_done)
        {
            self.finish_explicit_recovery();
            self.synchronized = self.runtime_confirmed && self.failure.is_none();
            self.operation = None;
            self.bootstrap_read = None;
            self.unsent_reads.clear();
        }
    }
    /// Revisions are scoped to the currently confirmed runtime. Equal snapshots
    /// are harmless for correlated reads; unsolicited duplicates are ignored.
    pub fn accepts_selection(&self, selection: &SelectionSnapshot, unsolicited: bool) -> bool {
        if !self.runtime_confirmed {
            return true;
        }
        match (
            self.confirmed
                .as_ref()
                .and_then(|current| current.settings.as_ref()),
            selection.settings.as_ref(),
        ) {
            (Some(current), Some(next)) => {
                next.revision > current.revision
                    || (!unsolicited && next.revision == current.revision)
            }
            (Some(_), None) => false,
            _ => true,
        }
    }

    /// Installs a single complete discovered observation. Does not acknowledge a
    /// command, finish an operation, infer idleness or discharge uncertainty.
    pub fn observe_selection(&mut self, selection: SelectionSnapshot) {
        if let Some(facts) = &selection.settings {
            self.models = facts.models.clone();
            self.levels = facts.thinking_levels.clone();
            self.levels_model = selection.model.as_ref().map(AvailableModel::identity);
            self.catalog_loaded = true;
            self.catalog_loading = false;
            self.catalog_error = None;
        }
        self.confirmed = Some(selection);
        self.runtime_confirmed = true;
        self.local_explicit = false;
    }

    pub fn invalidate_runtime(&mut self) {
        self.bootstrap_read = None;
        self.unsent_reads.clear();
        if self.runtime_confirmed {
            self.local = self.confirmed.clone();
            self.local_explicit = false;
        }
        self.runtime_confirmed = false;
        self.synchronized = false;
        if let Some(op) = &self.operation {
            let kind = match op.stage {
                SettingsStage::Setting => SettingsFailureKind::UnknownOutcome,
                SettingsStage::Synchronizing => SettingsFailureKind::Sync,
                SettingsStage::Loading => SettingsFailureKind::Read,
            };
            self.fail(kind, "Agent runtime ended");
        }
        self.context = self.context.wrapping_add(1).max(1);
        self.levels.clear();
        self.levels_model = None;
    }
}

#[cfg(test)]
mod tests;
