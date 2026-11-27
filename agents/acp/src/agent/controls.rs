//! Canonical session configuration. ACP IDs and category interpretation never
//! escape this module; all projections are derived from one full snapshot.
use octarium_agent_protocol::{
    AvailableModel, ModelIdentity, SessionSettingsFacts, ThinkingLevel,
    response::{AgentCommand, CommandInventory},
};
use octarium_domain::session::settings::{SessionOption, SessionOptionChange, SessionOptionChoice};

use crate::protocol::schema::v1 as acp;

pub(super) struct Controls {
    /// Model and command provenance of the product this session belongs to.
    provider: String,
    response: Option<acp::NewSessionResponse>,
    // Notifications may precede session/new. Install its baseline first, then
    // replay the latest accepted same-session snapshot; never lose early facts.
    early: Option<Vec<acp::SessionConfigOption>>,
    early_mode: Option<acp::SessionModeId>,
    mode_observation: u64,
    commands: CommandInventory,
    command_error: Option<String>,
    revision: u64,
}

pub(super) enum OptionChange {
    Configuration(acp::SessionConfigId, acp::SessionConfigOptionValue),
    Mode(acp::SessionModeId),
}

impl Controls {
    pub(super) fn new(provider: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            response: None,
            // Notifications may precede session/new. Install its baseline first,
            // then replay the latest accepted same-session snapshot.
            early: None,
            early_mode: None,
            mode_observation: 0,
            commands: CommandInventory::default(),
            command_error: None,
            revision: 0,
        }
    }

    pub(super) fn started(&mut self, response: acp::NewSessionResponse) {
        if self.response.is_some() {
            return;
        }
        self.response = Some(response);
        self.advance();
        if let Some(options) = self.early.take() {
            self.replace(options);
        }
        if let Some(mode) = self.early_mode.take() {
            self.mode_changed(mode);
        }
    }

    pub(super) fn update(&mut self, update: &acp::SessionUpdate) {
        match update {
            acp::SessionUpdate::ConfigOptionUpdate(update) => {
                self.replace(update.config_options.clone());
            }
            acp::SessionUpdate::AvailableCommandsUpdate(update) => {
                let revision = Some(self.commands.revision.unwrap_or(0).saturating_add(1));
                let inventory = CommandInventory {
                    revision,
                    commands: update
                        .available_commands
                        .iter()
                        .map(|command| AgentCommand {
                            name: command.name.clone(),
                            description: Some(command.description.clone()),
                            input_hint: command.input.as_ref().and_then(|input| match input {
                                acp::AvailableCommandInput::Unstructured(input) => {
                                    Some(input.hint.clone())
                                }
                                _ => None,
                            }),
                            source: self.provider.clone(),
                        })
                        .collect(),
                    ..CommandInventory::default()
                };
                self.command_error = None;
                self.commands = inventory.normalized().unwrap_or_else(|error| {
                    self.command_error = Some(error);
                    // A malformed replacement withdraws earlier authority; it
                    // must not keep a now-removed command actionable.
                    CommandInventory {
                        revision,
                        ..CommandInventory::default()
                    }
                });
                // Command discovery is independent of settings authority. A late
                // inventory notification must not invalidate an open selector.
            }
            acp::SessionUpdate::CurrentModeUpdate(update) => {
                self.mode_changed(update.current_mode_id.clone());
            }
            _ => {}
        }
    }

    pub(super) fn command_error(&self) -> Option<&str> {
        self.command_error.as_deref()
    }

    /// Adopt a setter's answer. The response is specified to carry the full
    /// option set; an agent that echoes none has not said the session lost its
    /// options, so the last snapshot stands until the update it owes arrives.
    pub(super) fn settle(&mut self, options: Vec<acp::SessionConfigOption>) {
        let had_options = self
            .response
            .as_ref()
            .and_then(|response| response.config_options.as_ref())
            .is_some_and(|options| !options.is_empty())
            || self
                .early
                .as_ref()
                .is_some_and(|options| !options.is_empty());
        if options.is_empty() && had_options {
            return;
        }
        self.replace(options);
    }

    pub(super) fn replace(&mut self, options: Vec<acp::SessionConfigOption>) {
        if let Some(response) = &mut self.response {
            if response.config_options.as_ref() == Some(&options) {
                return;
            }
            response.config_options = Some(options);
        } else {
            if self.early.as_ref() == Some(&options) {
                return;
            }
            self.early = Some(options);
        }
        self.advance();
    }

    fn advance(&mut self) {
        self.revision = self.revision.wrapping_add(1).max(1);
    }

    fn select(
        &self,
        category: acp::SessionConfigOptionCategory,
    ) -> Option<&acp::SessionConfigSelect> {
        self.response
            .as_ref()?
            .config_options
            .as_ref()?
            .iter()
            .find_map(|option| {
                if option.category.as_ref() != Some(&category) {
                    return None;
                }
                match &option.kind {
                    acp::SessionConfigKind::Select(select) => Some(select),
                    _ => None,
                }
            })
    }

    fn choices(select: &acp::SessionConfigSelect) -> Vec<&acp::SessionConfigSelectOption> {
        match &select.options {
            acp::SessionConfigSelectOptions::Ungrouped(options) => options.iter().collect(),
            acp::SessionConfigSelectOptions::Grouped(groups) => {
                groups.iter().flat_map(|group| &group.options).collect()
            }
            _ => Vec::new(),
        }
    }

    fn presentation(select: &acp::SessionConfigSelect) -> Vec<SessionOptionChoice> {
        match &select.options {
            acp::SessionConfigSelectOptions::Ungrouped(choices) => choices
                .iter()
                .map(|choice| {
                    SessionOptionChoice::new(choice.value.to_string(), choice.name.clone())
                        .with_details(choice.description.clone(), None)
                })
                .collect(),
            acp::SessionConfigSelectOptions::Grouped(groups) => groups
                .iter()
                .flat_map(|group| {
                    group.options.iter().map(|choice| {
                        SessionOptionChoice::new(choice.value.to_string(), choice.name.clone())
                            .with_details(choice.description.clone(), Some(group.name.clone()))
                    })
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn models(&self) -> Vec<AvailableModel> {
        let Some(select) = self.select(acp::SessionConfigOptionCategory::Model) else {
            return Vec::new();
        };
        Self::choices(select)
            .into_iter()
            .map(|option| AvailableModel {
                provider: self.provider.clone(),
                id: option.value.to_string(),
                name: option.name.clone(),
                // Reasoning advertisement is scoped to the selected model. Never
                // infer another model's reasoning from this session's current list.
                reasoning: option.value == select.current_value
                    && self
                        .select(acp::SessionConfigOptionCategory::ThoughtLevel)
                        .is_some(),
                metadata: Default::default(),
            })
            .collect()
    }

    pub(super) fn model(&self) -> Option<AvailableModel> {
        let select = self.select(acp::SessionConfigOptionCategory::Model)?;
        Some(
            self.models()
                .into_iter()
                .find(|model| model.id == select.current_value.to_string())
                .unwrap_or_else(|| AvailableModel {
                    provider: self.provider.clone(),
                    id: select.current_value.to_string(),
                    name: select.current_value.to_string(),
                    reasoning: self
                        .select(acp::SessionConfigOptionCategory::ThoughtLevel)
                        .is_some(),
                    metadata: Default::default(),
                }),
        )
    }

    pub(super) fn thinking(&self) -> Option<ThinkingLevel> {
        self.select(acp::SessionConfigOptionCategory::ThoughtLevel)
            .map(|select| ThinkingLevel::from(select.current_value.to_string()))
    }

    pub(super) fn levels(&self) -> Vec<ThinkingLevel> {
        self.select(acp::SessionConfigOptionCategory::ThoughtLevel)
            .map(|select| {
                Self::choices(select)
                    .into_iter()
                    .map(|option| ThinkingLevel::from(option.value.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn facts(&self) -> SessionSettingsFacts {
        SessionSettingsFacts::discovered(
            self.revision,
            self.models(),
            self.select(acp::SessionConfigOptionCategory::Model)
                .is_some(),
            self.select(acp::SessionConfigOptionCategory::ThoughtLevel)
                .is_some(),
        )
        .with_thinking_levels(self.levels())
        .with_choices(
            self.select(acp::SessionConfigOptionCategory::Model)
                .map(Self::presentation)
                .unwrap_or_default(),
            self.select(acp::SessionConfigOptionCategory::ThoughtLevel)
                .map(Self::presentation)
                .unwrap_or_default(),
        )
        .with_options(self.options())
    }

    pub(super) fn mode_observation(&self) -> u64 {
        self.mode_observation
    }

    pub(super) fn confirms_mode(&self, after: u64, mode: &acp::SessionModeId) -> bool {
        self.mode_observation > after
            && self.response.as_ref().is_some_and(|response| {
                response.config_options.is_none()
                    && response
                        .modes
                        .as_ref()
                        .is_some_and(|modes| &modes.current_mode_id == mode)
            })
    }

    pub(super) fn mode_changed(&mut self, mode: acp::SessionModeId) {
        self.mode_observation = self.mode_observation.saturating_add(1);
        let Some(response) = self.response.as_mut() else {
            self.early_mode = Some(mode);
            return;
        };
        // Config options supersede legacy modes, even if the list is empty.
        if response.config_options.is_some() {
            return;
        }
        if let Some(modes) = response.modes.as_mut() {
            if modes.current_mode_id == mode {
                return;
            }
            modes.current_mode_id = mode;
            self.advance();
        }
    }

    pub(super) fn options(&self) -> Vec<SessionOption> {
        let Some(response) = &self.response else {
            return Vec::new();
        };
        let Some(options) = &response.config_options else {
            return response
                .modes
                .as_ref()
                .map(|modes| {
                    vec![
                        SessionOption::new(
                            "mode",
                            "Mode",
                            modes.current_mode_id.to_string(),
                            modes
                                .available_modes
                                .iter()
                                .map(|mode| {
                                    SessionOptionChoice::new(mode.id.to_string(), mode.name.clone())
                                        .with_details(mode.description.clone(), None)
                                })
                                .collect(),
                        )
                        .with_details(None, Some("mode".into())),
                    ]
                })
                .unwrap_or_default();
        };
        options
            .iter()
            .filter_map(|option| {
                // Only the selected primary select belongs to the common toolbar.
                // Additional options in the same category remain independently usable.
                if let acp::SessionConfigKind::Select(select) = &option.kind
                    && [
                        acp::SessionConfigOptionCategory::Model,
                        acp::SessionConfigOptionCategory::ThoughtLevel,
                    ]
                    .into_iter()
                    .any(|category| {
                        self.select(category)
                            .is_some_and(|primary| std::ptr::eq(primary, select))
                    })
                {
                    return None;
                }
                let id = format!("config:{}", option.id);
                let projected = match &option.kind {
                    acp::SessionConfigKind::Select(select) => {
                        let choices = Self::presentation(select);
                        SessionOption::new(
                            id,
                            option.name.clone(),
                            select.current_value.to_string(),
                            choices,
                        )
                    }
                    acp::SessionConfigKind::Boolean(boolean) => {
                        SessionOption::boolean(id, option.name.clone(), boolean.current_value)
                    }
                    _ => return None,
                };
                let category = option.category.as_ref().and_then(|category| {
                    serde_json::to_value(category)
                        .ok()?
                        .as_str()
                        .map(str::to_owned)
                });
                Some(projected.with_details(option.description.clone(), category))
            })
            .collect()
    }

    pub(super) fn option_change(&self, change: &SessionOptionChange) -> Option<OptionChange> {
        if !self
            .options()
            .iter()
            .any(|option| option.id == change.id && option.accepts(&change.value))
        {
            return None;
        }
        if change.id == "mode" {
            return Some(OptionChange::Mode(acp::SessionModeId::new(
                change.value.clone(),
            )));
        }
        let id = change.id.strip_prefix("config:")?;
        let option = self
            .response
            .as_ref()?
            .config_options
            .as_ref()?
            .iter()
            .find(|option| option.id.0.as_ref() == id)?;
        let value = match &option.kind {
            acp::SessionConfigKind::Boolean(_) => {
                acp::SessionConfigOptionValue::boolean(change.value.parse().ok()?)
            }
            acp::SessionConfigKind::Select(_) => acp::SessionConfigOptionValue::value_id(
                acp::SessionConfigValueId::new(change.value.clone()),
            ),
            _ => return None,
        };
        Some(OptionChange::Configuration(option.id.clone(), value))
    }

    pub(super) fn commands(&self) -> CommandInventory {
        self.commands.clone()
    }

    pub(super) fn model_change(
        &self,
        model: &ModelIdentity,
    ) -> Option<(acp::SessionConfigId, acp::SessionConfigOptionValue)> {
        if model.provider != self.provider {
            return None;
        }
        self.change(acp::SessionConfigOptionCategory::Model, &model.id)
    }

    pub(super) fn thinking_change(
        &self,
        level: &ThinkingLevel,
    ) -> Option<(acp::SessionConfigId, acp::SessionConfigOptionValue)> {
        self.change(
            acp::SessionConfigOptionCategory::ThoughtLevel,
            level.as_str(),
        )
    }

    fn change(
        &self,
        category: acp::SessionConfigOptionCategory,
        value: &str,
    ) -> Option<(acp::SessionConfigId, acp::SessionConfigOptionValue)> {
        let option = self
            .response
            .as_ref()?
            .config_options
            .as_ref()?
            .iter()
            .find(|option| {
                option.category.as_ref() == Some(&category)
                    && matches!(option.kind, acp::SessionConfigKind::Select(_))
            })?;
        let acp::SessionConfigKind::Select(select) = &option.kind else {
            return None;
        };
        Self::choices(select)
            .into_iter()
            .find(|option| option.value.0.as_ref() == value)
            .map(|choice| {
                (
                    option.id.clone(),
                    acp::SessionConfigOptionValue::value_id(choice.value.clone()),
                )
            })
    }
}

#[cfg(test)]
mod tests;
