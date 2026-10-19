//! Retains the original Backend runtime until its real cleanup settles.
use alacritty_terminal::{Term, vte::ansi::Rgb};
use minipi_backend::terminal as backend;
use minipi_terminal_ui::runtime::{TerminalFactory, TerminalRuntime, TerminalSize};
use std::{path::Path, sync::Arc, time::Instant};

pub struct LocalTerminalFactory;
pub struct LocalTerminalRuntime(Arc<backend::TerminalRuntime>);

/// An admitted start, not a completed spawn or a revocable backend lease.
pub struct ScopedTerminalFactory {
    root: std::path::PathBuf,
    token: minipi_backend::app::WorkspaceAcquireToken,
    terminal: minipi_domain::workspace::WorkspaceTerminalId,
}
impl ScopedTerminalFactory {
    pub fn workspace(&self) -> &minipi_api::WorkspaceKey {
        self.token.workspace()
    }
    pub fn terminal(&self) -> &minipi_domain::workspace::WorkspaceTerminalId {
        &self.terminal
    }
}
impl crate::startup::NativeStartupResources {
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
            root: scope.workspace_root.clone(),
            token: scope.token.clone(),
            terminal,
        })
    }
}
impl TerminalFactory for ScopedTerminalFactory {
    type Runtime = LocalTerminalRuntime;
    fn spawn(self, root: &Path) -> Result<Arc<Self::Runtime>, String> {
        if root != self.root {
            return Err("terminal root disagrees with admitted workspace".into());
        }
        LocalTerminalFactory.spawn(&self.root)
    }
}

impl TerminalFactory for LocalTerminalFactory {
    type Runtime = LocalTerminalRuntime;
    fn spawn(self, root: &Path) -> Result<Arc<Self::Runtime>, String> {
        backend::TerminalRuntime::spawn(root)
            .map(|runtime| Arc::new(LocalTerminalRuntime(runtime)))
            .map_err(|error| error.to_string())
    }
}

impl TerminalRuntime for LocalTerminalRuntime {
    type Events = backend::TerminalEvents;
    fn with_term<T>(&self, read: impl FnOnce(&mut Term<Self::Events>) -> T) -> T {
        self.0.with_term(read)
    }
    fn take_changed(&self) -> bool {
        self.0.take_changed()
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
        self.0.cleanup_finished()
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
        self.0.request_shutdown();
    }
    fn shutdown_until(&self, deadline: Instant) -> Result<(), String> {
        self.0.shutdown_until(deadline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn adapter_shutdown_waits_for_real_pty_cleanup() {
        let root = std::env::current_dir().unwrap();
        let runtime = LocalTerminalFactory.spawn(&root).unwrap();
        runtime
            .resize(TerminalSize {
                rows: 30,
                columns: 100,
                ..TerminalSize::default()
            })
            .unwrap();
        let resize_deadline = Instant::now() + Duration::from_secs(5);
        let dimensions = loop {
            let dimensions = runtime.with_term(|term| {
                use alacritty_terminal::grid::Dimensions;
                (term.screen_lines(), term.columns())
            });
            if dimensions == (30, 100) || Instant::now() >= resize_deadline {
                break dimensions;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        runtime.request_shutdown();
        runtime
            .shutdown_until(Instant::now() + Duration::from_secs(5))
            .unwrap();
        assert!(runtime.cleanup_finished());
        assert_eq!(dimensions, (30, 100));
    }
}
