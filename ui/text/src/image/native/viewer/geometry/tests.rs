use super::*;

fn geometry(image: (u32, u32), viewport: (f32, f32)) -> Geometry {
    let mut g = Geometry::default();
    g.image(image.0, image.1);
    g.resize(viewport.0, viewport.1);
    g
}

#[test]
fn fit_centers_landscape_portrait_and_small_images_without_upscaling() {
    let g = geometry((2048, 1024), (800.0, 600.0));
    assert_eq!(g.scale(), 800.0 / 2048.0);
    assert_eq!(g.size(), (800.0, 400.0));
    assert_eq!(g.origin(), (0.0, 100.0));
    let g = geometry((500, 2000), (800.0, 600.0));
    assert_eq!(g.size(), (150.0, 600.0));
    assert_eq!(g.origin(), (325.0, 0.0));
    let g = geometry((100, 50), (800.0, 600.0));
    assert_eq!(g.scale(), 1.0);
    assert_eq!(g.origin(), (350.0, 275.0));
}

#[test]
fn zoom_keeps_pointer_on_same_image_point_until_an_edge_is_reached() {
    let mut g = geometry((1000, 1000), (500.0, 500.0));
    let pointer = (350.0, 300.0);
    let before = (
        (pointer.0 - g.origin().0) / g.scale(),
        (pointer.1 - g.origin().1) / g.scale(),
    );
    g.zoom(2.0, pointer);
    let after = (
        (pointer.0 - g.origin().0) / g.scale(),
        (pointer.1 - g.origin().1) / g.scale(),
    );
    assert_eq!(before, after);
    assert_eq!(g.scale(), 1.0);
    assert_eq!(g.offset(), (-100.0, -50.0));
    assert!(!g.is_fit());
}

#[test]
fn pan_clamps_each_axis_and_fit_and_actual_reset_it() {
    let mut g = geometry((1000, 500), (500.0, 400.0));
    g.actual();
    g.pan_to((9000.0, -9000.0));
    assert_eq!(g.offset(), (250.0, -50.0));
    g.fit();
    assert_eq!(g.offset(), (0.0, 0.0));
    assert!(!g.can_pan());
    g.pan_to((10.0, 10.0));
    assert_eq!(g.offset(), (0.0, 0.0));
    g.actual();
    assert_eq!(g.scale(), 1.0);
    assert_eq!(g.offset(), (0.0, 0.0));
}

#[test]
fn resizing_fit_reflows_but_explicit_scale_survives_and_pan_is_reclamped() {
    let mut g = geometry((1600, 800), (800.0, 600.0));
    g.resize(320.0, 480.0);
    assert_eq!(g.scale(), 0.2);
    assert_eq!(g.origin(), (0.0, 160.0));
    g.actual();
    g.pan_to((500.0, 100.0));
    g.resize(1800.0, 1000.0);
    assert_eq!(g.scale(), 1.0);
    assert_eq!(g.offset(), (0.0, 0.0));
}

#[test]
fn zoom_limits_allow_extreme_portrait_fit_and_reject_invalid_input() {
    let mut g = geometry((512, 32768), (200.0, 200.0));
    let fit = g.scale();
    g.zoom(0.00001, g.center());
    assert_eq!(g.scale(), fit);
    assert!(!g.can_zoom_out());
    g.zoom(1e9, g.center());
    assert_eq!(g.scale(), 8.0);
    assert!(!g.can_zoom_in());
    let previous = g;
    for invalid in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
        g.zoom(invalid, g.center());
    }
    g.zoom(1.2, (f32::NAN, 2.0));
    g.resize(f32::INFINITY, 0.0);
    g.pan_to((f32::NAN, 0.0));
    assert_eq!(g, previous);
}

#[test]
fn open_uses_moderate_initial_scale_and_drag_moves_freely_within_overlay() {
    let mut g = Geometry::default();
    g.open(1920, 1080);
    g.resize(1280.0, 900.0);
    // Initial size stays bounded below full viewport edges.
    assert!(g.size().0 <= 880.0 + 0.01 && g.size().1 <= 640.0 + 0.01);
    assert!(g.origin().0 > 100.0 && g.origin().1 > 100.0);

    // Small images are never upscaled on initial open.
    let mut small = Geometry::default();
    small.open(200, 150);
    small.resize(1280.0, 900.0);
    assert_eq!(small.scale(), 1.0);
    assert_eq!(small.size(), (200.0, 150.0));

    // Dragging moves freely inside the overlay even when smaller than viewport.
    small.drag_to((9000.0, -9000.0));
    assert_eq!(small.offset(), (540.0, -375.0));
}
