use crate::nsh::ui::dock::tree::*;

#[test]
fn desktop_snapshot_restores_geometry_without_reusing_split_ids() {
    let mut source = Tiling::default();
    let second = source.split(LeafId(0), Axis::Horizontal).unwrap();
    source.split(second, Axis::Vertical).unwrap();
    source.retire(LeafId(0));
    let snapshot = source.snapshot();
    let mut restored = Tiling::restore(&snapshot).unwrap();
    assert_eq!(restored.snapshot(), snapshot);
    assert_eq!(
        restored.project(1200.0, 900.0, 8.0, 100.0).leaves,
        source.project(1200.0, 900.0, 8.0, 100.0).leaves
    );
    let next = restored.split(restored.active, Axis::Horizontal).unwrap();
    assert!(next.0 > second.0);
}

#[test]
fn desktop_restore_rejects_unbounded_leaf_registry() {
    use octarium_store::workspaces::layout::{DesktopLayout, LayoutNode};
    let source = DesktopLayout {
        version: 1,
        root: LayoutNode::Leaf {
            id: u32::MAX,
            tabs: vec![],
            selected: None,
        },
        active_leaf: u32::MAX,
        focus: None,
        closed_session_tab_ids: Vec::new(),
    };
    assert!(Tiling::restore(&source).is_err());
}
#[test]
fn mixed_axes_cover_available_area_without_overlap() {
    let mut t = Tiling::default();
    let b = t.split(LeafId(0), Axis::Horizontal).unwrap();
    let c = t.split(b, Axis::Vertical).unwrap();
    let p = t.project(1200.0, 900.0, 8.0, 100.0);
    assert_eq!(p.leaves.len(), 3);
    assert_eq!(t.active, c);
    let area: f32 = p
        .leaves
        .iter()
        .map(|(_, r)| r.width * r.height)
        .chain(p.boundaries.iter().map(|b| b.rect.width * b.rect.height))
        .sum();
    assert_eq!(area, 1200.0 * 900.0);
    for (i, (_, a)) in p.leaves.iter().enumerate() {
        assert!(a.width >= 100.0 && a.height >= 100.0);
        for (_, b) in &p.leaves[i + 1..] {
            assert!(
                a.x + a.width <= b.x
                    || b.x + b.width <= a.x
                    || a.y + a.height <= b.y
                    || b.y + b.height <= a.y
            );
        }
    }
}
#[test]
fn retire_primary_middle_and_last_never_reuses_ids() {
    let mut t = Tiling::default();
    let b = t.split(LeafId(0), Axis::Horizontal).unwrap();
    let c = t.split(b, Axis::Vertical).unwrap();
    t.focus(b);
    assert_eq!(t.retire(b), Some(c));
    t.retire(LeafId(0));
    assert_eq!(t.leaves(), vec![c]);
    let empty = t.retire(c).unwrap();
    assert!(empty.0 > c.0);
    assert_eq!(t.leaves(), vec![empty]);
    let next = t.split(empty, Axis::Vertical).unwrap();
    assert!(next.0 > empty.0);
    assert_eq!(t.retire(LeafId(0)), None);
}
#[test]
fn resize_clamps_minimums_rejects_nonfinite_and_compact_is_reversible() {
    let mut t = Tiling::default();
    t.split(LeafId(0), Axis::Horizontal);
    let boundary = t.project(1000.0, 800.0, 10.0, 200.0).boundaries[0];
    t.resize(boundary.id, 1.0);
    let p = t.project(1000.0, 800.0, 10.0, 200.0);
    assert_eq!(p.leaves[1].1.width, 200.0);
    let saved = t.clone();
    t.resize(boundary.id, f32::NAN);
    t.resize(boundary.id, f32::INFINITY);
    assert_eq!(t, saved);
    assert_eq!(t.display(300.0, 250.0, 10.0, 200.0).leaves.len(), 1);
    assert_eq!(t, saved);
    assert_eq!(t.display(1000.0, 800.0, 10.0, 200.0), p);
}
#[test]
fn gesture_uses_total_offset_without_jump_and_freezes_on_ime() {
    let mut t = Tiling::default();
    t.split(LeafId(0), Axis::Horizontal);
    let boundary = t.project(1010.0, 800.0, 10.0, 100.0).boundaries[0];
    let mut g = Gesture::default();
    g.begin(boundary, 10.0);
    assert_eq!(g.moved(100.0, true), Some(0.6));
    assert_eq!(g.moved(200.0, true), Some(0.7));
    assert_eq!(g.moved(300.0, false), Some(0.7));
    // Clearing IME before native drag-end must not resume the old gesture.
    assert_eq!(g.moved(350.0, true), Some(0.7));
    assert_eq!(g.finish(400.0, true), Some(0.7));
    assert_eq!(g.origin, None);
    assert_eq!(g.moved(100.0, true), None);
}
