//! Same-project workspaces share native discovery, not session ownership.
use super::*;

#[test]
fn discovery_skips_foreign_owned_sessions_before_duplicate_and_agent_checks() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let foreign = WorkspaceDefinition {
        id: WorkspaceId::new(),
        project_id: f.project.clone(),
        name: "Other workspace".into(),
        session_ids: vec![],
    };
    f.registry.register_workspace(foreign.clone()).unwrap();
    f.registry
        .assign_session(&foreign.id, SessionId::new("foreign"))
        .unwrap();
    let directory = AgentDirectory::new(
        registry(&trace, [&["foreign", "local"], &["foreign", "unowned"]]),
        AgentKey::new("first"),
    )
    .unwrap()
    .scoped(f.registry.clone(), f.workspace.clone());
    let before = std::fs::read(f.paths.backend_state_path("agents")).unwrap();
    let mut saved = directory
        .composite_catalog()
        .saved_sessions(&f.root, &f.root)
        .unwrap();
    saved.sort_by(|a, b| a.summary.id.0.cmp(&b.summary.id.0));
    assert_eq!(
        saved
            .iter()
            .map(|saved| saved.summary.id.0.as_str())
            .collect::<Vec<_>>(),
        ["local", "unowned"]
    );
    assert!(
        !directory
            .bindings
            .lock()
            .unwrap()
            .contains_key(&SessionId::new("foreign"))
    );
    assert_eq!(
        std::fs::read(f.paths.backend_state_path("agents")).unwrap(),
        before,
        "discovery does not admit membership"
    );
    assert_eq!(
        directory.bind(&SessionId::new("unowned")).unwrap().as_str(),
        "second"
    );
}

#[test]
fn foreign_only_catalog_is_an_empty_success_without_routing_cache_mutation() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let foreign = WorkspaceDefinition {
        id: WorkspaceId::new(),
        project_id: f.project.clone(),
        name: "Other workspace".into(),
        session_ids: vec![],
    };
    f.registry.register_workspace(foreign.clone()).unwrap();
    f.registry
        .assign_session(&foreign.id, SessionId::new("foreign"))
        .unwrap();
    let directory = AgentDirectory::new(
        registry(&trace, [&["foreign"], &["foreign"]]),
        AgentKey::new("first"),
    )
    .unwrap()
    .scoped(f.registry.clone(), f.workspace.clone());
    assert!(
        directory
            .composite_catalog()
            .saved_sessions(&f.root, &f.root)
            .unwrap()
            .is_empty()
    );
    assert!(directory.bindings.lock().unwrap().is_empty());
}
