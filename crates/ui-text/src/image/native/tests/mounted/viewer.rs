//! Mounted geometry and input integration; no platform raster/visual claims.
use super::*;

#[test]
fn viewer_fills_window_zoom_pan_resize_keep_one_raster_and_release_keys() {
    let _lock = super::super::super::super::tests::TEST_LOCK.lock().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let (mut core, mut m) = core::<Compact>(&runtime);
    core.set_viewport(nsh_core::Size::new(Points(1280.0), Points(900.0)));
    m.collect(&mut core);
    m.pump(&mut core, |m| m.images.len() == 1);
    let thumb = *m.images.keys().next().unwrap();
    let trigger = *m
        .labels
        .iter()
        .find(|(_, s)| s.contains("Open image · real image"))
        .unwrap()
        .0;
    m.press(&mut core, trigger);
    m.pump(&mut core, |m| {
        m.images.len() == 2 && m.ids.contains_key("image-viewer-canvas")
    });
    assert_eq!(m.modals.len(), 1, "never nests a second preview");
    let full = *m.images.keys().find(|id| **id != thumb).unwrap();
    let card = m.ids["image-viewer-card"];
    let canvas = m.ids["image-viewer-canvas"];
    let frame = m.frames[&card];
    assert!(
        frame.size.width.0 > 1100.0 && frame.size.height.0 > 750.0,
        "large card: {frame:?}"
    );
    assert!(m.frames[&canvas].size.height.0 > 600.0);
    assert_eq!(
        m.frames[&full].size.width.0, 1024.0,
        "small image is not upscaled by Fit"
    );
    let zoom_in = *m
        .labels
        .iter()
        .find(|(_, s)| s.as_str() == "Zoom in")
        .unwrap()
        .0;
    m.press(&mut core, zoom_in);
    assert_eq!(m.frames[&full].size.width.0, 1280.0);
    assert!(m.texts.values().any(|s| s == "125%"));
    m.key(&mut core, "plus");
    assert_eq!(m.frames[&full].size.width.0, 1600.0);
    assert!(
        m.images.contains_key(&full),
        "zoom changes layout, not decoded image owner"
    );
    // Wheel anchor is canvas-local, independent of the image's negative origin.
    let event = WheelEvent::new(
        point(px(200.0), px(100.0)),
        point(px(200.0), px(100.0)),
        WheelDelta::Lines(point(0.0, -1.0)),
        Default::default(),
    );
    assert!(core.component_event(
        canvas,
        nsh_core::EventKind::Wheel,
        &nsh_core::EventPayload::Wheel(event)
    ));
    m.collect(&mut core);
    assert!(m.frames[&full].size.width.0 > 1600.0);
    m.key(&mut core, "1");
    assert_eq!(m.frames[&full].size.width.0, 1024.0);
    // Narrow layout keeps all toolbar controls inside the card, wrapping rather than clipping.
    core.set_viewport(nsh_core::Size::new(Points(320.0), Points(480.0)));
    m.collect(&mut core);
    assert!(m.frames[&card].size.width.0 <= 320.0);
    assert!(m.frames[&canvas].size.height.0 > 200.0);
    let before = m.frames[&full].origin.x.0;
    m.touch(&mut core, canvas, TouchPhase::Start, 0.0, 100.0, 100.0);
    m.touch(&mut core, canvas, TouchPhase::Move, 16.0, 110.0, 100.0);
    m.touch(&mut core, canvas, TouchPhase::Move, 32.0, 170.0, 100.0);
    m.touch(&mut core, canvas, TouchPhase::End, 48.0, 170.0, 100.0);
    assert!(
        m.frames[&full].origin.x.0 > before,
        "drag pans the full image"
    );
    m.key(&mut core, "0");
    assert!(
        (m.frames[&full].size.width.0 - m.frames[&canvas].size.width.0).abs() < 1.0,
        "full: {:?}, canvas: {:?}, labels: {:?}",
        m.frames[&full],
        m.frames[&canvas],
        m.texts
    );
    assert!(!m.images.keys().any(|id| *id != full && *id != thumb));
    let close = *m
        .labels
        .iter()
        .find(|(_, s)| s.as_str() == "Close preview")
        .unwrap()
        .0;
    assert!(
        m.focus.contains(&close),
        "focus enters the modal after layout"
    );
    m.press(&mut core, close);
    assert!(m.modals.is_empty());
    assert_eq!(m.images.len(), 1);
    assert!(
        m.command("plus").is_none(),
        "viewer bindings retire with modal owner"
    );
}
