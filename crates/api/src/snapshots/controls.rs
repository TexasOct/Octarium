//! Backend-owned composer slots. Clients render these descriptions and return
//! the advertised actions unchanged; neither labels nor picker values are IDs.
use std::sync::Arc;

use octarium_domain::workspace::ProjectId;

use crate::commands::SettingsIntent;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SettingsControls {
    pub agent: Option<SettingControl>,
    pub model: Option<SettingControl>,
    pub thinking: Option<SettingControl>,
    pub options: Option<SettingControl>,
    pub connect: Option<SettingConnection>,
    pub refresh: Option<SettingsIntent>,
    pub retry: Option<SettingConnection>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SettingConnection {
    pub action: SettingAction,
    pub enabled: bool,
    pub loading: bool,
    pub error: Option<String>,
}
impl SettingConnection {
    pub fn new(action: SettingAction, enabled: bool, loading: bool, error: Option<String>) -> Self {
        Self {
            action,
            enabled,
            loading,
            error,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SettingControl {
    pub value: String,
    pub description: Option<String>,
    pub enabled: bool,
    pub loading: bool,
    pub error: Option<String>,
    /// Snapshot clones share the advertised choices and their action payloads.
    pub choices: Arc<[SettingChoice]>,
}
impl SettingControl {
    pub fn new(value: impl Into<String>, enabled: bool, choices: Vec<SettingChoice>) -> Self {
        Self {
            value: value.into(),
            enabled,
            choices: choices.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SettingChoice {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    /// Supporting text and hover-only explanations have distinct layout roles.
    pub tooltip: Option<String>,
    pub aria_label: Option<String>,
    pub group: Option<String>,
    pub selected: bool,
    pub enabled: bool,
    pub action: SettingAction,
}
impl SettingChoice {
    pub fn new(id: impl Into<String>, label: impl Into<String>, action: SettingAction) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            action,
            description: None,
            tooltip: None,
            aria_label: None,
            group: None,
            selected: false,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SettingAction {
    Settings(SettingsIntent),
    EnsureRuntime {
        session: crate::identity::SessionKey,
    },
    /// The source session remains immutable. Only a confirmed preference receipt
    /// permits the client to ask its dock host for a distinct session.
    NewAgentSession {
        project: ProjectId,
        agent: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::ModelChoice;

    #[test]
    fn control_clones_share_choices_without_hiding_selection_changes() {
        let choice = SettingChoice::new(
            "model-id",
            "Model",
            SettingAction::Settings(SettingsIntent::Model(ModelChoice::new("p", "m"))),
        );
        let control = SettingControl::new("Model", true, vec![choice.clone()]);
        let mut pending = control.clone();
        pending.loading = true;
        assert!(Arc::ptr_eq(&control.choices, &pending.choices));
        assert_ne!(control, pending);

        let rebuilt = SettingControl::new("Model", true, vec![choice.clone()]);
        assert_eq!(control, rebuilt);

        let mut selected = choice;
        selected.selected = true;
        let updated = SettingControl::new("Model", true, vec![selected]);
        assert_ne!(control, updated);
        assert!(!control.choices[0].selected);
    }
}
