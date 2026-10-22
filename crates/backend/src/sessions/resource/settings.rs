//! Confirmed runtime selection is independent of recorded history markers.
use crate::pi::history::saved::RecordedSelection;
use crate::pi::protocol::{AvailableModel, ModelIdentity, SelectionSnapshot, ThinkingLevel};
use std::time::Instant;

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

#[derive(Clone, Debug, Default)]
pub struct SessionSettings {
    pub(crate) bootstrap_read: Option<(u64, u64, String)>,
    pub context: u64,
    pub confirmed: Option<SelectionSnapshot>,
    pub runtime_confirmed: bool,
    /// Transient tab choices. Only correlated runtime reads confirm a runtime.
    pub local: Option<SelectionSnapshot>,
    pub local_explicit: bool,
    pub recorded: Option<RecordedSelection>,
    pub local_capabilities: Vec<crate::pi::offline::ModelCapabilities>,
    pub local_default: Option<crate::pi::offline::OfflineDefault>,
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
        crate::pi::offline::OfflineSettings::recorded_identity(
            &self.local_capabilities,
            self.recorded.as_ref(),
        )
    }

    pub fn startup_selection(&self) -> RecordedSelection {
        if let Some(displayed) = self.displayed() {
            return RecordedSelection {
                model: displayed.model.as_ref().map(AvailableModel::identity),
                thinking: displayed.thinking_level.clone(),
                ..RecordedSelection::default()
            };
        }
        if self.catalog_error.is_some() {
            // Without catalog facts, Pi must resolve saved virtual routing and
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
            history_done: stage == SettingsStage::Loading,
        });
        self.context
    }
    pub fn fail(&mut self, kind: SettingsFailureKind, detail: impl Into<String>) {
        self.bootstrap_read = None;
        self.operation = None;
        self.catalog_loading = false;
        self.recovery_context = None;
        if !self.uncertain() {
            self.failure = Some(SettingsFailure {
                kind,
                detail: detail.into(),
            });
        }
    }
    pub(crate) fn uncertain(&self) -> bool {
        self.failure.as_ref().is_some_and(|failure| {
            matches!(
                failure.kind,
                SettingsFailureKind::Sync | SettingsFailureKind::UnknownOutcome
            )
        })
    }
    pub(crate) fn arm_explicit_recovery(&mut self) {
        if self.uncertain() && self.operation.is_some() {
            self.recovery_context = Some(self.context);
        }
    }
    pub(crate) fn finish_explicit_recovery(&mut self) {
        if self.recovery_context == Some(self.context) {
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
            self.operation = None;
            self.bootstrap_read = None;
        }
    }
    pub fn invalidate_runtime(&mut self) {
        self.bootstrap_read = None;
        if self.runtime_confirmed {
            self.local = self.confirmed.clone();
            self.local_explicit = false;
        }
        self.runtime_confirmed = false;
        if let Some(op) = &self.operation {
            let kind = match op.stage {
                SettingsStage::Setting => SettingsFailureKind::UnknownOutcome,
                SettingsStage::Synchronizing => SettingsFailureKind::Sync,
                SettingsStage::Loading => SettingsFailureKind::Read,
            };
            self.fail(kind, "Pi runtime ended");
        }
        self.context = self.context.wrapping_add(1).max(1);
        self.levels.clear();
        self.levels_model = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{SessionSettings, SettingsFailureKind, SettingsStage};
    use std::time::Instant;
    #[test]
    fn only_successful_explicit_current_context_recovers_uncertain_failure() {
        for kind in [
            SettingsFailureKind::Sync,
            SettingsFailureKind::UnknownOutcome,
        ] {
            let mut s = SessionSettings::default();
            s.fail(kind.clone(), "original accepted setter provenance");
            s.begin(SettingsStage::Synchronizing, Instant::now());
            s.arm_explicit_recovery();
            assert_eq!(s.failure.as_ref().unwrap().kind, kind);
            s.fail(SettingsFailureKind::Read, "failed recovery read");
            assert_eq!(
                s.failure.as_ref().unwrap().detail,
                "original accepted setter provenance"
            );
            // A background operation is not authorized to discharge recovery.
            s.begin(SettingsStage::Synchronizing, Instant::now());
            let op = s.operation.as_mut().unwrap();
            op.state_done = true;
            op.levels_done = true;
            op.history_done = true;
            s.finish_if_ready();
            assert!(s.uncertain());
            s.begin(SettingsStage::Synchronizing, Instant::now());
            s.arm_explicit_recovery();
            let op = s.operation.as_mut().unwrap();
            op.state_done = true;
            op.levels_done = true;
            s.finish_if_ready();
            assert!(s.uncertain());
            s.operation.as_mut().unwrap().history_done = true;
            s.finish_if_ready();
            assert!(s.failure.is_none());
            assert!(s.recovery_context.is_none());
        }
    }
    #[test]
    fn synchronization_accounts_for_all_three_outcomes_and_exit_is_honest() {
        let mut s = SessionSettings::default();
        let first = s.begin(SettingsStage::Synchronizing, Instant::now());
        let op = s.operation.as_mut().unwrap();
        op.state_done = true;
        op.history_done = true;
        s.finish_if_ready();
        assert!(s.operation.is_some());
        s.operation.as_mut().unwrap().levels_done = true;
        s.finish_if_ready();
        assert!(s.operation.is_none());
        assert!(s.begin(SettingsStage::Setting, Instant::now()) > first);
        s.runtime_confirmed = true;
        s.invalidate_runtime();
        assert!(!s.runtime_confirmed);
        assert!(s.operation.is_none());
        assert_eq!(s.failure.unwrap().kind, SettingsFailureKind::UnknownOutcome);
    }

    #[test]
    fn startup_keeps_the_resolved_snapshot_without_restoring_unavailable_recorded_fields() {
        let s = SessionSettings {
            recorded: Some(crate::pi::history::saved::RecordedSelection {
                model: Some(crate::pi::protocol::ModelIdentity {
                    provider: "removed".into(),
                    id: "old".into(),
                }),
                thinking: Some(crate::pi::protocol::ThinkingLevel::High),
                ..Default::default()
            }),
            local: Some(
                crate::pi::protocol::decode_selection(serde_json::json!({"sessionId":"s"}))
                    .unwrap(),
            ),
            ..Default::default()
        };
        let selected = s.startup_selection();
        assert!(selected.model.is_none());
        assert!(selected.thinking.is_none());
    }

    #[test]
    fn unreadable_catalog_leaves_saved_startup_resolution_to_pi() {
        let mut s = SessionSettings {
            recorded: Some(crate::pi::history::saved::RecordedSelection {
                model: Some(crate::pi::protocol::ModelIdentity {
                    provider: "physical".into(),
                    id: "answer".into(),
                }),
                preceding_model_change: Some(crate::pi::protocol::ModelIdentity {
                    provider: "router".into(),
                    id: "auto".into(),
                }),
                thinking: Some(crate::pi::protocol::ThinkingLevel::High),
                has_messages: true,
            }),
            catalog_error: Some("settings could not be read".into()),
            ..Default::default()
        };
        let selected = s.startup_selection();
        assert!(selected.model.is_none());
        assert!(selected.thinking.is_none());
        s.local = Some(crate::pi::protocol::decode_selection(serde_json::json!({
            "sessionId":"s","model":{"provider":"chosen","id":"local","name":"Local","reasoning":true},
            "thinkingLevel":"max"
        })).unwrap());
        let selected = s.startup_selection();
        assert_eq!(selected.model.unwrap().id, "local");
        assert_eq!(
            selected.thinking,
            Some(crate::pi::protocol::ThinkingLevel::Max)
        );
    }
}
