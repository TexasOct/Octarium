//! Rendered image payloads: bounded thumbnails and the full-size viewer.
//!
//! These tests mount the production panel in the stock virtual root. They prove
//! the prepared payload reaches a rendered element with bounded geometry and
//! that the viewer opens and dismisses through real clicks; they cannot prove
//! compositor pixels (no headless native capture exists here).
use super::{activate, paint_revealed as paint, setup_source};
use crate::domain::session::message::{ContentBlock, NormalizedMessage};
use crate::domain::settings::locale::SupportedLocale;
use crate::i18n::message::MessageId;
use crate::panel::presentation::DisplayBody;
use crate::resource::fixture::PresentationSource;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use std::sync::Arc;

/// Real 1x1 RGBA PNG payloads, the shape Pi sends as base64 in `data`.
const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

/// A real 8 x 32 PNG: four times as tall as it is wide, so the overlay has to
/// clamp it rather than take its shape at the card's full width.
const PNG_TALL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAgCAIAAACgkq6HAAAAKElEQVR42mNgYGDg4OAQEBCQkJBQUFDQ0NAwMDCwsLBgGJUYlRiVAADQr1QB/KTFygAAAABJRU5ErkJggg==";

/// The decode counter in `content.rs` is process-global, so two image tests
/// running at once can each observe the other's decodes. Serialize this
/// module's image tests on one guard: only one of them can own a counter delta
/// at a time.
static IMAGE_DECODE_GUARD: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn decode_guard() -> std::sync::MutexGuard<'static, ()> {
    IMAGE_DECODE_GUARD
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

fn image_message(mime_type: Option<&str>, data: Option<&str>) -> super::TimelineItem {
    super::TimelineItem::Message(NormalizedMessage::new(
        super::MessageRole::Assistant,
        vec![ContentBlock::Image {
            mime_type: mime_type.map(str::to_owned),
            data: data.map(str::to_owned),
        }],
        json!({"role":"assistant"}),
    ))
}

fn draw(panel: &Entity<super::SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
    }
}

/// Replace the timeline with one assistant image block.
fn install_image(
    presentation_source: &mut PresentationSource,
    resource: &Entity<super::SessionResource>,
    mime_type: Option<&str>,
    data: Option<&str>,
    cx: &mut VisualTestContext,
) {
    presentation_source.resource.conversation_mut().timeline = vec![image_message(mime_type, data)];
    presentation_source.publish(resource, cx);
    cx.run_until_parked();
}

fn disclosure(
    panel: &Entity<super::SessionPanel>,
    index: usize,
    cx: &mut VisualTestContext,
) -> String {
    panel.read_with(cx, |panel, _| {
        panel.transcript.presentation.borrow().rows[index]
            .key
            .disclosure()
    })
}

fn prepared_image(
    panel: &Entity<super::SessionPanel>,
    cx: &mut VisualTestContext,
) -> Arc<gpui_kit::Image> {
    panel
        .read_with(cx, |panel, _| {
            panel
                .transcript
                .presentation
                .borrow()
                .rows
                .iter()
                .find_map(|row| match &row.body {
                    DisplayBody::Information(info) => info
                        .sections
                        .iter()
                        .flat_map(|section| section.contents.iter())
                        .find_map(|content| content.image_payload().cloned()),
                    _ => None,
                })
        })
        .expect("a prepared image payload")
}

fn wheel(panel: &Entity<super::SessionPanel>, delta: f32, cx: &mut VisualTestContext) {
    let viewport = panel.read_with(cx, |panel, cx| {
        panel.transcript.scroller.read(cx).viewport_bounds()
    });
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(delta),
        )),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn pi_image_block_renders_a_bounded_thumbnail_and_a_dismissible_viewer(cx: &mut TestAppContext) {
    let _decode_guard = decode_guard();
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(900.)));
    install_image(
        &mut presentation_source,
        &r,
        Some("image/png"),
        Some(PNG_1X1),
        cx,
    );
    let id = disclosure(&p, 0, cx);
    draw(&p, cx);

    let thumbnail_id = format!("{id}-payload-0-0-image");
    let (open_label, close_label, preview) = p.read_with(cx, |panel, _| {
        (
            panel.locale.text(MessageId::SessionImageOpen),
            panel.locale.text(MessageId::SessionImageClose),
            panel.locale.text(MessageId::SessionImagePreview),
        )
    });
    let thumbnail = cx.update(|window, _| {
        let thumbnail = window.find(thumbnail_id.clone());
        assert!(thumbnail.visible(), "the thumbnail must be mounted");
        assert_eq!(thumbnail.label(), Some(open_label.as_str()));
        assert_eq!(
            thumbnail.bounds().size.height,
            super::super::information::IMAGE_THUMBNAIL_HEIGHT
        );
        assert!(thumbnail.bounds().size.width <= super::super::information::IMAGE_THUMBNAIL_WIDTH);
        // The tile carries the picture's format beside it, because Pi's image
        // block has no filename to print there either.
        assert_eq!(
            window
                .find(format!("{id}-payload-0-0-image-format"))
                .label(),
            Some("image/png")
        );
        thumbnail.bounds()
    });

    // The thumbnail opens the panel-owned viewer.
    cx.update(|window, cx| window.click(thumbnail_id.clone(), cx));
    draw(&p, cx);
    let viewer_bounds = cx.update(|window, _| {
        let viewer = window.find("session-image-viewer");
        assert!(viewer.visible(), "the viewer overlay must cover the panel");
        assert_eq!(viewer.label(), Some(preview.as_str()));
        assert_eq!(
            window.find("session-image-viewer-close").label(),
            Some(close_label.as_str())
        );
        let image = window.find("session-image-viewer-image");
        assert!(image.visible(), "the full-size image must be mounted");
        image.bounds()
    });
    assert!(
        viewer_bounds.size.width > thumbnail.size.width,
        "viewer {viewer_bounds:?} must exceed the thumbnail {thumbnail:?}"
    );
    assert!(
        viewer_bounds.size.height > thumbnail.size.height,
        "viewer {viewer_bounds:?} must exceed the thumbnail {thumbnail:?}"
    );

    // The close control dismisses the overlay and leaves the thumbnail mounted.
    cx.update(|window, cx| window.click("session-image-viewer-close", cx));
    draw(&p, cx);
    cx.update(|window, _| {
        assert!(
            window.try_find("session-image-viewer").is_none(),
            "closing must remove the overlay"
        );
        assert!(window.find(thumbnail_id.clone()).visible());
    });
    assert!(p.read_with(cx, |panel, _| panel.image_viewer.is_none()));
}

#[gpui_kit::test]
fn unusable_image_data_keeps_the_text_placeholder_and_no_thumbnail(cx: &mut TestAppContext) {
    let _decode_guard = decode_guard();
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    for (name, mime_type, data, placeholder) in [
        ("absent data", Some("image/png"), None, "[image: image/png]"),
        (
            "malformed base64",
            Some("image/png"),
            Some("not*base64"),
            "[image: image/png]",
        ),
        (
            "unreadable format",
            Some("image/not-a-format"),
            Some("AA=="),
            "[image: image/not-a-format]",
        ),
        ("missing mime type", None, Some("AA=="), "[image: unknown]"),
    ] {
        install_image(&mut presentation_source, &r, mime_type, data, cx);
        let id = disclosure(&p, 0, cx);
        draw(&p, cx);
        let payload_id = format!("{id}-payload-0-0");
        cx.update(|window, _| {
            assert!(
                window.try_find(format!("{payload_id}-image")).is_none(),
                "{name}: no image element may be mounted"
            );
        });
        // The payload's own text source is what the collapsed preview and the
        // copy control carry; `[` also selects the Markdown path, where the
        // rendered label reuses the payload element id.
        cx.update(|window, cx| window.click(format!("{payload_id}-copy-control"), cx));
        let copied = cx.update(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        });
        assert_eq!(
            copied, placeholder,
            "{name}: the text placeholder must survive"
        );
    }
}

/// Ordinary wheel motion re-runs the projection pass with an unchanged source
/// revision, so the prepared payload is reused instead of decoded again.
#[gpui_kit::test]
fn ordinary_wheel_frames_reuse_the_prepared_image_payload(cx: &mut TestAppContext) {
    let _decode_guard = decode_guard();
    let (mut presentation_source, r, p, cx) = setup_source(cx, 600);
    activate(&p, true, cx);
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .push(image_message(Some("image/png"), Some(PNG_1X1)));
    presentation_source.publish(&r, cx);
    cx.run_until_parked();
    draw(&p, cx);
    let before = super::super::content::image_decodes();
    let first = prepared_image(&p, cx);
    for _ in 0..8 {
        wheel(&p, 48., cx);
    }
    draw(&p, cx);
    assert_eq!(
        super::super::content::image_decodes(),
        before,
        "wheel frames must not decode the payload again"
    );
    assert!(Arc::ptr_eq(&first, &prepared_image(&p, cx)));
}

/// A locale switch reformats the overlay copy from the panel's current locale
/// without re-preparing the payload.
#[gpui_kit::test]
fn viewer_copy_follows_the_panel_locale(cx: &mut TestAppContext) {
    let _decode_guard = decode_guard();
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_image(
        &mut presentation_source,
        &r,
        Some("image/png"),
        Some(PNG_1X1),
        cx,
    );
    let id = disclosure(&p, 0, cx);
    draw(&p, cx);
    cx.update(|window, cx| window.click(format!("{id}-payload-0-0-image"), cx));
    draw(&p, cx);
    let decodes = super::super::content::image_decodes();
    p.update_in(cx, |panel, window, cx| {
        panel.set_locale(SupportedLocale::ZhCn, window, cx)
    });
    draw(&p, cx);
    let (close_label, preview) = p.read_with(cx, |panel, _| {
        (
            panel.locale.text(MessageId::SessionImageClose),
            panel.locale.text(MessageId::SessionImagePreview),
        )
    });
    assert_eq!(close_label, "关闭预览");
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-image-viewer").label(),
            Some(preview.as_str())
        );
        assert_eq!(
            window.find("session-image-viewer-close").label(),
            Some(close_label.as_str())
        );
    });
    assert_eq!(super::super::content::image_decodes(), decodes);
}

/// The backdrop dismisses the viewer as well, and the thumbnail stays mounted
/// so it can open the viewer again.
#[gpui_kit::test]
fn viewer_backdrop_click_dismisses_and_the_thumbnail_reopens(cx: &mut TestAppContext) {
    let _decode_guard = decode_guard();
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_image(
        &mut presentation_source,
        &r,
        Some("image/png"),
        Some(PNG_1X1),
        cx,
    );
    let id = disclosure(&p, 0, cx);
    draw(&p, cx);
    let thumbnail_id = format!("{id}-payload-0-0-image");
    cx.update(|window, cx| window.click(thumbnail_id.clone(), cx));
    draw(&p, cx);
    assert!(p.read_with(cx, |panel, _| panel.image_viewer.is_some()));

    // The card sits centered at 80%, so the backdrop margin is outside it.
    let corner = cx.update(|window, _| {
        window.find("session-image-viewer").bounds().origin
            + gpui_kit::point(gpui_kit::px(8.), gpui_kit::px(8.))
    });
    cx.simulate_click(corner, gpui_kit::Modifiers::default());
    draw(&p, cx);
    assert!(p.read_with(cx, |panel, _| panel.image_viewer.is_none()));
    cx.update(|window, _| {
        assert!(window.try_find("session-image-viewer").is_none());
        assert!(window.find(thumbnail_id.clone()).visible());
    });

    cx.update(|window, cx| window.click(thumbnail_id, cx));
    draw(&p, cx);
    assert!(p.read_with(cx, |panel, _| panel.image_viewer.is_some()));
}

/// The overlay takes the picture's shape instead of a fixed share of the panel,
/// prints the metadata line the prototype prints, and stays inside the panel
/// when a picture is taller than the card is wide. Pixel appearance is still
/// out of reach here: no native capture exists, so radius, border and backdrop
/// are not covered.
#[gpui_kit::test]
fn viewer_takes_the_picture_shape_and_stays_inside_the_overlay(cx: &mut TestAppContext) {
    let _decode_guard = decode_guard();
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(900.)));

    // A square picture: the card hugs it rather than filling a fixed 80% box,
    // which is what used to leave an empty band above and below the picture.
    install_image(
        &mut presentation_source,
        &r,
        Some("image/png"),
        Some(PNG_1X1),
        cx,
    );
    let id = disclosure(&p, 0, cx);
    draw(&p, cx);
    cx.update(|window, cx| window.click(format!("{id}-payload-0-0-image"), cx));
    draw(&p, cx);
    assert!(
        p.read_with(cx, |panel, _| panel.image_viewer.is_some()),
        "the thumbnail click opens the overlay"
    );
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-image-viewer-meta").label(),
            Some("1 × 1 · 1 KB · image/png")
        );
        let overlay = window.find("session-image-viewer").bounds();
        let card = window.find("session-image-viewer-card").bounds();
        let area = window.find("session-image-viewer-image").bounds();
        assert!(
            (area.size.width / area.size.height - 1.).abs() < 0.05,
            "a square picture gives a square picture area: {area:?}"
        );
        assert!(
            card.size.height - area.size.height <= gpui_kit::px(80.),
            "the card hugs the picture instead of a fixed box: card {card:?} area {area:?}"
        );
        assert!(card.size.height < overlay.size.height);
    });

    // An 8 x 32 picture is four times the card width tall, so the 90% cap has to
    // shrink it and nothing may paint outside the overlay. Close the first
    // overlay first: it occludes the panel, so a click would land on its backdrop.
    cx.update(|window, cx| window.click("session-image-viewer-close", cx));
    draw(&p, cx);
    assert!(p.read_with(cx, |panel, _| panel.image_viewer.is_none()));
    install_image(
        &mut presentation_source,
        &r,
        Some("image/png"),
        Some(PNG_TALL),
        cx,
    );
    let id = disclosure(&p, 0, cx);
    draw(&p, cx);
    cx.update(|window, cx| window.click(format!("{id}-payload-0-0-image"), cx));
    draw(&p, cx);
    assert!(
        p.read_with(cx, |panel, _| panel.image_viewer.is_some()),
        "the second thumbnail click opens the overlay"
    );
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-image-viewer-meta").label(),
            Some("8 × 32 · 1 KB · image/png")
        );
        let overlay = window.find("session-image-viewer").bounds();
        let card = window.find("session-image-viewer-card").bounds();
        let area = window.find("session-image-viewer-image").bounds();
        assert!(
            card.size.height <= overlay.size.height * 0.9 + gpui_kit::px(1.),
            "the 90% cap has to hold the tall picture: card {card:?} overlay {overlay:?}"
        );
        assert!(
            card.bottom() <= overlay.bottom() && area.bottom() <= card.bottom(),
            "nothing paints outside the overlay: card {card:?} area {area:?} overlay {overlay:?}"
        );
    });
}
