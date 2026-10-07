use super::{
    ClosePhase, SessionResource, WorkspacePreparation, WorkspaceSwitchCommit, WorkspaceSwitchError,
    WorkspaceSwitchPrepare,
};
use super::{Instant, RuntimeState};

impl SessionResource {
    /// True while a workspace switch has captured this resource but has not
    /// crossed its commit boundary.
    pub(crate) fn workspace_switch_prepared(&self) -> bool {
        self.workspace_preparation.is_some()
    }

    /// Captured generation for a matching workspace switch token.
    pub(crate) fn workspace_switch_generation(&self, token: u64) -> Option<Option<u64>> {
        self.workspace_preparation
            .filter(|preparation| preparation.token == token)
            .map(|preparation| preparation.generation)
    }

    /// Prepare this resource without stopping or releasing anything. The owner
    /// must use a fresh `token` per switch and serialize preparation with native
    /// and product tab close. This leaves `ClosePhase::Open` untouched.
    pub(crate) fn prepare_workspace_switch(
        &mut self,
        token: u64,
    ) -> Result<WorkspaceSwitchPrepare, WorkspaceSwitchError> {
        if matches!(self.close, ClosePhase::Closed) {
            return Err(WorkspaceSwitchError::Released);
        }
        if !matches!(self.close, ClosePhase::Open) {
            return Err(WorkspaceSwitchError::StalePreparation);
        }
        if self.workspace_preparation.is_some() {
            return Err(WorkspaceSwitchError::StalePreparation);
        }
        if matches!(
            self.summary.runtime_state,
            RuntimeState::Starting | RuntimeState::Stopping
        ) {
            return Err(WorkspaceSwitchError::StalePreparation);
        }
        let generation = self.runtime.lease().map(|lease| lease.generation());
        let needs_decision = self.has_active_work();
        self.workspace_preparation = Some(WorkspacePreparation {
            token,
            generation,
            needs_decision,
            approved: !needs_decision,
        });
        Ok(if needs_decision {
            WorkspaceSwitchPrepare::NeedsDecision { generation }
        } else {
            WorkspaceSwitchPrepare::Ready { generation }
        })
    }

    /// Records Stop and Close approval for the matching prepared switch. No
    /// runtime state changes until `commit_workspace_switch` is called.
    pub(crate) fn approve_workspace_switch(
        &mut self,
        token: u64,
        generation: Option<u64>,
    ) -> Result<(), WorkspaceSwitchError> {
        if self.runtime_generation() != generation || !matches!(self.close, ClosePhase::Open) {
            return Err(WorkspaceSwitchError::StalePreparation);
        }
        let Some(preparation) = self.workspace_preparation.as_mut() else {
            return Err(WorkspaceSwitchError::NoPreparation);
        };
        if preparation.token != token || preparation.generation != generation {
            return Err(WorkspaceSwitchError::StalePreparation);
        }
        preparation.needs_decision = true;
        preparation.approved = true;
        Ok(())
    }

    /// Withdraw only this switch's preparation. The session and runtime remain
    /// open with the same identity and generation.
    pub(crate) fn cancel_workspace_switch(
        &mut self,
        token: u64,
    ) -> Result<(), WorkspaceSwitchError> {
        match self.workspace_preparation {
            Some(preparation) if preparation.token == token => {
                self.workspace_preparation = None;
                Ok(())
            }
            Some(_) => Err(WorkspaceSwitchError::StalePreparation),
            None => Err(WorkspaceSwitchError::NoPreparation),
        }
    }

    /// Pure preflight. Owners must check every captured session before the
    /// first commit; commit repeats this check against intervening changes.
    pub(crate) fn validate_workspace_switch(
        &self,
        token: u64,
        generation: Option<u64>,
    ) -> Result<(), WorkspaceSwitchError> {
        let Some(preparation) = self.workspace_preparation else {
            return Err(WorkspaceSwitchError::NoPreparation);
        };
        if preparation.token != token
            || preparation.generation != generation
            || !matches!(self.close, ClosePhase::Open)
            || matches!(
                self.summary.runtime_state,
                RuntimeState::Starting | RuntimeState::Stopping
            )
            || self.runtime.lease().map(|lease| lease.generation()) != generation
        {
            return Err(WorkspaceSwitchError::StalePreparation);
        }
        if !preparation.approved || (self.has_active_work() && !preparation.needs_decision) {
            return Err(WorkspaceSwitchError::DecisionRequired);
        }
        Ok(())
    }

    /// Commit the exact previously captured resource generation. Idle/live
    /// sessions and dormant sessions are only released here, after owner
    /// approval of the complete outgoing resource set.
    pub(crate) fn commit_workspace_switch(
        &mut self,
        token: u64,
        generation: Option<u64>,
        now: Instant,
    ) -> Result<WorkspaceSwitchCommit, WorkspaceSwitchError> {
        self.validate_workspace_switch(token, generation)?;
        self.workspace_preparation = None;
        match generation {
            Some(generation) => {
                self.close = ClosePhase::Stopping {
                    generation,
                    deadline: now + self.stop_grace,
                };
                self.summary.runtime_state = RuntimeState::Stopping;
                Ok(WorkspaceSwitchCommit::Stop { generation })
            }
            None => {
                self.close = ClosePhase::Closed;
                Ok(WorkspaceSwitchCommit::Released)
            }
        }
    }
}
