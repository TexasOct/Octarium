//! Original scoped request ownership; actual completion establishes eligibility.
use minipi_api::{Query, QueryResult, RequestHandle, RequestPoll, WorkspaceKey};
use minipi_backend::app::WorkspaceAcquireToken;

use crate::startup::NativeStartupResources;
pub struct SeedDiscovery {
    handle: minipi_api::BackendHandle,
    prior: Option<minipi_backend::workspaces::dock::WorkspaceSnapshot>,
    request: RequestHandle<QueryResult>,
    token: WorkspaceAcquireToken,
    workspace: WorkspaceKey,
    cancelled: bool,
    settled: bool,
}
pub use minipi_ui_app::client::DiscoveryReadback as SeedReadback;
impl minipi_ui_app::client::SessionDiscovery for NativeStartupResources {
    fn project_settings_reader(&self) -> Option<minipi_ui_app::client::ProjectSettingsReader> {
        let reader = self.0.owner.as_ref()?.0.project_settings_reader();
        Some(std::sync::Arc::new(move |project| {
            let reader = reader.clone();
            Box::pin(async move { reader(project.as_path()).map(project_settings_snapshot) })
        }))
    }
    fn begin_discovery(
        &self,
    ) -> Result<Option<Box<dyn minipi_ui_app::client::DiscoveryRequest<Self>>>, String> {
        if self.0.selected.is_none() {
            return Ok(None);
        }
        self.begin_seed_discovery().map(|request| {
            Some(Box::new(request) as Box<dyn minipi_ui_app::client::DiscoveryRequest<Self>>)
        })
    }
}
impl minipi_ui_app::client::DiscoveryRequest<NativeStartupResources> for SeedDiscovery {
    fn poll(&mut self, resources: &NativeStartupResources) -> Result<Option<SeedReadback>, String> {
        SeedDiscovery::poll(self, resources)
    }
    fn cancel(&mut self) -> Result<minipi_api::Cancellation, String> {
        SeedDiscovery::cancel(self)
    }
}
impl NativeStartupResources {
    pub fn begin_seed_discovery(&self) -> Result<SeedDiscovery, String> {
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
        if !owner.0.workspace_tokens().contains(&scope.token) {
            return Err("workspace acquisition is no longer current".into());
        }
        let handle = owner
            .0
            .workspace_handle(&scope.workspace)
            .map_err(|error| error.to_string())?;
        let request = handle
            .query(Query::DiscoverSessions {
                workspace: scope.workspace.clone(),
            })
            .map_err(|error| error.to_string())?;
        Ok(SeedDiscovery {
            handle,
            prior: self
                .0
                .writer
                .metadata
                .snapshots
                .get(&scope.workspace.workspace)
                .cloned(),
            request,
            token: scope.token.clone(),
            workspace: scope.workspace.clone(),
            cancelled: false,
            settled: false,
        })
    }
}
impl SeedDiscovery {
    pub fn cancel(&mut self) -> Result<minipi_api::Cancellation, String> {
        self.cancelled = true;
        self.handle
            .cancel(self.request.id())
            .map_err(|error| error.to_string())
    }
    pub fn poll(
        &mut self,
        resources: &NativeStartupResources,
    ) -> Result<Option<SeedReadback>, String> {
        if self.settled {
            return Ok(None);
        }
        let valid =
            resources.0.selected.as_ref().is_some_and(|scope| {
                scope.token == self.token && scope.workspace == self.workspace
            }) && resources.0.owner.as_ref().is_some_and(|owner| {
                owner.0.workspace_tokens().contains(&self.token)
                    && owner.0.workspace_handle(&self.workspace).is_ok()
            });
        if !valid {
            self.cancelled = true;
        }
        let RequestPoll::Ready(result) =
            self.request.try_poll().map_err(|error| error.to_string())?
        else {
            return Ok(None);
        };
        self.settled = true;
        if self.cancelled {
            return Err("discovery adoption cancelled or scope retired".into());
        }
        let QueryResult::Sessions(records) = result.map_err(|error| error.to_string())? else {
            return Err("unexpected discovery result".into());
        };
        let metadata = &resources.0.writer.metadata;
        let mut owned = Vec::new();
        let mut unowned = Vec::new();
        for record in records {
            if record.key.workspace != self.workspace || record.key.session != record.summary.id {
                return Err("catalog record disagrees with current scope".into());
            }
            match metadata.session_owner(&record.summary.id) {
                Some(owner) if owner == &self.workspace.workspace => owned.push(record.summary),
                None => unowned.push(record.summary),
                _ => {}
            }
        }
        let catalog = owned
            .iter()
            .map(|summary| (summary.id.clone(), summary.clone()))
            .collect();
        let eligible = self
            .prior
            .as_ref()
            .map(|snapshot| {
                crate::capture::restored_with_catalog(snapshot, metadata, Some(&catalog)).sessions
            })
            .unwrap_or_default();
        Ok(Some(SeedReadback {
            catalog: minipi_ui_app::client::DiscoveredCatalog { owned, unowned },
            eligible,
        }))
    }
}
impl Drop for SeedDiscovery {
    fn drop(&mut self) {
        if !self.settled {
            let _ = self.handle.cancel(self.request.id());
        }
    }
}

/// Project defaults, not any previously selected session's local/history state.
fn project_settings_snapshot(
    settings: minipi_agent::ModelCatalog,
) -> minipi_api::snapshots::SettingsSnapshot {
    use minipi_api::{
        commands::{ModelChoice, ThinkingChoice},
        snapshots::{ModelOption, SelectedModel, Selection, SettingsSnapshot},
    };
    let identity = |m: &minipi_agent::ModelIdentity| ModelChoice {
        provider: m.provider.clone(),
        id: m.id.clone(),
    };
    let models: Vec<_> = settings
        .models
        .iter()
        .map(|model| ModelOption {
            identity: identity(&model.identity()),
            name: model.name.clone(),
            reasoning: model.reasoning,
            context_window: model
                .metadata
                .get("contextWindow")
                .and_then(|value| value.as_u64()),
            levels: settings
                .capabilities
                .iter()
                .find(|c| c.model == model.identity())
                .into_iter()
                .flat_map(|c| &c.levels)
                .map(|l| ThinkingChoice(l.as_str().to_owned()))
                .collect(),
        })
        .collect();
    let selected = settings.default.model.as_ref().map(identity);
    let metadata = models
        .iter()
        .find(|m| Some(&m.identity) == selected.as_ref());
    SettingsSnapshot {
        local: Some(Selection {
            model: selected.clone(),
            selected_model: metadata.map(|m| SelectedModel {
                identity: m.identity.clone(),
                name: m.name.clone(),
                reasoning: m.reasoning,
                context_window: m.context_window,
            }),
            thinking: settings
                .default
                .thinking
                .map(|l| ThinkingChoice(l.as_str().to_owned())),
        }),
        levels_model: selected,
        levels: metadata.map(|m| m.levels.clone()).unwrap_or_default(),
        models,
        catalog_loaded: true,
        ..Default::default()
    }
}

#[cfg(test)]
mod project_settings_tests {
    use super::*;

    #[test]
    fn native_project_reader_works_without_selected_workspace_and_preserves_registration() {
        use minipi_backend::{
            app::{AppServices, RuntimeDependencies, StartupConfig},
            persistence::{UiMetadataStore, UiStateV3},
        };
        use minipi_domain::workspace::{ProjectId, ProjectMetadata};
        use minipi_ui_app::{client::SessionDiscovery as _, ports::StartupPort as _};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir(&root).unwrap();
        let project = ProjectId::from_persisted_path(&root).unwrap();
        let store = UiMetadataStore::new(dir.path().join("metadata.json"));
        let mut state = UiStateV3::default();
        state.projects.insert(
            project.clone(),
            ProjectMetadata {
                id: project.clone(),
                display_name: "Project".into(),
                description: None,
            },
        );
        state.project_order.push(project.clone());
        store.save(&state).unwrap();
        let expected = root.clone();
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = calls.clone();
        let dependencies = RuntimeDependencies::from_catalog(
            || panic!("settings cannot compose a runtime"),
            std::sync::Arc::new(minipi_pi::agent::catalog::PiCatalog::with_model_reader(
                std::sync::Arc::new(move |root| {
                    assert_eq!(root, expected);
                    counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Ok(minipi_agent::ModelCatalog {
                        models: vec![],
                        capabilities: vec![],
                        default: minipi_agent::ModelDefaults {
                            model: None,
                            thinking: None,
                        },
                    })
                }),
            )),
        );
        let services = AppServices::from_config_with_runtime_dependencies(
            StartupConfig {
                metadata_path: store.path().to_path_buf(),
                session_root_override: Some(dir.path().join("sessions")),
            },
            dependencies,
        );
        let resources =
            NativeStartupResources::new(crate::startup::LocalStartup(services).resolve(1));
        assert!(resources.0.selected.is_none());
        let owner = resources.0.owner.as_ref().unwrap();
        assert!(owner.0.workspace_tokens().is_empty());
        let before = owner.0.registry().snapshot();
        let reader = resources
            .project_settings_reader()
            .expect("available without a workspace");
        let mut read = reader(project);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        let std::task::Poll::Ready(result) = read.as_mut().poll(&mut cx) else {
            panic!("captured synchronous read")
        };
        assert!(result.unwrap().catalog_loaded);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(owner.0.workspace_tokens().is_empty());
        assert_eq!(owner.0.registry().snapshot().projects, before.projects);
        assert!(owner.0.registry().snapshot().workspaces.is_empty());
        assert!(!dir.path().join("sessions").exists());
    }

    #[test]
    fn project_catalog_projection_preserves_defaults_and_each_models_exact_levels() {
        let settings: minipi_agent::ModelCatalog = serde_json::from_value(serde_json::json!({
            "models": [
                { "provider": "p", "id": "a", "name": "A", "reasoning": true, "contextWindow": 1000 },
                { "provider": "p", "id": "b", "name": "B", "reasoning": true }
            ],
            "capabilities": [
                { "model": { "provider": "p", "id": "a" }, "levels": ["low", "high"], "defaultThinking": "high", "isVirtual": false, "continuationThinking": "low" },
                { "model": { "provider": "p", "id": "b" }, "levels": ["off", "max"], "defaultThinking": "max", "isVirtual": true, "continuationThinking": "max" }
            ],
            "default": { "model": { "provider": "p", "id": "b" }, "thinking": "max" }
        })).unwrap();
        let snapshot = project_settings_snapshot(settings);
        assert_eq!(snapshot.models[0].context_window, Some(1000));
        assert_eq!(
            snapshot.models[0]
                .levels
                .iter()
                .map(|l| l.0.as_str())
                .collect::<Vec<_>>(),
            ["low", "high"]
        );
        assert_eq!(
            snapshot.models[1]
                .levels
                .iter()
                .map(|l| l.0.as_str())
                .collect::<Vec<_>>(),
            ["off", "max"]
        );
        let selection = snapshot.displayed().unwrap();
        assert_eq!(selection.model.as_ref().unwrap().id, "b");
        assert_eq!(selection.selected_model.as_ref().unwrap().name, "B");
        assert_eq!(selection.thinking.as_ref().unwrap().0, "max");
        assert_eq!(snapshot.levels_model, selection.model);
        assert_eq!(snapshot.levels, snapshot.models[1].levels);
        assert!(snapshot.confirmed_lease.is_none());
        assert!(snapshot.catalog_loaded);
    }
}
