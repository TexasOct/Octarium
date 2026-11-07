//! In-process startup migration fixtures; never compiled into the default client.
use std::num::NonZeroUsize;

use octarium_host::{AppServices, LocalBackendOwner};
use octarium_ui_app::ports::StartupPort;

use super::*;

#[cfg(feature = "legacy-test-support")]
pub struct LocalStartup(pub AppServices);
#[cfg(feature = "legacy-test-support")]
pub(super) fn available_session_id(
    metadata: &UiStateV3,
    occupied: &std::collections::HashSet<octarium_domain::SessionId>,
    mut allocate: impl FnMut() -> octarium_domain::SessionId,
) -> octarium_domain::SessionId {
    loop {
        let id = allocate();
        if !occupied.contains(&id) && metadata.session_owner(&id).is_none() {
            return id;
        }
    }
}
/// Memory-only one-shot resolver input; stores and policy are captured before
/// foreground publication, without constructing another persistence worker.
#[cfg(feature = "legacy-test-support")]
pub struct LocalStartupRecovery {
    logger: Option<octarium_logging::Logger>,
    metadata_store: UiMetadataStore,
    session_root_override: Option<std::path::PathBuf>,
    runtime_dependencies: octarium_host::RuntimeDependencies,
}
#[cfg(feature = "legacy-test-support")]
impl LocalStartupRecovery {
    pub fn from_services(services: &AppServices) -> Self {
        Self {
            logger: services.runtime_dependencies.logger().cloned(),
            metadata_store: services.metadata_store.clone(),
            session_root_override: services.session_root_override.clone(),
            runtime_dependencies: services.runtime_dependencies.clone(),
        }
    }
}
#[cfg(feature = "legacy-test-support")]
struct ResolverState {
    metadata_store: UiMetadataStore,
    draft_store: DraftStore,
    persistence: PersistenceCoordinator,
    session_root_override: Option<std::path::PathBuf>,
    runtime_dependencies: octarium_host::RuntimeDependencies,
}
#[cfg(feature = "legacy-test-support")]
impl octarium_ui_app::ports::StartupRecovery for LocalStartupRecovery {
    type Resources = LocalStartupResources;
    fn resolve_repaired(self, resources: Self::Resources) -> Self::Resources {
        if resources.owner.is_some()
            || octarium_host::read_adopted_split(&self.metadata_store, &resources.drafts).is_err()
        {
            if let Some(logger) = &self.logger {
                logger.emit(
                    &crate::instrumentation::RECOVERY_RESULT,
                    &resources.metadata.log_context,
                    |f| {
                        f.boolean("owner_before", resources.owner.is_some());
                        f.boolean("owner_after", resources.owner.is_some());
                        f.boolean("skipped", true);
                    },
                );
            }
            return resources;
        }
        let original_context = resources.metadata.log_context.clone();
        let StartupResources {
            request_id,
            writer,
            drafts,
            ..
        } = resources;
        let state = ResolverState {
            metadata_store: self.metadata_store,
            draft_store: drafts,
            persistence: writer
                .legacy
                .expect("local recovery retains its metadata worker")
                .0,
            session_root_override: self.session_root_override,
            runtime_dependencies: self.runtime_dependencies,
        };
        let resolve =
            || resolve_native(state, request_id, writer.activated, writer.activated_store);
        let resources = if let Some(logger) = &self.logger {
            octarium_logging::LogScope::new(logger.clone(), original_context).run(resolve)
        } else {
            resolve()
        };
        if let Some(logger) = &self.logger {
            logger.emit(
                &crate::instrumentation::RECOVERY_RESULT,
                &resources.metadata.log_context,
                |f| {
                    f.boolean("owner_before", false);
                    f.boolean("owner_after", resources.owner.is_some());
                    f.boolean("skipped", false);
                },
            );
        }
        resources
    }
}
#[cfg(feature = "legacy-test-support")]
impl StartupPort for LocalStartup {
    type Resources = LocalStartupResources;
    fn resolve(self, request_id: u64) -> Self::Resources {
        let services = self.0;
        resolve_native(
            ResolverState {
                metadata_store: services.metadata_store,
                draft_store: services.draft_store,
                persistence: services.persistence,
                session_root_override: services.session_root_override,
                runtime_dependencies: services.runtime_dependencies,
            },
            request_id,
            None,
            None,
        )
    }
}
#[cfg(feature = "legacy-test-support")]
fn resolve_native(
    services: ResolverState,
    request_id: u64,
    retained_activated: Option<ClientPreferenceCoordinator>,
    retained_store: Option<(SplitStorePaths, String)>,
) -> LocalStartupResources {
    let logger = services.runtime_dependencies.logger().cloned();
    let log_context = octarium_logging::LogScope::capture()
        .map(|scope| scope.context().clone())
        .unwrap_or_default();
    let syntax_directory = paths_for_metadata_store(&services.metadata_store)
        .root()
        .join("syntax-resources");
    let activated = octarium_host::activate_for_desktop_with_logger(
        &services.metadata_store,
        &services.draft_store,
        logger.as_ref(),
    );
    let mut backend_error = activated.as_ref().err().map(ToString::to_string);
    let startup_fonts = activated
        .as_ref()
        .map(|adopted| adopted.published.client_state.fonts.clone())
        .unwrap_or_default();
    let startup_syntax = activated
        .as_ref()
        .map(|adopted| adopted.published.client_state.syntax_themes.clone())
        .unwrap_or_default();
    let restore = |workset: &octarium_domain::workspace::WorkspaceDefinition,
                   project: &octarium_domain::workspace::ProjectMetadata| {
        octarium_store::files::WorkspaceService::for_workspace(
            project.id.as_path(),
            workset.id.clone(),
        )
    };
    let restored = match &activated {
        Ok(adopted) => services.metadata_store.load_workspace_from(
            client_view_from_published(&adopted.published),
            false,
            None,
            restore,
        ),
        Err(_) => services.metadata_store.load_workspace_with(restore),
    };
    let mut workspace_error = None;
    let mut file_service = None;
    let root = match restored.selected {
        SelectedWorkspaceRestore::Restored { resolver, .. } => {
            let root = resolver.root().to_path_buf();
            file_service = Some(resolver);
            Some(root)
        }
        SelectedWorkspaceRestore::Unavailable {
            workspace_id,
            error,
        } => {
            workspace_error = Some(format!("Workspace {workspace_id} is unavailable: {error}"));
            None
        }
        SelectedWorkspaceRestore::ResolverMismatch {
            selected_workspace,
            resolver_workspace,
        } => {
            workspace_error = Some(format!(
                "Workspace {selected_workspace} was not restored because the available service belongs to {resolver_workspace}"
            ));
            None
        }
        _ => None,
    };
    let restored_readback = root
        .as_ref()
        .and(restored.load.metadata.active_workspace.as_ref())
        .and_then(|id| restored.load.metadata.snapshots.get(id))
        .map(|snapshot| {
            (
                snapshot.workspace_id.clone(),
                crate::loader::capture::restored_saved(snapshot, &restored.load.metadata),
            )
        })
        .into_iter()
        .collect();
    let writer_authority = retained_store.or_else(|| {
        activated.as_ref().ok().map(|adopted| {
            (
                paths_for_metadata_store(&services.metadata_store),
                adopted.generation.clone(),
            )
        })
    });
    let mut writer = StartupWriters {
        activated_store: writer_authority.clone(),
        metadata: restored.load.metadata.clone(),
        layout_authority: None,
        backend_id: None,
        legacy: Some(LocalClientWriter(services.persistence)),
        activated: retained_activated.or_else(|| {
            activated.as_ref().ok().map(|adopted| {
                ClientPreferenceCoordinator::new(ClientPreferenceStore::new(
                    paths_for_metadata_store(&services.metadata_store),
                    &adopted.generation,
                ))
            })
        }),
    };
    if let Some(legacy) = &mut writer.legacy {
        legacy.0.set_logger(logger.clone());
    }
    if let Some(activated) = &mut writer.activated {
        activated.set_logger(logger.clone());
    }
    let mut owner = activated.ok().and_then(|_| {
        match LocalBackendOwner::open(
            &services.metadata_store,
            &services.draft_store,
            services.session_root_override.clone(),
            services.runtime_dependencies,
            NonZeroUsize::new(64).unwrap(),
        ) {
            Ok(owner) => Some(LocalWorkspaces(owner.into())),
            Err(error) => {
                backend_error = Some(error.to_string());
                None
            }
        }
    });
    let mut selected = None;
    if let (Some(activated), Some(owner)) = (&mut writer.activated, &owner)
        && let Some(local) = owner.0.local()
    {
        activated.set_snapshot_registry(local.registry());
    }
    writer.backend_id = owner.as_ref().map(|owner| owner.0.backend_id().clone());
    writer.layout_authority = owner.as_ref().and_then(|owner| {
        let local = owner.0.local()?;
        writer_authority.filter(|(paths, generation)| {
            generation == local.generation()
                && paths.client_state_path(generation)
                    == local.paths().client_state_path(local.generation())
        })
    });
    if let (Some(owner), Some(root), Some(workspace)) = (
        &mut owner,
        root,
        restored.load.metadata.active_workspace.clone(),
    ) {
        let workspace = octarium_api::WorkspaceKey {
            backend: owner.0.backend_id().clone(),
            workspace,
        };
        let result = owner
            .0
            .acquire_workspace(workspace.clone())
            .and_then(|token| {
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    match owner.0.poll_workspace(&token)? {
                        crate::workspaces::WorkspaceAcquirePoll::Ready { binding, handle } => {
                            break Ok((token, binding, handle));
                        }
                        crate::workspaces::WorkspaceAcquirePoll::Failed(error) => {
                            break Err(error);
                        }
                        _ if Instant::now() >= deadline => {
                            break Err(octarium_api::BackendError::new(
                                octarium_api::ErrorCode::DeadlineExceeded,
                                "workspace acquisition timed out",
                            ));
                        }
                        _ => std::thread::sleep(Duration::from_millis(2)),
                    }
                }
            });
        match result {
            Ok((token, binding, handle)) => match owner.0.session_storage_root(&root) {
                Ok(session_root) => {
                    selected = Some(StartupScope {
                        workspace,
                        token,
                        binding,
                        handle,
                        workspace_root: root,
                        session_root,
                    })
                }
                Err(error) => backend_error = Some(error.to_string()),
            },
            Err(error) => backend_error = Some(error.to_string()),
        }
    }
    if let Some(logger) = &logger {
        logger.emit(
            &crate::instrumentation::STARTUP_RESOLVED,
            &log_context,
            |f| {
                f.boolean("owner_present", owner.is_some());
                f.boolean("selection_present", selected.is_some());
                f.boolean(
                    "error_present",
                    backend_error.is_some() || workspace_error.is_some(),
                );
                f.unsigned(
                    "project_count",
                    restored.load.metadata.projects.len() as u64,
                );
                f.unsigned(
                    "workspace_count",
                    restored.load.metadata.workspaces.len() as u64,
                );
                f.boolean("metadata_changed", restored.load.metadata_changed);
            },
        );
    }
    StartupResources {
        request_id,
        metadata: LocalStartupView {
            logger: logger.clone(),
            log_context: log_context.clone(),
            syntax_directory,
            file_service: file_service.map(|service| service.with_logger(logger.clone())),
            file_delivery: Default::default(),
            restored: restored_readback,
            preferences: octarium_ui_app::client::StartupPreferences {
                preferences: octarium_ui_app::client::Preferences {
                    appearance: restored.load.metadata.appearance,
                    theme_preset: restored.load.metadata.theme_preset,
                    locale_override: restored.load.metadata.locale_override.clone(),
                },
                fonts: startup_fonts,
                syntax: startup_syntax,
                diagnostic: restored
                    .load
                    .diagnostic
                    .as_ref()
                    .map(|diagnostic| diagnostic.message.clone()),
                metadata_changed: restored.load.metadata_changed,
            },
            workspaces: octarium_ui_app::client::StartupWorkspaces {
                projects: restored.load.metadata.projects.values().cloned().collect(),
                workspaces: restored
                    .load
                    .metadata
                    .workspaces
                    .values()
                    .cloned()
                    .collect(),
                navigation: octarium_ui_app::client::Navigation {
                    project_order: restored.load.metadata.project_order.clone(),
                    workspace_order: restored.load.metadata.workspace_order.clone(),
                    active_workspace: restored.load.metadata.active_workspace.clone(),
                },
            },
        },
        owner,
        writer,
        drafts: services.draft_store,
        selected,
        workspace_error,
        backend_error,
    }
}

impl StartupWriters {
    pub(super) fn register_local_session(
        &mut self,
        owner: &LocalWorkspaces,
        token: &crate::workspaces::WorkspaceAcquireToken,
        _occupied_catalog_ids: &std::collections::HashSet<octarium_domain::SessionId>,
    ) -> Result<octarium_domain::SessionSummary, String> {
        let key = token.workspace();
        if self
            .layout_authority
            .as_ref()
            .is_none_or(|(paths, generation)| {
                owner.0.local().is_none_or(|local| {
                    generation != local.generation()
                        || paths.client_state_path(generation)
                            != local.paths().client_state_path(local.generation())
                })
            })
        {
            return Err("activated workspace layout owner is unavailable".into());
        }
        let root = self
            .metadata
            .snapshots
            .get(&key.workspace)
            .ok_or("workspace snapshot is unavailable")?
            .workspace_root
            .clone();
        let id = available_session_id(
            &self.metadata,
            _occupied_catalog_ids,
            octarium_domain::SessionId::new_provisional,
        );
        let mut candidate = self.metadata.clone();
        candidate
            .assign_session(&key.workspace, id.clone())
            .map_err(|error| error.to_string())?;
        candidate.validate().map_err(|error| error.to_string())?;
        self.activated
            .as_mut()
            .ok_or("activated client workspace writer is unavailable")?
            .schedule_navigation(ClientNavigation {
                backend_id: key.backend.clone(),
                project_order: candidate.project_order.clone(),
                workspace_order: candidate.workspace_order.clone(),
                active_workspace: candidate.active_workspace.clone().map(|workspace| {
                    octarium_api::WorkspaceKey {
                        backend: key.backend.clone(),
                        workspace,
                    }
                }),
            })?;
        if let Some(legacy) = &mut self.legacy {
            legacy.0.schedule(candidate.clone())?;
        }
        self.metadata = candidate;
        Ok(octarium_domain::SessionSummary {
            id,
            session_file: None,
            workspace_root: root,
            name: None,
            name_display: None,
            first_message: None,
            last_activity: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            runtime_state: Default::default(),
            unread_activity: false,
        })
    }
}
