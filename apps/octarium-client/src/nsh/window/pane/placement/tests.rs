use super::*;

#[test]
fn independent_resource_slots_do_not_clobber_and_compact_only_changes_projection() {
    use octarium_api::BackendId;
    use octarium_domain::workspace::WorkspaceId;
    use octarium_ui_surface::dock::tiling::{Axis, Tiling};
    let workspace = WorkspaceKey {
        backend: BackendId::parse("backend").unwrap(),
        workspace: WorkspaceId::parse("project").unwrap(),
    };
    let first = ResourcePlacementId {
        workspace: workspace.clone(),
        identity: ResourceIdentity::Terminal { binding_request: 1 },
    };
    let second = ResourcePlacementId {
        workspace,
        identity: ResourceIdentity::Terminal { binding_request: 2 },
    };
    let mut tree = Tiling::default();
    let right = tree.split(LeafId(0), Axis::Horizontal, usize::MAX).unwrap();
    let mut placements = Placements::default();
    placements.place_resource(first.clone(), LeafId(0));
    placements.place_resource(second.clone(), right);
    let wide = tree.display(1200.0, 900.0, 8.0, 240.0);
    let a = placements.resource_rect(&first, &wide).unwrap();
    let b = placements.resource_rect(&second, &wide).unwrap();
    assert!(a.x + a.width <= b.x);
    let before = placements.clone();
    let compact = tree.display(400.0, 400.0, 8.0, 240.0);
    assert_eq!(placements.resource_rect(&first, &compact), None);
    assert!(placements.resource_rect(&second, &compact).is_some());
    assert!(placements == before);
    placements.place_resource(first.clone(), right);
    assert_eq!(placements.resources.len(), 2);
    assert_eq!(placements.resources[&second], right);
    assert_eq!(placements.resource_rect(&first, &wide), Some(b));
}
