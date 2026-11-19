//! Terminal binding allocation, reuse and restored identity custody.

use crate::runtime::*;

impl TerminalRegistry {
    pub(super) fn prune_retired(&mut self) {
        // Retirement is written only after an observed successful close or a
        // never-started close. Unknown/pending receipts are never evicted.
        self.bindings
            .retain(|_, binding| !binding.retired.load(Ordering::Acquire));
        self.current.retain(|_, id| self.bindings.contains_key(id));
    }

    pub(super) fn reserve_binding(&mut self) -> Result<(), String> {
        self.prune_retired();
        Ok(())
    }
}

impl TerminalBinding {
    pub(super) fn reusable(&self, workspace: &RemoteWorkspace, control: &ServiceId) -> bool {
        use octarium_ui_terminal::controller::TerminalState;
        self.scope.workspace() == workspace.key()
            && self.scope.root() == workspace.workspace_root()
            && &self.control_service == control
            && !self.retired.load(Ordering::Acquire)
            && self.owner.invalidation().is_none()
            && self.controller.latest().is_none_or(|view| {
                matches!(
                    view.state,
                    TerminalState::Idle
                        | TerminalState::Launching
                        | TerminalState::Running
                        | TerminalState::Exited
                )
            })
    }
}

impl TerminalBinding {
    /// Identity custody across a workspace reacquisition. Wider than `reusable`:
    /// a binding whose observation merely `Failed` (for example while its
    /// workspace was parked) keeps its saved identity and can be restarted, so a
    /// saved layout may re-adopt it. Close-pending or closed bindings never are.
    pub(super) fn adoptable(&self, workspace: &RemoteWorkspace, control: &ServiceId) -> bool {
        use octarium_ui_terminal::controller::TerminalState;
        self.scope.workspace() == workspace.key()
            && self.scope.root() == workspace.workspace_root()
            && &self.control_service == control
            && !self.retired.load(Ordering::Acquire)
            && self.owner.invalidation().is_none()
            && self.controller.latest().is_none_or(|view| {
                !matches!(
                    view.state,
                    TerminalState::Closing | TerminalState::Closed | TerminalState::CloseFailed
                )
            })
    }
}

impl PartialEq for TerminalBinding {
    fn eq(&self, other: &Self) -> bool {
        self.request == other.request
            && self.authority_request == other.authority_request
            && self.scope == other.scope
    }
}

impl Connection {
    pub(crate) fn restore_terminal_identity(
        &self,
        workspace: WorkspaceKey,
        id: octarium_domain::workspace::WorkspaceTerminalId,
    ) {
        if let Ok(mut registry) = self.terminals.try_lock() {
            registry.restore_ids.insert(workspace, id);
        }
    }

    /// Explicit creation never aliases an existing process.
    pub(crate) fn create_terminal(&self) -> Result<TerminalBinding, String> {
        self.allocate_terminal(None, None)
    }

    pub(crate) fn create_agent_terminal(
        &self,
        kind: octarium_api::terminal_agents::TerminalAgentKind,
        restore: Option<octarium_api::terminal_agents::TerminalAgentRestore>,
    ) -> Result<TerminalBinding, String> {
        if restore
            .as_ref()
            .is_some_and(|r| r.kind() != Some(kind) || r.locator().is_none())
        {
            return Err("Terminal restore requires an exact supported native locator".into());
        }
        self.allocate_terminal(None, Some((kind, restore)))
    }

    // A saved identity may never replace an uncertain/failed admitted owner.
    // Reusability governs explicit workspace preparation, not identity custody.
    fn retained_terminal_identity(
        &self,
        id: &octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<Option<TerminalBinding>, String> {
        let current = self.terminal().ok_or("Terminal workspace is unavailable")?;
        if current.authority_request != self.request.load(Ordering::Acquire) {
            return Err("Terminal workspace acquisition changed".into());
        }
        let registry = self
            .terminals
            .try_lock()
            .map_err(|_| "Terminal registry is busy")?;
        let retained = registry.bindings.values().find(|binding| {
            binding.scope.workspace() == current.scope.workspace() && binding.scope.terminal() == id
        });
        if let Some(binding) = retained
            && (binding.authority_request != current.authority_request
                || binding.scope.root() != current.scope.root()
                || binding.control_service != current.control_service
                || binding.retired.load(Ordering::Acquire)
                || binding.owner.invalidation().is_some())
        {
            return Err("Saved terminal identity belongs to an unavailable retained owner".into());
        }
        Ok(retained.cloned())
    }

    pub(crate) fn ensure_terminal(
        &self,
        id: octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<TerminalBinding, String> {
        if let Some(binding) = self.retained_terminal_identity(&id)? {
            if binding.agent_intent.is_some() {
                return Err("Saved shell identity belongs to a managed terminal".into());
            }
            return Ok(binding);
        }
        self.allocate_terminal(Some(id), None)
    }

    pub(crate) fn ensure_managed_terminal(
        &self,
        id: octarium_domain::workspace::WorkspaceTerminalId,
        restore: octarium_api::terminal_agents::TerminalAgentRestore,
    ) -> Result<TerminalBinding, String> {
        let kind = restore
            .kind()
            .ok_or("Saved terminal agent is unsupported; retained without launching")?;
        if let Some(binding) = self.retained_terminal_identity(&id)? {
            let intent = binding.agent_intent.as_ref().map(|intent| {
                match binding
                    .controller
                    .latest()
                    .and_then(|v| v.resume_selection.clone())
                {
                    Some(locator) => intent.clone().with_locator(locator),
                    None => intent.clone(),
                }
            });
            if intent.as_ref() != Some(&restore) {
                return Err(
                    "Saved terminal launch intent does not match its retained owner".into(),
                );
            }
            return Ok(binding);
        }
        self.allocate_terminal(Some(id), Some((kind, Some(restore))))
    }

    #[cfg(test)]
    pub(crate) fn prepare_terminal(&self) -> Result<TerminalBinding, String> {
        if let Some(current) = self.terminal()
            && !current.retired.load(Ordering::Acquire)
            && current
                .controller
                .latest()
                .is_none_or(|v| v.state != octarium_ui_terminal::controller::TerminalState::Closed)
        {
            return Ok(current);
        }
        self.allocate_terminal(None, None)
    }

    fn allocate_terminal(
        &self,
        id: Option<octarium_domain::workspace::WorkspaceTerminalId>,
        agent: Option<(
            octarium_api::terminal_agents::TerminalAgentKind,
            Option<octarium_api::terminal_agents::TerminalAgentRestore>,
        )>,
    ) -> Result<TerminalBinding, String> {
        use octarium_ui_terminal::controller::{TerminalController, TerminalScope};
        static BINDING: AtomicU64 = AtomicU64::new(1 << 63);
        let mut slot = self
            .terminal
            .try_lock()
            .map_err(|_| "Terminal owner is busy")?;
        let current = slot.as_ref().ok_or("Terminal workspace is unavailable")?;
        if current.authority_request != self.request.load(Ordering::Acquire)
            || current.owner.invalidation().is_some()
        {
            return Err(
                "Terminal workspace acquisition changed; wait for the selected workspace".into(),
            );
        }
        let binding = TerminalBinding {
            request: BINDING.fetch_add(1, Ordering::Relaxed),
            authority_request: current.authority_request,
            retired: Arc::new(AtomicBool::new(false)),
            controller: TerminalController::start().map_err(|e| e.to_string())?,
            scope: TerminalScope::new(
                current.scope.workspace().clone(),
                current.scope.root().to_path_buf(),
                id.unwrap_or_default(),
            ),
            agent_intent: agent.as_ref().map(|(kind, restore)| {
                restore.clone().unwrap_or_else(|| {
                    octarium_api::terminal_agents::TerminalAgentRestore::new(*kind)
                })
            }),
            opener: match agent {
                Some((kind, restore)) => current.owner.pty_opener().managed(kind, restore),
                None => Arc::new(current.owner.pty_opener()),
            },
            owner: current.owner.clone(),
            control_service: current.control_service.clone(),
        };
        let mut registry = self
            .terminals
            .try_lock()
            .map_err(|_| "Terminal registry is busy")?;
        registry.reserve_binding()?;
        registry
            .current
            .insert(binding.scope.workspace().clone(), binding.request);
        registry.bindings.insert(binding.request, binding.clone());
        *slot = Some(binding.clone());
        Ok(binding)
    }

    pub(crate) fn terminal_bindings(&self) -> Option<Vec<TerminalBinding>> {
        self.terminals
            .try_lock()
            .map(|mut registry| {
                registry.prune_retired();
                let mut bindings: Vec<_> = registry
                    .bindings
                    .values()
                    .filter(|b| !b.retired.load(Ordering::Acquire))
                    .cloned()
                    .collect();
                bindings.sort_by_key(|binding| binding.request);
                bindings
            })
            .ok()
    }

    pub(crate) fn retained_terminal(&self, request: u64) -> Option<TerminalBinding> {
        self.terminals
            .try_lock()
            .ok()?
            .bindings
            .get(&request)
            .cloned()
    }

    pub(crate) fn terminal(&self) -> Option<TerminalBinding> {
        self.terminal.try_lock().ok()?.clone()
    }
}
