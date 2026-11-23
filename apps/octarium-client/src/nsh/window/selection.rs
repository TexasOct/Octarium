//! App-owned workspace-selection presentation, not scope residency.
//!
//! The injected port owns serial admission, request issuance and transport. This
//! coordinator records an admitted target and correlates its observed publication;
//! it neither acquires/retains workspaces nor closes an outgoing resource.

use octarium_api::{ServiceId, SessionKey, WorkspaceKey};

use crate::runtime::Connection;

/// A narrow capability supplied by the existing connection owner.
///
/// Success returns that owner's exact monotonically issued request fence. It
/// proves admission only, not observation, persistence or resource authority.
pub(crate) trait WorkspaceSelectionPort {
    type Error;

    fn select_workspace(&self, workspace: WorkspaceKey) -> Result<u64, Self::Error>;
    fn select_workspace_with_hints(
        &self,
        workspace: WorkspaceKey,
        _hints: Vec<SessionKey>,
    ) -> Result<u64, Self::Error> {
        self.select_workspace(workspace)
    }
    fn reconnect(&self) -> Result<u64, Self::Error>;
}

/// Borrowed factual projection from the original worker. No commands are issued.
pub(crate) struct SelectionPublication<'a> {
    pub(crate) request: u64,
    pub(crate) workspace: Option<&'a WorkspaceKey>,
    pub(crate) service: Option<&'a ServiceId>,
    pub(crate) connected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorkspaceSelection {
    request: u64,
    selected: Option<WorkspaceKey>,
}

impl WorkspaceSelection {
    pub(crate) fn connecting(request: u64) -> Self {
        Self {
            request,
            selected: None,
        }
    }

    pub(crate) fn request(&self) -> u64 {
        self.request
    }

    pub(crate) fn selected(&self) -> Option<&WorkspaceKey> {
        self.selected.as_ref()
    }

    pub(crate) fn accept_archived(&mut self, request: u64, workspace: &WorkspaceKey) {
        if self.request == request && self.selected.as_ref() == Some(workspace) {
            self.selected = None;
        }
    }

    pub(crate) fn record_admitted(&mut self, request: u64, workspace: WorkspaceKey) {
        self.request = request;
        self.selected = Some(workspace);
    }

    /// Failed admission leaves all presentation state unchanged. The caller
    /// guards native composition before entering this synchronous port.
    pub(crate) fn select_workspace<P: WorkspaceSelectionPort>(
        &mut self,
        port: &P,
        workspace: WorkspaceKey,
    ) -> Result<(), P::Error> {
        self.select_workspace_with_hints(port, workspace, Vec::new())
    }

    pub(crate) fn select_workspace_with_hints<P: WorkspaceSelectionPort>(
        &mut self,
        port: &P,
        workspace: WorkspaceKey,
        hints: Vec<SessionKey>,
    ) -> Result<(), P::Error> {
        let request = port.select_workspace_with_hints(workspace.clone(), hints)?;
        self.record_admitted(request, workspace);
        Ok(())
    }

    pub(crate) fn reconnect<P: WorkspaceSelectionPort>(
        &mut self,
        port: &P,
    ) -> Result<(), P::Error> {
        self.request = port.reconnect()?;
        self.selected = None;
        Ok(())
    }

    /// Accept only the currently admitted request and target, including A→B→A.
    ///
    /// The worker validates actual acquisition/snapshot authority. This boundary
    /// rejects inconsistent presentation facts without adopting a foreign model.
    /// Original edit proofs and created-session outcomes are separate channels;
    /// callers must drain those even when this method returns false.
    pub(crate) fn publish(&self, publication: SelectionPublication<'_>) -> bool {
        publication.request == self.request
            && publication.workspace == self.selected.as_ref()
            && publication.service.is_none_or(|service| {
                publication.connected
                    && service.epoch != 0
                    && publication
                        .workspace
                        .is_some_and(|workspace| workspace.backend == service.backend)
            })
    }
}

impl WorkspaceSelectionPort for Connection {
    type Error = String;

    fn select_workspace(&self, workspace: WorkspaceKey) -> Result<u64, Self::Error> {
        self.select(workspace)
    }

    fn select_workspace_with_hints(
        &self,
        workspace: WorkspaceKey,
        hints: Vec<SessionKey>,
    ) -> Result<u64, Self::Error> {
        self.select_with_hints(workspace, hints)
    }

    fn reconnect(&self) -> Result<u64, Self::Error> {
        Connection::reconnect(self)
    }
}
