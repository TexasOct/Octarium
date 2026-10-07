use crate::ui::app::AppView;
use crate::ui::settings::appearance::PendingThemeOverrides;
use crate::ui::shell::close::{CloseFlush, SessionShutdown};
use crate::ui::workspace;
use crate::ui::workspace::files::mount_files_surface;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use crate::files::WorkspaceService;
use crate::persistence::{
    SelectedWorkspaceRestore, UiMetadataStore, UiStateV3, WorkspaceMetadataLoad,
    WorkspaceRestoreLoad,
};
use crate::pi::history::index::default_session_root;
use crate::pi::runtime::RuntimeSupervisor;

use gpui_kit::{App, Context, Window};

use crate::theme::{self};
use crate::ui::sessions::controller::SessionController;
use crate::workspaces::dock::{RestoredTabDescriptor, WorkspaceSnapshotAdapter};

/// The outcome of resolving the persisted workspace selection at startup.
///
/// `workspace_service` is the exact validated service for the persisted
/// `active_workspace`, and `workspace_root`/`session_root` are derived from it.
/// An unselected or unreachable workspace leaves all three empty so the shell
/// cannot silently promote the process current directory into a workspace.
pub(in crate::ui) struct StartupMetadataResult {
    pub(in crate::ui) request_id: u64,
    pub(in crate::ui) workspace_service: Option<WorkspaceService>,
    pub(in crate::ui) restored_tabs: Vec<RestoredTabDescriptor>,
    pub(in crate::ui) workspace_root: Option<PathBuf>,
    pub(in crate::ui) session_root: Option<PathBuf>,
    pub(in crate::ui) workspace_error: Option<String>,
    pub(in crate::ui) load: WorkspaceMetadataLoad,
}

/// Resolves the persisted workspace selection into the service to mount.
///
/// The resolver factory only ever sees the persisted `active_workspace`; the
/// process current directory is never consulted. A missing or rejected
/// selection therefore yields no service instead of an implicit fallback, and
/// `SelectedWorkspaceRestore::Unavailable` keeps the structurally valid
/// metadata selected rather than quarantining it.
pub(in crate::ui) fn resolve_startup_metadata(
    request_id: u64,
    metadata_store: &UiMetadataStore,
    session_root_override: Option<PathBuf>,
) -> StartupMetadataResult {
    let WorkspaceRestoreLoad { load, selected } =
        metadata_store.load_workspace_with(|workset, project| {
            WorkspaceService::for_workspace(project.id.as_path(), workset.id.clone())
        });

    let mut workspace_error = None;
    let (workspace_service, workspace_root) = match selected {
        SelectedWorkspaceRestore::Unselected => (None, None),
        SelectedWorkspaceRestore::Restored { resolver, .. } => {
            let root = resolver.root().to_path_buf();
            (Some(resolver), Some(root))
        }
        SelectedWorkspaceRestore::Unavailable {
            workspace_id,
            error,
        } => {
            workspace_error = Some(format!("Workspace {workspace_id} is unavailable: {error}"));
            (None, None)
        }
        SelectedWorkspaceRestore::ResolverMismatch {
            selected_workspace,
            resolver_workspace,
        } => {
            workspace_error = Some(format!(
                "Workspace {selected_workspace} was not restored because the available service belongs to {resolver_workspace}"
            ));
            (None, None)
        }
        // The document was already reset to the unselected default and its
        // `InvalidRestore` diagnostic becomes the banner.
        SelectedWorkspaceRestore::InvalidRestore => (None, None),
    };

    let restored_tabs = workspace_service
        .as_ref()
        .and_then(|service| {
            load.metadata.active_workspace.as_ref().and_then(|id| {
                load.metadata.snapshots.get(id).and_then(|snapshot| {
                    WorkspaceSnapshotAdapter::validate_for_restore(snapshot, service, |_| true)
                        .ok()
                        .map(|validated| validated.tabs().to_vec())
                })
            })
        })
        .unwrap_or_default();

    let session_root = workspace_root.as_ref().map(|root| {
        session_root_override
            .clone()
            .or_else(|| default_session_root(root))
            .unwrap_or_else(|| root.join(".pi-sessions"))
    });

    StartupMetadataResult {
        request_id,
        workspace_service,
        restored_tabs,
        workspace_root,
        session_root,
        workspace_error,
        load,
    }
}

impl AppView {
    pub(in crate::ui) fn apply_startup_metadata(
        &mut self,
        result: StartupMetadataResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.saved.startup_metadata_request != Some(result.request_id)
            || self.workspace.workspace_switch_state.is_some()
            || self.workspace.pending_workspace_switch.is_some()
        {
            return;
        }
        self.saved.startup_metadata_request = None;
        self.workspace.workspace_switch_generation =
            self.workspace.workspace_switch_generation.wrapping_add(1);
        self.workspace.pending_workspace_switch = None;

        let pending_theme_overrides = self.appearance.pending_theme_overrides;
        let has_pending_theme_overrides = pending_theme_overrides.has_any();
        self.saved.metadata = result.load.metadata;
        pending_theme_overrides.merge_into(&mut self.saved.metadata);
        let has_pending_locale_override =
            self.locale.apply_loaded_metadata(&mut self.saved.metadata);
        theme::apply_theme(
            self.saved.metadata.theme_preset,
            self.saved.metadata.appearance,
            window,
            cx,
        );
        window.refresh();

        self.workspace.workspace_root = result.workspace_root;
        self.workspace.session_root = result.session_root;
        // A selected, restored workspace is the only place this controller may
        // be constructed. It takes sole ownership of the shared supervisor.
        // No unselected workspace can start Pi against the process cwd.
        self.session_ui.bound_panels.clear();
        self.workspace.workspace_dock = None;
        self.session_ui.sessions = self
            .workspace
            .session_root
            .clone()
            .filter(|_| self.workspace.workspace_root.is_some())
            .map(|root| {
                #[cfg(test)]
                let fixture = self.opening_controller_factory.take();
                #[cfg(test)]
                let mut controller = if let Some(factory) = fixture {
                    factory(root)
                } else {
                    SessionController::new(
                        RuntimeSupervisor::new(RuntimeSupervisor::default_pi_path()),
                        root,
                    )
                };
                #[cfg(not(test))]
                let mut controller = SessionController::new(
                    RuntimeSupervisor::new(RuntimeSupervisor::default_pi_path()),
                    root,
                );
                let wake = Arc::clone(&self.background.session_wake);
                controller.set_worker_wake(Arc::new(move || wake.send()));
                Rc::new(RefCell::new(controller))
            });
        self.saved.metadata_ready = true;
        self.shell.banner = result
            .load
            .diagnostic
            .map(|diagnostic| diagnostic.to_string())
            .or(result.workspace_error);

        if let Some(service) = result.workspace_service {
            let restored_tabs = result.restored_tabs;
            if let Some(snapshot) = self
                .saved
                .metadata
                .snapshots
                .get(&service.workspace_id().expect("bound workset"))
            {
                self.shell.shell_panels.session_width = snapshot.navigator_width;
                self.shell.shell_panels.session_visible = snapshot.navigator_visible;
                self.shell.shell_panels.workspace_width = snapshot.files_panel_width;
                self.shell.shell_panels.workspace_visible = snapshot.files_panel_visible;
            }
            let surface = mount_files_surface(service, &self.saved.metadata, window, cx);
            let copy_locale = self.locale.resolved_locale();
            let translator =
                std::rc::Rc::new(std::cell::RefCell::new(crate::i18n::I18n::new(copy_locale)));
            let copy: crate::ui::files::FilesCopy = std::rc::Rc::new(move |text| {
                crate::ui::files::copy::translate(&mut translator.borrow_mut(), text)
            });
            surface.update(cx, |surface, cx| surface.set_copy(copy, cx));
            self.install_files_surface(surface, window, cx);
            let mut dock = workspace::dock::WorkspaceDock::new(window, cx);
            if let Some(snapshot) = self
                .saved
                .metadata
                .active_workspace
                .as_ref()
                .and_then(|id| self.saved.metadata.snapshots.get(id))
                && let Err(error) = dock.load(snapshot.dock.clone(), window, cx)
            {
                self.shell.banner = Some(format!("Could not restore workspace layout: {error}"));
            }
            self.workspace.workspace_dock = Some(dock);
            self.restore_workspace_drafts(window, cx);
            self.restore_workspace_tabs(restored_tabs, window, cx);
        }

        self.apply_locale_to_retained(window, cx);

        if (result.load.metadata_changed
            || has_pending_theme_overrides
            || has_pending_locale_override)
            && let Err(error) = self.schedule_snapshot()
        {
            self.locale.save_error = Some(error);
        }
        self.appearance.pending_theme_overrides = PendingThemeOverrides::default();
        self.start_catalog_load();
        if self.file_ui.file_close_requested {
            self.defer_file_close_progress(window, cx);
        }
        cx.notify();
    }

    /// Returns whether persisted metadata is frozen for native close.
    ///
    /// The freeze begins with the close request, not when the coordinator is
    /// taken. A cancelled dirty-file close clears `file_close_requested` and
    /// makes metadata editable again. Once the final flush starts, the freeze
    /// remains in place until the window is removed.
    pub(in crate::ui) fn is_closing(&self) -> bool {
        self.file_ui.file_close_requested
            || !matches!(self.shutdown.session_shutdown, SessionShutdown::Idle)
            || !matches!(self.shutdown.close_flush, CloseFlush::Idle)
            || self.shutdown.window_remove_scheduled
    }

    /// Rejects a persisted-state mutation after native close has begun.
    pub(in crate::ui) fn reject_persisted_mutation_while_closing(
        &mut self,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_closing() && !self.workspace_switch_committing() {
            return false;
        }
        self.shell.banner = Some(if self.is_closing() {
            "Saved settings cannot change while the window is closing".into()
        } else {
            "Saved settings cannot change while resources are closing".into()
        });
        cx.notify();
        true
    }

    /// Schedules the current snapshot for background persistence.
    pub(in crate::ui) fn schedule_snapshot(&mut self) -> Result<(), String> {
        if let Some(persistence) = self.saved.persistence.as_mut() {
            persistence.schedule(self.saved.metadata.clone())?;
            return Ok(());
        }
        if matches!(self.shutdown.close_flush, CloseFlush::Settled(_))
            || self.shutdown.window_remove_scheduled
        {
            return Ok(());
        }
        Err("GUI metadata persistence coordinator is unavailable".to_owned())
    }

    pub(in crate::ui) fn schedule_candidate_metadata(
        &mut self,
        candidate: UiStateV3,
    ) -> Result<(), String> {
        if self.is_closing() || self.workspace_switch_committing() {
            return Err(if self.is_closing() {
                "Saved settings cannot change while the window is closing".into()
            } else {
                "Saved settings cannot change while resources are closing".into()
            });
        }
        candidate.validate().map_err(|error| error.to_string())?;
        let Some(persistence) = self.saved.persistence.as_mut() else {
            return Err("GUI metadata persistence coordinator is unavailable".into());
        };
        persistence.schedule(candidate.clone())?;
        self.saved.metadata = candidate;
        Ok(())
    }

    pub(in crate::ui) fn capture_selected_workspace_snapshot(
        &self,
        candidate: &mut UiStateV3,
        cx: &App,
    ) -> Result<(), String> {
        let Some(id) = self.saved.metadata.active_workspace.as_ref() else {
            return Ok(());
        };
        let Some(mut snapshot) = candidate.snapshots.get(id).cloned() else {
            return Ok(());
        };
        if let Some(dock) = self.workspace.workspace_dock.as_ref() {
            snapshot.dock = dock.dump(cx);
        }
        if let Some(surface) = self.file_ui.files_surface.as_ref() {
            snapshot.expanded_paths = surface.read(cx).expanded_paths(cx);
        }
        snapshot.navigator_width = self.shell.shell_panels.session_width;
        snapshot.navigator_visible = self.shell.shell_panels.session_visible;
        snapshot.files_panel_width = self.shell.shell_panels.workspace_width;
        snapshot.files_panel_visible = self.shell.shell_panels.workspace_visible;
        candidate
            .update_snapshot(snapshot)
            .map_err(|error| error.to_string())
    }
}

/// Retained saved state owned by this UI feature.
pub(in crate::ui) struct SavedUiState {
    /// Owned by the shell until the close path takes it for the final flush.
    pub(in crate::ui) persistence: Option<crate::persistence::PersistenceCoordinator>,
    pub(in crate::ui) metadata: crate::persistence::UiStateV3,
    pub(in crate::ui) draft_store: crate::persistence::DraftStore,
    pub(in crate::ui) metadata_ready: bool,
    pub(in crate::ui) startup_metadata_request: Option<u64>,
}
