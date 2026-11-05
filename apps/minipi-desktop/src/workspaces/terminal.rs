//! Retains the original Backend runtime until its real cleanup settles.
use std::{path::Path, sync::Arc, time::Instant};

use alacritty_terminal::{Term, vte::ansi::Rgb};
use minipi_backend::terminal as backend;
use minipi_ui_terminal::runtime::{TerminalFactory, TerminalRuntime, TerminalSize};

pub struct LocalTerminalFactory;
pub struct LocalTerminalRuntime(
    Arc<backend::TerminalRuntime>,
    Option<backend::ManagedTerminalAgent>,
);

struct PreparedAgent(minipi_terminal_agents::PreparedAgent);
impl backend::PreparedTerminalAgent for PreparedAgent {
    fn executable(&self) -> &Path {
        self.0.executable()
    }
    fn arguments(&self) -> &[std::ffi::OsString] {
        self.0.arguments()
    }
    fn environment(&self) -> &[(std::ffi::OsString, std::ffi::OsString)] {
        self.0.environment()
    }
    fn supported(&self) -> bool {
        self.0.supported()
    }
    fn drain(&mut self) -> Vec<minipi_api::terminal_agents::TerminalAgentObservation> {
        self.0.drain()
    }
}

/// An admitted start, not a completed spawn or a revocable backend lease.
pub struct ScopedTerminalFactory {
    logger: Option<minipi_logging::Logger>,
    root: std::path::PathBuf,
    token: minipi_backend::app::WorkspaceAcquireToken,
    terminal: minipi_domain::workspace::WorkspaceTerminalId,
    agent_admission: minipi_backend::backend::TerminalAgentAdmission,
    restore: Option<minipi_api::terminal_agents::TerminalAgentRestore>,
    agent: Option<(
        minipi_api::terminal_agents::TerminalAgentKind,
        minipi_backend::backend::TerminalAgentReporter,
    )>,
}
impl ScopedTerminalFactory {
    pub fn workspace(&self) -> &minipi_api::WorkspaceKey {
        self.token.workspace()
    }
    pub fn terminal(&self) -> &minipi_domain::workspace::WorkspaceTerminalId {
        &self.terminal
    }
}
impl crate::app::startup::NativeStartupResources {
    /// The caller retains this admitted start until completion, including when
    /// its workspace begins retiring before the background spawn completes.
    pub fn terminal_factory(
        &self,
        workspace: &minipi_api::WorkspaceKey,
        terminal: minipi_domain::workspace::WorkspaceTerminalId,
    ) -> Result<ScopedTerminalFactory, String> {
        let scope = self
            .0
            .selected
            .as_ref()
            .ok_or("No selected workspace acquisition")?;
        let owner = self
            .0
            .owner
            .as_ref()
            .ok_or("Backend owner is unavailable")?;
        if &scope.workspace != workspace || !owner.0.workspace_tokens().contains(&scope.token) {
            return Err("workspace acquisition is no longer current".into());
        }
        owner
            .0
            .workspace_handle(workspace)
            .map_err(|error| error.to_string())?;
        Ok(ScopedTerminalFactory {
            agent_admission: owner
                .0
                .terminal_agent_admission(&scope.token)
                .map_err(|error| error.to_string())?,
            agent: None,
            restore: None,
            logger: self.0.metadata.logger.clone(),
            root: scope.workspace_root.clone(),
            token: scope.token.clone(),
            terminal,
        })
    }
}
impl TerminalFactory for ScopedTerminalFactory {
    type Runtime = LocalTerminalRuntime;
    fn with_agent(
        mut self,
        kind: minipi_api::terminal_agents::TerminalAgentKind,
    ) -> Result<Self, String> {
        let reporter = self
            .agent_admission
            .admit(self.terminal.clone(), kind)
            .map_err(|e| e.to_string())?;
        self.agent = Some((kind, reporter));
        Ok(self)
    }
    fn with_restore(
        self,
        restore: minipi_api::terminal_agents::TerminalAgentRestore,
    ) -> Result<Self, String> {
        let kind = restore
            .kind()
            .ok_or("unsupported terminal agent restore kind or version")?;
        let mut factory = self.with_agent(kind)?;
        factory.restore = Some(restore);
        Ok(factory)
    }
    fn logging_context(&self) -> Option<(minipi_logging::Logger, minipi_logging::LogContext)> {
        let logger = self.logger.clone()?;
        let parent = logger.reference(
            minipi_logging::IdentityKind::Workspace,
            None,
            &format!(
                "{}:{}",
                self.workspace().backend.as_str(),
                self.workspace().workspace
            ),
        );
        let terminal = logger.reference(
            minipi_logging::IdentityKind::Operation,
            parent.as_ref(),
            self.terminal.as_str(),
        );
        let mut context = minipi_logging::LogContext::new();
        if let Some(parent) = parent {
            context = context.with_reference(minipi_logging::IdentityKind::Workspace, parent);
        }
        if let Some(terminal) = terminal {
            context = context.with_reference(minipi_logging::IdentityKind::Operation, terminal);
        }
        Some((logger, context))
    }
    fn spawn_classified(
        self,
        root: &Path,
    ) -> Result<Arc<Self::Runtime>, minipi_ui_terminal::runtime::TerminalStartError> {
        if root != self.root {
            return Err(minipi_ui_terminal::runtime::TerminalStartError::new(
                "admission",
                "rejected",
                "terminal root disagrees with admitted workspace".into(),
            ));
        }
        let context = self
            .logging_context()
            .map(|(_, context)| context)
            .unwrap_or_default();
        self.spawn_runtime(context).map_err(|error| {
            let (stage, reason) = error
                .downcast_ref::<backend::TerminalStartFailure>()
                .map(|failure| (failure.stage, failure.reason))
                .unwrap_or(("unknown", "unknown"));
            minipi_ui_terminal::runtime::TerminalStartError::new(stage, reason, error.to_string())
        })
    }
    fn spawn(self, root: &Path) -> Result<Arc<Self::Runtime>, String> {
        if root != self.root {
            return Err("terminal root disagrees with admitted workspace".into());
        }
        let context = self
            .logging_context()
            .map(|(_, context)| context)
            .unwrap_or_default();
        self.spawn_runtime(context)
            .map_err(|error| error.to_string())
    }
}

impl ScopedTerminalFactory {
    fn spawn_runtime(
        self,
        context: minipi_logging::LogContext,
    ) -> anyhow::Result<Arc<LocalTerminalRuntime>> {
        let Some((kind, reporter)) = self.agent else {
            return backend::TerminalRuntime::spawn_logged(&self.root, self.logger, context)
                .map(|runtime| Arc::new(LocalTerminalRuntime(runtime, None)));
        };
        let agent = backend::ManagedTerminalAgent::spawn(
            &self.root,
            reporter,
            || {
                let helper = std::env::current_exe().map_err(|e| e.to_string())?;
                let prepared = match &self.restore {
                    Some(saved) => {
                        minipi_terminal_agents::PreparedAgent::restore(saved, &helper, &self.root)
                    }
                    None => {
                        minipi_terminal_agents::PreparedAgent::prepare_in(kind, &helper, &self.root)
                    }
                }?;
                Ok(Box::new(PreparedAgent(prepared)))
            },
            self.logger,
            context,
        )?;
        Ok(Arc::new(LocalTerminalRuntime(agent.runtime(), Some(agent))))
    }
}

impl TerminalFactory for LocalTerminalFactory {
    type Runtime = LocalTerminalRuntime;
    fn spawn(self, root: &Path) -> Result<Arc<Self::Runtime>, String> {
        backend::TerminalRuntime::spawn(root)
            .map(|runtime| Arc::new(LocalTerminalRuntime(runtime, None)))
            .map_err(|error| error.to_string())
    }
}

impl TerminalRuntime for LocalTerminalRuntime {
    type Events = backend::TerminalEvents;
    fn agent_snapshot(&self) -> Option<Arc<minipi_api::terminal_agents::TerminalAgentSnapshot>> {
        self.1.as_ref().map(|agent| agent.snapshot())
    }
    fn with_term<T>(&self, read: impl FnOnce(&mut Term<Self::Events>) -> T) -> T {
        self.0.with_term(read)
    }
    fn take_changed(&self) -> bool {
        let agent_changed = self.1.as_ref().is_some_and(|agent| agent.take_changed());
        self.0.take_changed() || agent_changed
    }
    fn title(&self) -> String {
        self.0.title()
    }
    fn set_default_colors(&self, foreground: Rgb, background: Rgb) {
        self.0.set_default_colors(foreground, background);
    }
    fn default_color(index: usize, defaults: [Rgb; 2]) -> Rgb {
        backend::default_color(index, defaults)
    }
    fn error(&self) -> Option<String> {
        self.0.error()
    }
    fn exited(&self) -> bool {
        self.0.exited()
    }
    fn cleanup_finished(&self) -> bool {
        self.1.as_ref().map_or_else(
            || self.0.cleanup_finished(),
            |agent| agent.cleanup_finished(),
        )
    }
    fn write(&self, bytes: Vec<u8>) -> Result<(), String> {
        self.0.write(bytes)
    }
    fn resize(&self, size: TerminalSize) -> Result<(), String> {
        self.0.resize(backend::TerminalSize {
            rows: size.rows,
            columns: size.columns,
            cell_width: size.cell_width,
            cell_height: size.cell_height,
        })
    }
    fn request_shutdown(&self) {
        if let Some(agent) = &self.1 {
            agent.request_shutdown();
        } else {
            self.0.request_shutdown();
        }
    }
    fn shutdown_until(&self, deadline: Instant) -> Result<(), String> {
        self.1.as_ref().map_or_else(
            || self.0.shutdown_until(deadline),
            |agent| agent.shutdown_until(deadline),
        )
    }
}

#[cfg(test)]
mod tests;
