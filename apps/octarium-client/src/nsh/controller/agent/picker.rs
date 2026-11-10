//! Session-owned advertisement and retained atomic creation observer. Navigation
//! revokes UI selection eligibility, never the original mutation or its receipt.
use octarium_api::{
    BackendHandle, Command, CommandResult, ErrorCode, RequestHandle, RequestId, RequestPoll,
    ServiceId, SessionKey,
    snapshots::{SessionSnapshot, SettingAction, SettingChoice, SettingControl},
};
use octarium_domain::workspace::ProjectId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::nsh) struct AgentTarget {
    pub(in crate::nsh) service: ServiceId,
    pub(in crate::nsh) session: SessionKey,
    pub(in crate::nsh) incarnation: u64,
    pub(in crate::nsh) generation: Option<u64>,
    pub(in crate::nsh) revision: u64,
    pub(in crate::nsh) connection: u64,
    pub(in crate::nsh) project: ProjectId,
}
impl AgentTarget {
    pub(super) fn capture(
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        connection: u64,
        project: &ProjectId,
    ) -> Option<Self> {
        let incarnation = snapshot.opening.as_ref()?.incarnation;
        if snapshot.transition_prepared
            || incarnation == 0
            || snapshot.generation == Some(0)
            || service.epoch == 0
            || service.validate_workspace(&snapshot.key.workspace).is_err()
        {
            return None;
        }
        Some(Self {
            service: service.clone(),
            session: snapshot.key.clone(),
            incarnation,
            generation: snapshot.generation,
            revision: snapshot.revision,
            connection,
            project: project.clone(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::nsh) struct AgentIntent {
    pub(in crate::nsh) target: AgentTarget,
    pub(in crate::nsh) choice: SettingChoice,
    pub(in crate::nsh) submission: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::nsh) struct CreatedSession {
    pub(in crate::nsh) intent: AgentIntent,
    pub(in crate::nsh) request: RequestId,
    pub(in crate::nsh) session: SessionKey,
}
#[derive(Clone, Default, PartialEq, Eq)]
pub(in crate::nsh) struct AgentView {
    pub(in crate::nsh) target: Option<AgentTarget>,
    pub(in crate::nsh) control: Option<SettingControl>,
    pub(in crate::nsh) enabled: bool,
    pub(in crate::nsh) status: String,
}
struct Original {
    intent: AgentIntent,
    handle: RequestHandle<CommandResult>,
    terminal: bool,
    retryable: bool,
    status: String,
}
#[derive(Default)]
pub(in crate::nsh) struct AgentPicker {
    originals: Vec<Original>,
    created: Vec<CreatedSession>,
}
impl AgentPicker {
    pub(in crate::nsh) fn view(
        &self,
        snapshot: &SessionSnapshot,
        service: Option<&ServiceId>,
        connection: u64,
        project: Option<&ProjectId>,
    ) -> AgentView {
        let target = service.zip(project).and_then(|(service, project)| {
            AgentTarget::capture(service, snapshot, connection, project)
        });
        let original = self
            .originals
            .iter()
            .rev()
            .find(|original| original.intent.target.session == snapshot.key);
        AgentView {
            enabled: target.is_some()
                && !snapshot.transition_prepared
                && original.is_none_or(|original| original.retryable),
            target,
            control: snapshot.settings.controls.agent.clone(),
            status: original
                .map(|original| original.status.clone())
                .unwrap_or_default(),
        }
    }
    pub(in crate::nsh) fn submit(
        &mut self,
        backend: &BackendHandle,
        snapshot: &SessionSnapshot,
        connection: u64,
        project: &ProjectId,
        intent: AgentIntent,
    ) -> Result<(), String> {
        self.admit(
            snapshot,
            &backend.identity(),
            connection,
            project,
            intent,
            |command| backend.command(command),
        )
    }
    fn admit(
        &mut self,
        snapshot: &SessionSnapshot,
        service: &ServiceId,
        connection: u64,
        project: &ProjectId,
        intent: AgentIntent,
        command: impl FnOnce(
            Command,
        )
            -> Result<RequestHandle<CommandResult>, octarium_api::BackendError>,
    ) -> Result<(), String> {
        let view = self.view(snapshot, Some(service), connection, Some(project));
        if self.originals.len() >= 64
            || !view.enabled
            || view.target.as_ref() != Some(&intent.target)
            || !advertised(&view, &intent.choice)
        {
            return Err("New agent session was not submitted: the advertised choice or source authority changed, or an original request still owns creation.".into());
        }
        let SettingAction::NewAgentSession { agent, .. } = &intent.choice.action else {
            unreachable!("validated supported action")
        };
        let handle = command(Command::CreateSessionWithProjectAgent {
            workspace: snapshot.key.workspace.clone(),
            agent: agent.clone(),
        })
        .map_err(|error| error.to_string())?;
        self.originals.push(Original {
            intent,
            handle,
            terminal: false,
            retryable: false,
            status: "Awaiting original new-session receipt…".into(),
        });
        Ok(())
    }
    pub(in crate::nsh) fn tick(&mut self) -> bool {
        let mut changed = false;
        for original in &mut self.originals {
            if original.terminal {
                continue;
            }
            let result = match original.handle.try_poll() {
                Ok(RequestPoll::Pending) => continue,
                Err(error) if error.code == ErrorCode::Busy => continue,
                Err(error) => {
                    let status = format!("Cannot observe original creation: {error}. No replay.");
                    changed |= original.status != status;
                    original.status = status;
                    continue;
                }
                Ok(RequestPoll::Ready(result)) => result,
            };
            changed = true;
            original.terminal = true;
            let request = original.handle.id();
            let correlated = valid_request(request, &original.intent.target.service);
            match result {
                Ok(CommandResult::SessionCreated(session))
                    if correlated
                        && session.workspace == original.intent.target.session.workspace
                        && session != original.intent.target.session =>
                {
                    original.status =
                        "New session created; project default updated. Source session unchanged."
                            .into();
                    self.created.push(CreatedSession {
                        intent: original.intent.clone(),
                        request: request.clone(),
                        session,
                    });
                }
                Err(error)
                    if correlated
                        && matches!(
                            error.code,
                            ErrorCode::Rejected
                                | ErrorCode::Unsupported
                                | ErrorCode::NotFound
                                | ErrorCode::StaleGeneration
                                | ErrorCode::Backpressure
                        ) =>
                {
                    original.retryable = true;
                    original.status =
                        format!("Creation refused: {error}. Select a choice to retry explicitly.");
                }
                _ => {
                    original.status =
                        "Original creation outcome is unknown or malformed. No replay.".into()
                }
            }
        }
        changed
    }
    pub(in crate::nsh) fn take_created(&mut self) -> Vec<CreatedSession> {
        std::mem::take(&mut self.created)
    }
    pub(in crate::nsh) fn is_settled(&self) -> bool {
        self.originals.iter().all(|original| original.terminal)
    }
}
fn valid_request(request: &RequestId, service: &ServiceId) -> bool {
    request.service == *service && request.sequence != 0
}

pub(in crate::nsh) fn advertised(view: &AgentView, choice: &SettingChoice) -> bool {
    view.enabled
        && view.control.as_ref().is_some_and(|control| {
            control.enabled
                && !control.loading
                && control
                    .choices
                    .iter()
                    .any(|current| current == choice && current.enabled)
        })
        && matches!((&choice.action, &view.target), (SettingAction::NewAgentSession { project, .. }, Some(target)) if project == &target.project)
}

#[cfg(test)]
pub(in crate::nsh) mod tests;
