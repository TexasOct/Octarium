//! Blocking daemon PTY adapter. A UI keeps its VT parser and drives these calls
//! off its foreground thread. Dropping an observer never closes the process.
use std::sync::Arc;

use octarium_api::{BackendError, ErrorCode, ServiceId, WorkspaceKey};
pub use octarium_wire::pty::{
    WirePtyOutput as PtyOutput, WirePtySize as PtySize, WirePtyStatus as PtyStatus,
};
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    ids::{WireServiceId, WireTerminalAgentSnapshot, WireWorkspaceKey},
    pty::{
        OPERATION_PTY_CLOSE, OPERATION_PTY_LOOKUP, OPERATION_PTY_MAPPING, OPERATION_PTY_OPEN,
        OPERATION_PTY_READ, OPERATION_PTY_RESIZE, OPERATION_PTY_RESUME, PTY_REPLAY_PRELUDE_BYTES,
        WirePtyAgent, WirePtyAgentKind, WirePtyLookup, WirePtyMapping, WirePtyOpen,
        WirePtyOutputAttach, WirePtyRead, WirePtyResize, WirePtyTarget,
    },
};

use super::{RemoteClient, backend::remote_failed};

pub(super) mod output;
/// The Terminal feature's `Pty`/`PtyOpen` seam.
mod terminal;

/// Memory-only spawn capability captured from an acquired workspace. The
/// daemon rechecks that lane's lease at actual admission; no root is supplied.
#[derive(Clone)]
pub struct PtyOpener {
    client: Arc<RemoteClient>,
    workspace: WorkspaceKey,
    service: ServiceId,
    scope: Arc<output::OutputScope>,
}
impl PtyOpener {
    pub(crate) fn new(
        client: Arc<RemoteClient>,
        workspace: WorkspaceKey,
        service: ServiceId,
        scope: Arc<output::OutputScope>,
    ) -> Self {
        Self {
            client,
            workspace,
            service,
            scope,
        }
    }
    pub fn open(&self, size: PtySize) -> Result<RemotePty, BackendError> {
        RemotePty::open(
            self.client.clone(),
            self.workspace.clone(),
            self.service.clone(),
            self.scope.clone(),
            size,
        )
    }
    /// Ensure a named shell terminal exists. Repeated admission attaches to the
    /// same daemon process, including after the previous observer disconnected.
    pub fn open_terminal(
        &self,
        size: PtySize,
        terminal: &octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<RemotePty, BackendError> {
        RemotePty::open_with(
            self.client.clone(),
            self.workspace.clone(),
            self.service.clone(),
            self.scope.clone(),
            size,
            Some(terminal.as_str().to_owned()),
            (OPERATION_PTY_OPEN, None),
        )
    }
    /// Refresh the daemon mapping for an existing terminal id without spawning.
    pub fn attach(&self, terminal: u64) -> Result<RemotePty, BackendError> {
        RemotePty::attach(
            self.client.clone(),
            self.workspace.clone(),
            self.service.clone(),
            self.scope.clone(),
            terminal,
        )
    }
    pub fn open_agent(
        &self,
        size: PtySize,
        terminal: &octarium_domain::workspace::WorkspaceTerminalId,
        kind: octarium_api::terminal_agents::TerminalAgentKind,
        restore: Option<&octarium_api::terminal_agents::TerminalAgentRestore>,
    ) -> Result<RemotePty, BackendError> {
        if restore.is_some_and(|saved| saved.kind() != Some(kind)) {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "terminal restore requires an exact supported native locator",
            ));
        }
        let mut operation = OPERATION_PTY_OPEN;
        let mut lookup_error = None;
        if restore.is_some_and(|saved| saved.locator().is_none()) {
            match self.lookup_terminal(terminal, Some(kind.into())) {
                // Any profiled terminal may hold a protocol resume record; the
                // daemon rejects kinds without one.
                Err(error) if error.code == ErrorCode::NotFound => {
                    lookup_error = Some(error);
                    operation = OPERATION_PTY_RESUME;
                }
                result => return result,
            }
        }
        RemotePty::open_with(
            self.client.clone(),
            self.workspace.clone(),
            self.service.clone(),
            self.scope.clone(),
            size,
            Some(terminal.as_str().to_owned()),
            (
                operation,
                Some(WirePtyAgent {
                    terminal: terminal.as_str().to_owned(),
                    kind: kind.into(),
                    restore: restore.and_then(|s| s.locator().map(str::to_owned)),
                }),
            ),
        )
        .map_err(|error| {
            if error.code == ErrorCode::Unsupported {
                lookup_error.unwrap_or(error)
            } else {
                error
            }
        })
    }
    fn lookup_terminal(
        &self,
        terminal: &octarium_domain::workspace::WorkspaceTerminalId,
        agent: Option<WirePtyAgentKind>,
    ) -> Result<RemotePty, BackendError> {
        let mapping = self.lookup_mapping(terminal, agent)?;
        self.attach_mapping(mapping)
    }

    fn lookup_mapping(
        &self,
        terminal: &octarium_domain::workspace::WorkspaceTerminalId,
        agent: Option<WirePtyAgentKind>,
    ) -> Result<WirePtyMapping, BackendError> {
        self.scope
            .check()
            .map_err(|e| BackendError::new(ErrorCode::Closed, e))?;
        self.client
            .call(
                OPERATION_PTY_LOOKUP,
                serde_json::to_value(WirePtyLookup {
                    schema: WIRE_SCHEMA_VERSION,
                    workspace: WireWorkspaceKey::from(&self.workspace),
                    terminal: terminal.as_str().to_owned(),
                    agent,
                })
                .map_err(encode)?,
            )
            .map_err(remote_failed)
    }

    fn attach_mapping(&self, mapping: WirePtyMapping) -> Result<RemotePty, BackendError> {
        RemotePty::from_mapping(
            self.client.clone(),
            self.workspace.clone(),
            self.service.clone(),
            self.scope.clone(),
            mapping,
        )
    }
}

pub struct RemotePty {
    client: Arc<RemoteClient>,
    service: ServiceId,
    target: WirePtyTarget,
    mapped_cursor: u64,
    output: Option<output::OutputStream>,
    input: output::InputWriter,
    scope: Arc<output::OutputScope>,
}
impl RemotePty {
    pub(crate) fn open(
        client: Arc<RemoteClient>,
        workspace: WorkspaceKey,
        service: ServiceId,
        scope: Arc<output::OutputScope>,
        size: PtySize,
    ) -> Result<Self, BackendError> {
        Self::open_with(
            client,
            workspace,
            service,
            scope,
            size,
            None,
            (OPERATION_PTY_OPEN, None),
        )
    }
    fn open_with(
        client: Arc<RemoteClient>,
        workspace: WorkspaceKey,
        service: ServiceId,
        scope: Arc<output::OutputScope>,
        size: PtySize,
        terminal: Option<String>,
        (operation, agent): (&str, Option<WirePtyAgent>),
    ) -> Result<Self, BackendError> {
        scope
            .check()
            .map_err(|e| BackendError::new(ErrorCode::Closed, e))?;
        let mapping: WirePtyMapping = client
            .call(
                operation,
                serde_json::to_value(WirePtyOpen {
                    schema: WIRE_SCHEMA_VERSION,
                    workspace: WireWorkspaceKey::from(&workspace),
                    size,
                    terminal,
                    agent,
                })
                .map_err(encode)?,
            )
            .map_err(remote_failed)?;
        Self::from_mapping(client, workspace, service, scope, mapping)
    }
    pub(crate) fn attach(
        client: Arc<RemoteClient>,
        workspace: WorkspaceKey,
        service: ServiceId,
        scope: Arc<output::OutputScope>,
        terminal: u64,
    ) -> Result<Self, BackendError> {
        scope
            .check()
            .map_err(|e| BackendError::new(ErrorCode::Closed, e))?;
        let target = WirePtyTarget {
            schema: WIRE_SCHEMA_VERSION,
            workspace: WireWorkspaceKey::from(&workspace),
            terminal,
        };
        let mapping: WirePtyMapping = client
            .call(
                OPERATION_PTY_MAPPING,
                serde_json::to_value(target).map_err(encode)?,
            )
            .map_err(remote_failed)?;
        Self::from_mapping(client, workspace, service, scope, mapping)
    }
    fn from_mapping(
        client: Arc<RemoteClient>,
        workspace: WorkspaceKey,
        service: ServiceId,
        scope: Arc<output::OutputScope>,
        mapping: WirePtyMapping,
    ) -> Result<Self, BackendError> {
        let (target, mapped_cursor) = mapped_target(mapping, &workspace)?;
        let output = output::OutputStream::open(
            &client,
            &scope,
            WirePtyOutputAttach {
                target: target.clone(),
                service: WireServiceId::from(&service),
                cursor: mapped_cursor,
                attach_seq: 0,
            },
        )?;
        Ok(Self {
            client,
            service,
            target,
            mapped_cursor,
            input: output.input_writer(),
            output: Some(output),
            scope,
        })
    }
    fn control_handle(&self) -> Self {
        Self {
            client: self.client.clone(),
            service: self.service.clone(),
            target: self.target.clone(),
            mapped_cursor: self.mapped_cursor,
            output: None,
            input: self.input.clone(),
            scope: self.scope.clone(),
        }
    }
    pub fn try_pull(&self) -> Result<Option<PtyOutput>, BackendError> {
        let output = self
            .output
            .as_ref()
            .ok_or_else(|| BackendError::new(ErrorCode::Unsupported, "control-only PTY handle"))?;
        let value = output.try_pull()?;
        if let Some(agent) = value.as_ref().and_then(|o| o.agent.as_ref()) {
            validate_agent(
                agent,
                &self.target.workspace.to_api().map_err(|e| e.to_api())?,
                &self.service,
            )?;
        }
        Ok(value)
    }
    /// Terminal identities are scoped to this daemon epoch and workspace.
    pub fn id(&self) -> u64 {
        self.target.terminal
    }
    /// Start cursor assigned by the daemon when this attachment was mapped.
    pub fn mapped_cursor(&self) -> u64 {
        self.mapped_cursor
    }
    /// `gap` is explicit: reset/recover the client parser before consuming bytes.
    /// Never silently feed the returned tail into a parser expecting `cursor`.
    pub fn read(&self, cursor: u64) -> Result<PtyOutput, BackendError> {
        let output: PtyOutput = self
            .client
            .call(
                OPERATION_PTY_READ,
                serde_json::to_value(WirePtyRead {
                    target: self.target.clone(),
                    cursor,
                })
                .map_err(encode)?,
            )
            .map_err(remote_failed)?;
        validate_output(&output, cursor)?;
        if let Some(agent) = &output.agent {
            validate_agent(
                agent,
                &self.target.workspace.to_api().map_err(|e| e.to_api())?,
                &self.service,
            )?;
        }
        Ok(output)
    }
    /// Wait for the original OS PTY write, not child consumption. This uses the
    /// workspace-grant-bound binary lane and never replays an uncertain write.
    pub fn write(&self, bytes: &[u8]) -> Result<(), BackendError> {
        self.scope
            .check()
            .map_err(|e| BackendError::new(ErrorCode::Closed, e))?;
        if bytes.is_empty() || bytes.len() > 16 << 10 {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "PTY writes require 1..=16384 bytes",
            ));
        }
        self.input.write(bytes)
    }
    pub fn resize(&self, size: PtySize) -> Result<(), BackendError> {
        self.scope
            .check()
            .map_err(|e| BackendError::new(ErrorCode::Closed, e))?;
        self.client
            .call(
                OPERATION_PTY_RESIZE,
                serde_json::to_value(WirePtyResize {
                    target: self.target.clone(),
                    size,
                })
                .map_err(encode)?,
            )
            .map_err(remote_failed)
    }
    /// Explicit process shutdown. A cloned handle or another observer does not
    /// veto close; use observation drop, not close, when a window detaches.
    pub fn close(&self) -> Result<(), BackendError> {
        self.scope
            .check()
            .map_err(|e| BackendError::new(ErrorCode::Closed, e))?;
        self.client
            .call(
                OPERATION_PTY_CLOSE,
                serde_json::to_value(&self.target).map_err(encode)?,
            )
            .map_err(remote_failed)
    }
}
fn encode(error: serde_json::Error) -> BackendError {
    BackendError::new(ErrorCode::InvalidInput, error.to_string())
}
fn mapped_target(
    mapping: WirePtyMapping,
    workspace: &WorkspaceKey,
) -> Result<(WirePtyTarget, u64), BackendError> {
    mapping.validate().map_err(|e| e.to_api())?;
    if !octarium_wire::schema_is_supported(mapping.schema)
        || mapping.workspace.to_api().map_err(|e| e.to_api())? != *workspace
    {
        return Err(BackendError::new(
            ErrorCode::StaleService,
            "PTY mapping returned a different workspace or schema",
        ));
    }
    Ok((mapping.target(), mapping.first))
}

fn validate_agent(
    agent: &WireTerminalAgentSnapshot,
    workspace: &WorkspaceKey,
    service: &ServiceId,
) -> Result<(), BackendError> {
    let snapshot = agent.to_api().map_err(|e| e.to_api())?;
    if &snapshot.workspace != workspace || &snapshot.run.service != service {
        return Err(BackendError::new(
            ErrorCode::StaleService,
            "terminal agent evidence belongs to another workspace or service",
        ));
    }
    Ok(())
}

fn validate_output(output: &PtyOutput, cursor: u64) -> Result<(), BackendError> {
    if !octarium_wire::schema_is_supported(output.schema)
        || output.bytes.len() > 64 << 10
        || output.replay_prelude.len() > PTY_REPLAY_PRELUDE_BYTES
        || (!output.replay_prelude.is_empty() && cursor > output.first)
        || output.gap != (cursor < output.first)
        || output.next.checked_sub(output.bytes.len() as u64) != Some(cursor.max(output.first))
    {
        return Err(BackendError::new(
            ErrorCode::InvalidInput,
            "invalid PTY stream response",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_prelude_is_bounded_and_never_counts_as_stream_bytes() {
        let mut output: PtyOutput = serde_json::from_value(serde_json::json!({
            "schema": WIRE_SCHEMA_VERSION, "first": 32, "next": 35,
            "gap": false, "bytes": [97, 98, 99], "status": { "state": "running" }
        }))
        .unwrap();
        output.replay_prelude = b"\x1b[?1002h".to_vec();
        validate_output(&output, 32).unwrap();
        output.gap = true;
        validate_output(&output, 0).unwrap();
        output.replay_prelude = vec![0; PTY_REPLAY_PRELUDE_BYTES + 1];
        assert!(validate_output(&output, 0).is_err());
        output.replay_prelude = b"\x1b[?1002h".to_vec();
        output.gap = false;
        output.next = 36;
        assert!(
            validate_output(&output, 33).is_err(),
            "continuations must not carry a prelude"
        );
    }

    fn workspace() -> WorkspaceKey {
        WorkspaceKey {
            backend: octarium_api::BackendId::parse("mapping-backend").unwrap(),
            workspace: octarium_domain::workspace::WorkspaceId::parse("mapping-workspace").unwrap(),
        }
    }

    #[test]
    fn mapping_selects_the_retained_cursor_and_rejects_other_workspaces() {
        let workspace = workspace();
        let mapping = WirePtyMapping {
            schema: WIRE_SCHEMA_VERSION,
            workspace: WireWorkspaceKey::from(&workspace),
            terminal: 7,
            first: 32,
            next: 64,
        };
        let (target, cursor) = mapped_target(mapping, &workspace).unwrap();
        assert_eq!(target.terminal, 7);
        assert_eq!(cursor, 32);

        let mut other = workspace.clone();
        other.workspace =
            octarium_domain::workspace::WorkspaceId::parse("other-workspace").unwrap();
        let mapping = WirePtyMapping {
            schema: WIRE_SCHEMA_VERSION,
            workspace: WireWorkspaceKey::from(&other),
            terminal: 7,
            first: 32,
            next: 64,
        };
        assert_eq!(
            mapped_target(mapping, &workspace).unwrap_err().code,
            ErrorCode::StaleService
        );
    }

    #[test]
    fn agent_metadata_is_fenced_by_acquired_workspace_service_not_daemon_epoch() {
        use octarium_api::terminal_agents::{
            TerminalAgentKind, TerminalAgentRunId, TerminalAgentSnapshot,
        };
        let workspace = workspace();
        let service = ServiceId {
            backend: workspace.backend.clone(),
            epoch: 43,
        };
        let snapshot = TerminalAgentSnapshot::starting(
            TerminalAgentRunId::new(
                service.clone(),
                octarium_domain::workspace::WorkspaceTerminalId::new(),
                1,
            ),
            workspace.clone(),
            TerminalAgentKind::Codex,
        );
        let wire = WireTerminalAgentSnapshot::from_api(&snapshot).unwrap();
        validate_agent(&wire, &workspace, &service).unwrap();
        let daemon = ServiceId {
            epoch: 99,
            ..service.clone()
        };
        assert_eq!(
            validate_agent(&wire, &workspace, &daemon).unwrap_err().code,
            ErrorCode::StaleService
        );
        let mut other = workspace;
        other.workspace = octarium_domain::workspace::WorkspaceId::new();
        assert_eq!(
            validate_agent(&wire, &other, &service).unwrap_err().code,
            ErrorCode::StaleService
        );
    }

    #[test]
    fn mapping_rejects_a_reversed_retained_range() {
        let workspace = workspace();
        let mapping = WirePtyMapping {
            schema: WIRE_SCHEMA_VERSION,
            workspace: WireWorkspaceKey::from(&workspace),
            terminal: 7,
            first: 64,
            next: 32,
        };
        assert_eq!(
            mapped_target(mapping, &workspace).unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }
}
