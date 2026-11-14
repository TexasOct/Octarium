//! Mounted geometry and input integration; no platform raster/visual claims.
use super::*;

#[test]
fn compact_viewer_zoom_pan_resize_keep_one_raster_and_release_keys() {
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
    let input = m.ids["retained-viewer-input"];
    assert_eq!(m.inputs[&input], "unchanged draft");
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
    let config = m.modals.values().next().unwrap();
    assert!(config.close_on_escape && config.close_on_backdrop_press);
    let full = *m.images.keys().find(|id| **id != thumb).unwrap();
    let card = m.ids["image-viewer-card"];
    let canvas = m.ids["image-viewer-canvas"];
    let frame = m.frames[&card];
    assert_eq!(frame.size.width.0, 960.0);
    assert!(frame.size.height.0 < 340.0, "source-aware card: {frame:?}");
    assert!((m.frames[&canvas].size.height.0 - 958.0 / 4.0).abs() < 1.0);
    let fit_width = m.frames[&full].size.width.0;
    assert!((fit_width - 958.0).abs() < 1.0);
    assert_single_row_footer(&m);
    let zoom_in = *m
        .labels
        .iter()
        .find(|(_, s)| s.as_str() == "Zoom in")
        .unwrap()
        .0;
    m.press(&mut core, zoom_in);
    assert!((m.frames[&full].size.width.0 - fit_width * 1.25).abs() < 1.0);
    m.key(&mut core, "plus");
    assert!((m.frames[&full].size.width.0 - fit_width * 1.5625).abs() < 1.0);
    m.key(&mut core, "minus");
    assert!((m.frames[&full].size.width.0 - fit_width * 1.25).abs() < 1.0);
    m.key(&mut core, "plus");
    assert_eq!(m.frames[&card], frame, "zoom never resizes modal chrome");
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
    assert!(m.frames[&full].size.width.0 > fit_width * 1.5625);
    m.key(&mut core, "1");
    assert_eq!(m.frames[&full].size.width.0, 1024.0);
    assert_eq!(m.frames[&card], frame);
    // Narrow layout keeps the toolbar on one row and preserves explicit scale.
    core.set_viewport(nsh_core::Size::new(Points(320.0), Points(480.0)));
    m.collect(&mut core);
    assert!(m.frames[&card].size.width.0 <= 256.0);
    assert!(m.frames[&canvas].size.height.0 < 70.0);
    assert_eq!(m.frames[&full].size.width.0, 1024.0);
    assert_single_row_footer(&m);
    let centered = m.frames[&full].origin.x.0;
    m.key(&mut core, "left");
    assert_eq!(m.frames[&full].origin.x.0, centered + 40.0);
    m.key(&mut core, "right");
    assert_eq!(m.frames[&full].origin.x.0, centered);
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
    core.set_viewport(nsh_core::Size::new(Points(1280.0), Points(900.0)));
    m.collect(&mut core);
    assert!(
        (m.frames[&full].size.width.0 - fit_width).abs() < 1.0,
        "Fit follows resize"
    );
    assert_eq!(m.frames[&card], frame);
    assert_eq!(m.images.len(), 2);
    assert_eq!(m.ids["retained-viewer-input"], input);
    assert_eq!(m.inputs[&input], "unchanged draft");
    m.key(&mut core, "1");
    let fit = *m
        .labels
        .iter()
        .find(|(_, s)| s.as_str() == "Fit")
        .unwrap()
        .0;
    m.press(&mut core, fit);
    assert!((m.frames[&full].size.width.0 - fit_width).abs() < 1.0);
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
    assert_eq!(m.focus.last(), Some(&trigger), "exact focus restore");
    assert_eq!(m.ids["retained-viewer-input"], input);
    assert_eq!(m.inputs[&input], "unchanged draft");
    for key in ["plus", "minus", "0", "1", "left", "right", "up", "down"] {
        assert!(m.command(key).is_none(), "{key} retires with modal owner");
    }
}

fn within(m: &Mounted, mut node: NodeId, ancestor: NodeId) -> bool {
    while let Some(parent) = m.parents.get(&node) {
        if *parent == ancestor {
            return true;
        }
        node = *parent;
    }
    false
}

fn frame_in(m: &Mounted, mut node: NodeId, ancestor: NodeId) -> nsh_core::Bounds<Points> {
    let mut frame = m.frames[&node];
    while let Some(parent) = m.parents.get(&node) {
        if *parent == ancestor {
            return frame;
        }
        if let Some(parent_frame) = m.frames.get(parent) {
            frame.origin.x.0 += parent_frame.origin.x.0;
            frame.origin.y.0 += parent_frame.origin.y.0;
        }
        node = *parent;
    }
    panic!("node is not within expected ancestor");
}

fn assert_single_row_footer(m: &Mounted) {
    let footer = m.ids["image-viewer-footer"];
    let controls = m.ids["image-viewer-controls"];
    let frame = m.frames[&footer];
    assert_eq!(frame.size.height.0, 48.0, "one compact chrome row");
    let mut buttons = Vec::new();
    for label in ["Zoom out", "Zoom in", "Fit"] {
        let matches: Vec<_> = m
            .labels
            .iter()
            .filter(|(id, value)| value.as_str() == label && within(m, **id, controls))
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(matches.len(), 1, "one {label} control");
        buttons.push(matches[0]);
    }
    let first = frame_in(m, buttons[0], footer);
    for button in buttons {
        let button = frame_in(m, button, footer);
        assert_eq!(button.origin.y.0, first.origin.y.0, "no wrapped controls");
        assert!(button.origin.x.0 >= 0.0);
        assert!(button.origin.x.0 + button.size.width.0 <= frame.size.width.0);
    }
    let texts: Vec<_> = m
        .texts
        .iter()
        .filter(|(id, _)| within(m, **id, footer))
        .collect();
    assert_eq!(
        texts.len(),
        1,
        "only scale is permanent footer text: {texts:?}"
    );
    assert!(texts[0].1.ends_with('%'));
    assert!(!m.labels.values().any(|s| s == "Actual size (100%)"));
    let modal = *m.modals.keys().next().unwrap();
    assert!(m.descriptions[&modal].contains("1 actual size"));
    assert!(m.descriptions[&modal].contains("MiB · image/"));
}

#[component]
fn WideScreenshot() -> impl IntoElement {
    preview(1564, 122)
}
#[component]
fn Portrait() -> impl IntoElement {
    preview(300, 1200)
}
#[component]
fn Tiny() -> impl IntoElement {
    preview(24, 16)
}
#[component]
fn Oriented() -> impl IntoElement {
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
        .encode_image(&image::RgbImage::from_pixel(
            1200,
            300,
            image::Rgb([10, 20, 30]),
        ))
        .unwrap();
    // Encoded landscape, EXIF orientation 6: admitted pixels are portrait.
    let exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    let mut bytes = jpeg[..2].to_vec();
    bytes.extend_from_slice(&[0xff, 0xe1]);
    bytes.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    bytes.extend_from_slice(exif);
    bytes.extend_from_slice(&jpeg[2..]);
    mount_viewer(
        "oriented-size-test",
        ImageRequest::new(bytes.into(), "image/jpeg", "oriented image"),
        labels,
        || {},
    )
}
fn preview(width: u32, height: u32) -> AnyElement {
    mount_viewer(
        "source-size-test",
        ImageRequest::new(
            super::super::super::super::tests::png(width, height).into(),
            "image/png",
            "source-size image",
        ),
        labels,
        || {},
    )
}

#[test]
fn screenshot_portrait_tiny_and_small_viewport_use_compact_source_aware_frames() {
    let _lock = super::super::super::super::tests::TEST_LOCK.lock().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    check_source::<WideScreenshot>(&runtime, (1564.0, 122.0));
    check_source::<Portrait>(&runtime, (300.0, 1200.0));
    check_source::<Tiny>(&runtime, (24.0, 16.0));
    check_source::<Oriented>(&runtime, (300.0, 1200.0));
}

fn check_source<C: nsh_core::element::Component<Props = ()>>(
    runtime: &tokio::runtime::Runtime,
    source: (f32, f32),
) {
    let (mut core, mut m) = core::<C>(runtime);
    core.set_viewport(nsh_core::Size::new(Points(1280.0), Points(900.0)));
    m.collect(&mut core);
    m.pump(&mut core, |m| m.images.len() == 1);
    let full = *m.images.keys().next().unwrap();
    let card = m.ids["image-viewer-card"];
    let canvas = m.ids["image-viewer-canvas"];
    let initial = m.frames[&card];
    let canvas_frame = m.frames[&canvas];
    let image_frame = m.frames[&full];
    assert_eq!(
        m.png(full).dimensions(),
        (source.0 as u32, source.1 as u32),
        "oriented pixel facts"
    );
    assert!(initial.size.width.0 <= 960.0 && initial.size.height.0 <= 720.0);
    assert!(image_frame.size.width.0 <= source.0 && image_frame.size.height.0 <= source.1);
    assert!(
        (canvas_frame.size.height.0 - image_frame.size.height.0).abs() < 1.0,
        "no vertical blank canvas"
    );
    if source.0 == 1564.0 {
        assert_eq!(initial.size.width.0, 960.0);
        assert!(
            initial.size.height.0 < 170.0,
            "wide screenshot: {initial:?}"
        );
    } else if source.1 == 1200.0 {
        assert_eq!(initial.size.height.0, 720.0);
        assert!(initial.size.width.0 < 190.0);
    } else {
        assert_eq!(
            (image_frame.size.width.0, image_frame.size.height.0),
            source
        );
        assert!(initial.size.width.0 < 190.0 && initial.size.height.0 < 110.0);
    }
    assert_single_row_footer(&m);
    m.key(&mut core, "plus");
    assert_eq!(m.frames[&card], initial);
    m.key(&mut core, "0");
    for viewport in [(320.0, 480.0), (240.0, 200.0)] {
        core.set_viewport(nsh_core::Size::new(Points(viewport.0), Points(viewport.1)));
        m.collect(&mut core);
        let frame = m.frames[&card];
        assert!(frame.size.width.0 <= viewport.0 * 0.8 && frame.size.height.0 <= viewport.1 * 0.8);
        assert!(frame.origin.x.0 >= 0.0 && frame.origin.y.0 >= 0.0);
        assert!(frame.origin.x.0 + frame.size.width.0 <= viewport.0);
        assert!(frame.origin.y.0 + frame.size.height.0 <= viewport.1);
        assert_single_row_footer(&m);
        assert_eq!(m.images.len(), 1);
        assert!(m.images.contains_key(&full), "resize retains decoded node");
    }
    // Retire the native root to release its full resident lease before the next fixture.
    drop(core);
}
