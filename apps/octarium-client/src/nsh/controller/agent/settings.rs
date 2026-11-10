//! Retains exact advertised settings actions and their original request handles.
use octarium_api::{
    BackendHandle, Command, CommandResult, ErrorCode, RequestHandle, RequestPoll, ServiceId,
    commands::{SettingsChange, SettingsIntent},
    snapshots::{SessionSnapshot, SettingAction, SettingChoice, SettingControl},
};
use octarium_domain::workspace::ProjectId;

use super::picker::AgentTarget;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::nsh) enum SettingsSlot {
    Model,
    Thinking,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::nsh) struct SettingsSubmission {
    pub target: AgentTarget,
    pub slot: SettingsSlot,
    pub choice: SettingChoice,
    pub submission: u64,
}
#[derive(Clone, Default, PartialEq, Eq)]
pub(in crate::nsh) struct SettingsView {
    pub target: Option<AgentTarget>,
    pub model: Option<SettingControl>,
    pub thinking: Option<SettingControl>,
    pub enabled: bool,
    pub status: String,
}
impl SettingsView {
    pub fn control(&self, slot: SettingsSlot) -> Option<&SettingControl> {
        match slot {
            SettingsSlot::Model => self.model.as_ref(),
            SettingsSlot::Thinking => self.thinking.as_ref(),
        }
    }
    pub fn advertised(&self, slot: SettingsSlot, choice: &SettingChoice) -> bool {
        self.enabled
            && self
                .target
                .as_ref()
                .is_some_and(|target| legal(slot, &choice.action, target))
            && self.control(slot).is_some_and(|control| {
                control.enabled
                    && !control.loading
                    && control
                        .choices
                        .iter()
                        .any(|current| current == choice && current.enabled)
            })
    }
}
fn legal(slot: SettingsSlot, action: &SettingAction, target: &AgentTarget) -> bool {
    match action {
        SettingAction::Settings(SettingsIntent::Model(_)) => slot == SettingsSlot::Model,
        SettingAction::Settings(SettingsIntent::Thinking(_)) => slot == SettingsSlot::Thinking,
        SettingAction::Settings(SettingsIntent::Fenced { change, .. }) => matches!(
            (slot, change),
            (SettingsSlot::Model, SettingsChange::Model(_))
                | (SettingsSlot::Thinking, SettingsChange::Thinking(_))
        ),
        SettingAction::EnsureRuntime { session } => session == &target.session,
        _ => false,
    }
}
struct Original {
    intent: SettingsSubmission,
    handle: RequestHandle<CommandResult>,
    terminal: bool,
    applied: bool,
    status: String,
}
#[derive(Default)]
pub(in crate::nsh) struct SessionSettings {
    originals: Vec<Original>,
}
impl SessionSettings {
    pub fn view(
        &self,
        snapshot: &SessionSnapshot,
        service: Option<&ServiceId>,
        connection: u64,
        project: Option<&ProjectId>,
    ) -> SettingsView {
        let target = service.zip(project).and_then(|(service, project)| {
            AgentTarget::capture(service, snapshot, connection, project)
        });
        let original = self
            .originals
            .iter()
            .rev()
            .find(|original| original.intent.target.session == snapshot.key);
        SettingsView {
            enabled: target.is_some()
                && !snapshot.transition_prepared
                && original.is_none_or(|original| original.applied),
            target,
            model: snapshot.settings.controls.model.clone(),
            thinking: snapshot.settings.controls.thinking.clone(),
            status: original
                .map(|original| original.status.clone())
                .unwrap_or_default(),
        }
    }
    pub fn submit(
        &mut self,
        backend: &BackendHandle,
        snapshot: &SessionSnapshot,
        connection: u64,
        project: &ProjectId,
        intent: SettingsSubmission,
    ) -> Result<(), String> {
        let view = self.view(
            snapshot,
            Some(&backend.identity()),
            connection,
            Some(project),
        );
        if self.originals.len() >= 64
            || view.target.as_ref() != Some(&intent.target)
            || !view.advertised(intent.slot, &intent.choice)
        {
            return Err("Settings not submitted: source or advertised authority changed, or an original request still owns the outcome.".into());
        }
        let command = match &intent.choice.action {
            SettingAction::Settings(settings) => Command::Settings {
                session: intent.target.session.clone(),
                intent: settings.clone(),
            },
            SettingAction::EnsureRuntime { session } => Command::EnsureSessionRuntime {
                session: session.clone(),
            },
            _ => return Err("Unsupported settings action".into()),
        };
        // Immediate Busy is pre-admission. Once admitted, the original is never replayed.
        let handle = backend
            .command(command)
            .map_err(|error| format!("Settings not admitted: {error}"))?;
        self.originals.push(Original {
            intent,
            handle,
            terminal: false,
            applied: false,
            status: "Awaiting original settings receipt…".into(),
        });
        Ok(())
    }
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        for original in &mut self.originals {
            if original.terminal {
                continue;
            }
            let result = match original.handle.try_poll() {
                Ok(RequestPoll::Pending) => continue,
                Err(error) if error.code == ErrorCode::Busy => continue,
                Err(error) => {
                    let status =
                        format!("Original settings outcome unreadable: {error}. No replay.");
                    changed |= original.status != status;
                    original.status = status;
                    continue;
                }
                Ok(RequestPoll::Ready(result)) => result,
            };
            changed = true;
            original.terminal = true;
            let request = original.handle.id();
            let correlated =
                request.service == original.intent.target.service && request.sequence != 0;
            let runtime_attached = correlated
                && matches!(
                    original.intent.choice.action,
                    SettingAction::EnsureRuntime { .. }
                )
                && matches!(&result, Ok(CommandResult::RuntimeAttached { lease })
                    if lease.session == original.intent.target.session
                        && lease.service == original.intent.target.service
                        && lease.generation != 0);
            original.applied = runtime_attached
                || (correlated
                    && matches!(original.intent.choice.action, SettingAction::Settings(_))
                    && matches!(&result, Ok(CommandResult::Applied { .. })));
            original.status = match result {
                Ok(CommandResult::Applied { .. })
                    if correlated
                        && matches!(original.intent.choice.action, SettingAction::Settings(_)) =>
                {
                    "Original settings request applied; current values come from observation."
                        .into()
                }
                Ok(CommandResult::RuntimeAttached { .. }) if runtime_attached => {
                    "Runtime attached; current choices come from observation.".into()
                }
                Err(error) if correlated => {
                    format!("Original settings request failed: {error}. No replay.")
                }
                _ => "Original settings outcome unknown or malformed. No replay.".into(),
            };
        }
        changed
    }
    pub fn is_settled(&self) -> bool {
        self.originals.iter().all(|original| original.terminal)
    }
}
