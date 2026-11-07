use super::super::*;

#[test]
fn native_project_reader_works_without_selected_workspace_and_preserves_registration() {
    use octarium_domain::workspace::{ProjectId, ProjectMetadata};
    use octarium_host::{AppServices, RuntimeDependencies, StartupConfig};
    use octarium_store::persistence::{UiMetadataStore, UiStateV3};
    use octarium_ui_app::{client::SessionDiscovery as _, ports::StartupPort as _};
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
        std::sync::Arc::new(octarium_pi::agent::catalog::PiCatalog::with_model_reader(
            std::sync::Arc::new(move |root| {
                assert_eq!(root, expected);
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(octarium_agent_protocol::ModelCatalog {
                    models: vec![],
                    capabilities: vec![],
                    default: octarium_agent_protocol::ModelDefaults {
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
        NativeStartupResources::new(crate::app::startup::LocalStartup(services).resolve(1));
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
    let settings: octarium_agent_protocol::ModelCatalog = serde_json::from_value(serde_json::json!({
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
