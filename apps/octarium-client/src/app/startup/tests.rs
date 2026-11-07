use super::*;
#[test]
fn original_id_loop_rejects_both_live_catalog_and_canonical_ownership_collisions() {
    use octarium_domain::{SessionId, workspace::*};
    let catalog = SessionId("catalog".into());
    let owned = SessionId("owned".into());
    let fresh = SessionId("fresh".into());
    let mut metadata = UiStateV3::default();
    let workspace = WorkspaceId::parse("owner").unwrap();
    metadata.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace,
            project_id: ProjectId::from_persisted_path(&std::env::current_dir().unwrap()).unwrap(),
            name: "owner".into(),
            session_ids: vec![owned.clone()],
        },
    );
    let occupied = std::collections::HashSet::from([catalog.clone()]);
    let mut candidates = vec![catalog, owned, fresh.clone()].into_iter();
    assert_eq!(
        available_session_id(&metadata, &occupied, || candidates.next().unwrap()),
        fresh
    );
    assert!(candidates.next().is_none());
}
