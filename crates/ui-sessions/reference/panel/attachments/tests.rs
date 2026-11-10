use super::{ImageSource, load_image};
mod draft_event_continuity;
mod first_input;
use std::{
    cell::{Cell, RefCell},
    io::{Cursor, Write as _},
    rc::Rc,
};

use base64::Engine as _;
use gpui_kit::{ClipboardItem, Image, ImageFormat, TestAppContext, test::TestWindowExt as _};
use octarium_domain::session::{DraftMode, PromptImage};

use crate::{
    i18n::message::MessageId,
    panel::{
        DraftSlot,
        tests::{activate, focus_composer, paint, setup, setup_source},
    },
};

// Independently generated 2x1 PNGs: red/green, and blue/yellow.
const A: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4z8DwHwQBEPgD/U6VwW8AAAAASUVORK5CYII=";
const B: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAD0lEQVR4nGNgYPgPBAz/ARL2BPwu4iOLAAAAAElFTkSuQmCC";

#[gpui_kit::test]
fn compact_attachment_rail_preserves_writing_space_and_larger_toolbar(cx: &mut TestAppContext) {
    use gpui_kit::{component::Theme, px, size};
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    panel.update(cx, |panel, cx| {
        panel.import_images(
            DraftSlot::Prompt,
            vec![ImageSource::Clipboard(bytes(A))],
            cx,
        )
    });
    cx.run_until_parked();
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("有附件的输入仍然需要可读的工具栏", cx));
    let editor = panel.read_with(cx, |panel, _| panel.composer_state.composer.entity_id());
    cx.simulate_resize(size(px(1120.), px(650.)));
    for rem in [16., 20.] {
        cx.update(|window, cx| {
            Theme::update(cx, |theme| theme.font_size = px(rem));
            window.set_rem_size(px(rem));
        });
        for _ in 0..4 {
            paint(&panel, cx);
        }
        cx.update(|window, _| {
            let tile = window.find("session-draft-image-0").bounds();
            assert_eq!(tile.size.width, px(rem * 4.5));
            assert_eq!(tile.size.height, px(rem * 3.75));
            let rail = window.find("session-draft-images").bounds();
            let input = window.find("session-composer-input").bounds();
            let toolbar = window.find("session-composer-toolbar").bounds();
            let send = window.find("session-composer-send").bounds();
            assert!(rail.bottom() <= input.top());
            assert!(input.size.height >= px(rem * 5.5));
            assert!(input.bottom() <= toolbar.top());
            assert_eq!(send.size.height, px(rem * 2.));
            assert!(window.find("session-composer-column").bounds().bottom() <= px(650.));
        });
        assert_eq!(
            panel.read_with(cx, |panel, _| panel.composer_state.composer.entity_id()),
            editor
        );
    }
}

#[gpui_kit::test]
fn negotiated_image_policy_guards_imports_and_late_text_edits_without_losing_the_draft(
    cx: &mut TestAppContext,
) {
    use octarium_domain::session::prompt::{PromptContentBudget, PromptInputPolicy};
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.session_settings_required = true;
    // Once attached, missing negotiation is not permission to stage images.
    // Disconnected first-input staging has its own Enter/click coverage.
    source.resource.attach_runtime(1).unwrap();
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("note", cx));
    paint(&panel, cx);
    cx.update(|window, _| assert_eq!(window.find("session-attach-images").disabled(), Some(true)));
    // Clipboard and drop imports share the same admission boundary as picker
    // imports, even when they bypass the disabled toolbar control.
    panel.update(cx, |panel, cx| {
        panel.import_images(
            DraftSlot::Prompt,
            vec![ImageSource::Clipboard(bytes(A))],
            cx,
        );
    });
    cx.run_until_parked();
    assert!(panel.read_with(cx, |p, _| p.composer_state.attachments.jobs.is_empty()));
    assert!(resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).is_empty()));

    let budget = PromptContentBudget::new(27 + 41 + 9 + A.len() + 4, 27, 41);
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    let selection = octarium_agent_protocol::SessionSelection {
        settings: Some(
            octarium_agent_protocol::SessionSettingsFacts::discovered(1, vec![], false, false)
                .with_input(PromptInputPolicy::new(true, Some(budget))),
        ),
        ..Default::default()
    };
    source.resource.settings.confirmed = Some(selection);
    source.resource.settings.runtime_confirmed = true;
    source.publish(&resource, cx);
    panel.update(cx, |panel, cx| {
        panel.import_images(
            DraftSlot::Prompt,
            vec![
                ImageSource::Clipboard(bytes(A)),
                ImageSource::Clipboard(bytes(A)),
            ],
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).len()),
        1
    );
    assert!(panel.read_with(cx, |p, _| {
        p.composer_state
            .attachments
            .jobs
            .iter()
            .any(|job| job.error == Some(MessageId::SessionInputTooLarge))
    }));
    let sent = Rc::new(Cell::new(0));
    let calls = sent.clone();
    panel.update(cx, |panel, _| {
        panel.set_image_submit_sink(Rc::new(move |_, _, _, _| {
            calls.set(calls.get() + 1);
            true
        }))
    });
    paint(&panel, cx);
    cx.update(|window, _| assert_ne!(window.find("session-composer-send").disabled(), Some(true)));
    focus_composer(&panel, cx);
    cx.update(|window, cx| {
        window.input("X", cx);
        window.press("enter", cx);
    });
    paint(&panel, cx);
    assert_eq!(sent.get(), 0);
    assert_eq!(
        panel.read_with(cx, |p, cx| p
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
        "noteX"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).len()),
        1
    );
    cx.update(|window, _| {
        assert_eq!(window.find("session-composer-send").disabled(), Some(true));
        let reason = window.find("session-input-validation");
        assert!(reason.visible());
        assert!(reason.label().is_some_and(|label| !label.is_empty()));
        assert_eq!(
            window.find("session-composer-send").label(),
            reason.label(),
            "disabled action exposes the same persistent reason"
        );
    });
    // Removal is available even while the retained payload is over budget.
    cx.update(|window, cx| window.click("session-draft-image-remove-0", cx));
    assert!(resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).is_empty()));
    assert_eq!(
        panel.read_with(cx, |p, cx| p
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
        "noteX"
    );
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-input-validation").is_none()));
}

#[gpui_kit::test]
fn focused_enter_image_only_respects_loading_and_refusal(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let sent = Rc::new(RefCell::new(Vec::new()));
    let accepted = Rc::new(Cell::new(false));
    let receipt = sent.clone();
    let accept = accepted.clone();
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    panel.update(cx, |panel, cx| {
        panel.set_image_submit_sink(Rc::new(move |_, text, images, _| {
            receipt.borrow_mut().push((text, images));
            accept.get()
        }));
        panel.import_images(
            DraftSlot::Prompt,
            vec![ImageSource::Clipboard(bytes(A))],
            cx,
        );
    });
    cx.update(|window, cx| window.press("enter", cx));
    assert!(sent.borrow().is_empty());
    cx.run_until_parked();
    for _ in 0..3 {
        paint(&panel, cx);
    }
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(sent.borrow().len(), 1);
    assert_eq!(sent.borrow()[0].0, "");
    assert_eq!(&*sent.borrow()[0].1[0].data, A);
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).len()),
        1
    );
    accepted.set(true);
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(sent.borrow().len(), 2);
    assert!(resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).is_empty()));
}

fn bytes(source: &str) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(source)
        .unwrap()
}
fn loaded(source: &str) -> super::LoadedImage {
    load_image(ImageSource::Clipboard(bytes(source)), "sample.png".into()).unwrap()
}

// Hold the asynchronous result at the owning completion boundary without timers.
fn held_import(
    panel: &gpui_kit::Entity<crate::panel::SessionPanel>,
    slot: DraftSlot,
    cx: &mut gpui_kit::VisualTestContext,
) -> (usize, impl FnOnce(super::LoadedImage) + use<>) {
    let result = Rc::new(RefCell::new(None));
    let wake = Rc::new(RefCell::new(None::<std::task::Waker>));
    let pending = result.clone();
    let pending_wake = wake.clone();
    let id = panel.update(cx, |p, cx| {
        p.composer_state.attachments.next += 1;
        let id = p.composer_state.attachments.next;
        p.composer_state.attachments.jobs.push(super::ImportJob {
            id,
            slot,
            name: "held.png".into(),
            retained: None,
            error: None,
            loaded: None,
            _work: None,
        });
        cx.spawn(async move |weak, cx| {
            let loaded = std::future::poll_fn(|context| {
                if let Some(result) = pending.borrow_mut().take() {
                    std::task::Poll::Ready(result)
                } else {
                    *pending_wake.borrow_mut() = Some(context.waker().clone());
                    std::task::Poll::Pending
                }
            })
            .await;
            let _ = weak.update(cx, |p, cx| p.finish_image_job(id, Ok(loaded), cx));
        })
        .detach();
        cx.notify();
        id
    });
    (id, move |loaded| {
        *result.borrow_mut() = Some(loaded);
        if let Some(waker) = wake.borrow_mut().take() {
            waker.wake();
        }
    })
}

#[gpui_kit::test]
fn pending_queue_imports_follow_settlement_but_keep_sibling_and_cancelled_owners(
    cx: &mut TestAppContext,
) {
    use crate::{
        domain::{ConversationPhase, RuntimeState},
        resource::ComposerMode,
    };
    for mode in [ComposerMode::Steer, ComposerMode::FollowUp] {
        for stop in [true, false] {
            let (presentation_source, resource, panel, cx) = setup_source(cx, 0);
            let presentation_source = Rc::new(RefCell::new(presentation_source));
            let source = match mode {
                ComposerMode::Steer => DraftSlot::Steer,
                ComposerMode::FollowUp => DraftSlot::FollowUp,
            };
            let sibling = match mode {
                ComposerMode::Steer => DraftSlot::FollowUp,
                ComposerMode::FollowUp => DraftSlot::Steer,
            };
            presentation_source
                .borrow_mut()
                .resource
                .set_runtime_state(RuntimeState::Running);
            presentation_source
                .borrow_mut()
                .resource
                .conversation_mut()
                .phase = ConversationPhase::Streaming;
            presentation_source.borrow_mut().publish(&resource, cx);
            resource.update(cx, |r, _| {
                r.set_composer_mode(mode);
                r.drafts_mut().prompt = "saved prompt \n\t".into();
                r.drafts_mut().prompt_images = vec![loaded(B).payload];
            });
            let stopped_source = presentation_source.clone();
            let stopped_resource = resource.clone();
            panel.update(cx, |p, _| {
                p.set_stop_sink(Rc::new(move |_, cx| {
                    let mut source = stopped_source.borrow_mut();
                    source.resource.set_runtime_state(RuntimeState::Idle);
                    source.resource.conversation_mut().phase = ConversationPhase::Settled;
                    source.publish(&stopped_resource, cx);
                }))
            });
            activate(&panel, true, cx);
            let (id, release) = held_import(&panel, source, cx);
            let (cancelled, release_cancelled) = held_import(&panel, source, cx);
            let (sibling_id, release_sibling) = held_import(&panel, sibling, cx);
            paint(&panel, cx);
            cx.update(|w, cx| w.click(format!("session-image-import-remove-{cancelled}"), cx));
            if stop {
                paint(&panel, cx);
                cx.update(|w, cx| w.click("session-stop", cx));
            } else {
                presentation_source
                    .borrow_mut()
                    .resource
                    .set_runtime_state(RuntimeState::Idle);
                presentation_source
                    .borrow_mut()
                    .resource
                    .conversation_mut()
                    .phase = ConversationPhase::Settled;
                presentation_source.borrow_mut().publish(&resource, cx);
            }
            cx.run_until_parked();
            paint(&panel, cx);
            assert!(panel.read_with(cx, |p, _| p.attachments_loading()));
            assert_eq!(
                panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot()),
                DraftSlot::Prompt
            );
            cx.update(|w, _| {
                assert!(w.find(format!("session-image-import-{id}")).visible());
                assert!(
                    w.try_find(format!("session-image-import-{sibling_id}"))
                        .is_none()
                );
                assert!(
                    w.try_find(format!("session-image-import-{cancelled}"))
                        .is_none()
                );
            });
            let sent = Rc::new(Cell::new(0));
            let count = sent.clone();
            panel.update(cx, |p, _| {
                p.set_image_submit_sink(Rc::new(move |_, _, _, _| {
                    count.set(count.get() + 1);
                    true
                }))
            });
            cx.update(|w, cx| w.click("session-composer-send", cx));
            assert_eq!(sent.get(), 0, "loading guards actual painted Send");
            release_cancelled(loaded(A));
            release(loaded(A));
            release_sibling(loaded(B));
            cx.run_until_parked();
            paint(&panel, cx);
            assert!(!panel.read_with(cx, |p, _| p.attachments_loading()));
            resource.read_with(cx, |r, _| {
                assert_eq!(r.drafts().prompt, "saved prompt \n\t");
                assert_eq!(
                    r.drafts().prompt_images,
                    vec![loaded(B).payload, loaded(A).payload]
                );
                assert!(r.draft_images(source.image_mode()).is_empty());
                assert_eq!(r.draft_images(sibling.image_mode()), &[loaded(B).payload]);
            });
            cx.update(|w, _| assert!(w.find("session-draft-image-1").visible()));
        }
    }
}

#[gpui_kit::test]
fn explicit_queue_switch_does_not_retarget_a_held_import(cx: &mut TestAppContext) {
    use crate::domain::RuntimeState;
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.publish(&resource, cx);
    activate(&panel, true, cx);
    let (id, release) = held_import(&panel, DraftSlot::Steer, cx);
    paint(&panel, cx);
    resource.update(cx, |r, cx| {
        r.set_composer_mode(crate::resource::ComposerMode::FollowUp);
        cx.notify();
    });
    cx.run_until_parked();
    paint(&panel, cx);
    assert_eq!(
        panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot()),
        DraftSlot::FollowUp
    );
    cx.update(|w, _| assert!(w.try_find(format!("session-image-import-{id}")).is_none()));
    release(loaded(A));
    cx.run_until_parked();
    resource.read_with(cx, |r, _| {
        assert_eq!(r.draft_images(DraftMode::Steer), &[loaded(A).payload]);
        assert!(r.draft_images(DraftMode::FollowUp).is_empty());
        assert!(r.draft_images(DraftMode::Prompt).is_empty());
    });
}

#[gpui_kit::test]
fn removing_a_queued_preview_releases_payload_without_running_the_loader(cx: &mut TestAppContext) {
    let pool = super::import::Pool::shared();
    let held = pool.hold_capacity();
    let (resource, panel, cx) = setup(cx, 0);
    let payload = loaded(A).payload;
    let weak = std::sync::Arc::downgrade(&payload.data);
    resource.update(cx, |resource, _| {
        resource.set_draft_images(DraftMode::Prompt, vec![payload])
    });
    panel.update(cx, |panel, cx| panel.sync_attachment_previews(cx));
    cx.run_until_parked();
    assert_eq!(pool.waiting_count(), 1);
    assert!(weak.upgrade().is_some());
    resource.update(cx, |resource, _| {
        resource.set_draft_images(DraftMode::Prompt, vec![])
    });
    panel.update(cx, |panel, cx| panel.sync_attachment_previews(cx));
    cx.run_until_parked();
    assert_eq!(pool.waiting_count(), 0);
    assert!(weak.upgrade().is_none());
    drop(held);
    cx.run_until_parked();
    assert!(resource.read_with(cx, |resource, _| {
        resource.draft_images(DraftMode::Prompt).is_empty()
    }));
    assert!(panel.read_with(cx, |panel, _| {
        panel.composer_state.attachments.previews.is_empty()
    }));
}

#[gpui_kit::test]
fn closing_a_panel_cancels_queued_import_and_releases_its_source(cx: &mut TestAppContext) {
    let pool = super::import::Pool::shared();
    let held = pool.hold_capacity();
    let (root, _, panel, cx) = crate::panel::tests::setup_with_root(cx, 0);
    let payload = loaded(A).payload;
    let source = std::sync::Arc::downgrade(&payload.data);
    panel.update(cx, |panel, cx| {
        panel.start_image_job(
            DraftSlot::Prompt,
            ImageSource::Retained(payload),
            "held".into(),
            cx,
        )
    });
    cx.run_until_parked();
    assert_eq!(pool.waiting_count(), 1);
    let weak = panel.downgrade();
    root.update(cx, |root, cx| {
        root.panel = None;
        cx.notify();
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|_, _| drop(panel));
    cx.run_until_parked();
    assert!(weak.upgrade().is_none());
    assert!(source.upgrade().is_none());
    assert_eq!(pool.waiting_count(), 0);
    drop(held);
    cx.run_until_parked();
}

#[test]
fn supported_files_keep_the_original_bytes_and_actual_mime() {
    for (format, mime) in [
        (image::ImageFormat::Png, "image/png"),
        (image::ImageFormat::Jpeg, "image/jpeg"),
        (image::ImageFormat::WebP, "image/webp"),
        (image::ImageFormat::Gif, "image/gif"),
    ] {
        let decoded = image::ImageReader::new(Cursor::new(bytes(A)))
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap();
        let decoded = if format == image::ImageFormat::Jpeg {
            image::DynamicImage::ImageRgb8(decoded.to_rgb8())
        } else {
            decoded
        };
        let mut encoded = Cursor::new(Vec::new());
        decoded.write_to(&mut encoded, format).unwrap();
        let expected = encoded.into_inner();
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(&expected).unwrap();
        let result = load_image(
            ImageSource::File(file.path().to_owned()),
            "photo.txt".into(),
        )
        .unwrap();
        assert_eq!(result.payload.mime_type, mime);
        assert_eq!(bytes(&result.payload.data), expected);
        assert_eq!(result.payload.display_name.as_deref(), Some("photo.txt"));
        assert_eq!(result.preview.image().bytes(), expected);
    }
}

#[test]
fn clipboard_rasters_convert_to_png_with_the_same_pixels() {
    let decoded = image::ImageReader::new(Cursor::new(bytes(A)))
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap();
    for format in [image::ImageFormat::Bmp, image::ImageFormat::Tiff] {
        let mut encoded = Cursor::new(Vec::new());
        decoded.write_to(&mut encoded, format).unwrap();
        let encoded = encoded.into_inner();
        let result =
            load_image(ImageSource::Clipboard(encoded.clone()), "clipboard".into()).unwrap();
        assert_eq!(result.payload.mime_type, "image/png");
        let png = bytes(&result.payload.data);
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        let restored = image::ImageReader::new(Cursor::new(png))
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!(
            restored.to_rgba8().as_raw(),
            &[255, 0, 0, 255, 0, 255, 0, 255]
        );
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(&encoded).unwrap();
        assert!(matches!(
            load_image(ImageSource::File(file.path().to_owned()), "image".into()),
            Err(MessageId::SessionImageUnsupported)
        ));
    }
}

#[test]
fn invalid_and_oversized_inputs_are_refused() {
    assert!(matches!(
        load_image(
            ImageSource::Clipboard(b"not an image".to_vec()),
            "bad".into()
        ),
        Err(MessageId::SessionImageUnsupported)
    ));
    assert!(matches!(
        load_image(
            ImageSource::Clipboard(b"\x89PNG\r\n\x1a\n".to_vec()),
            "broken".into()
        ),
        Err(MessageId::SessionImageInvalid)
    ));
    assert!(matches!(
        load_image(
            ImageSource::Clipboard(vec![0; super::MAX_BYTES + 1]),
            "large".into()
        ),
        Err(MessageId::SessionImageTooLarge)
    ));
    let directory = tempfile::tempdir().unwrap();
    assert!(matches!(
        load_image(
            ImageSource::File(directory.path().to_owned()),
            "directory".into()
        ),
        Err(MessageId::SessionImageReadFailed)
    ));
    assert!(matches!(
        load_image(
            ImageSource::File(directory.path().join("missing.png")),
            "missing".into()
        ),
        Err(MessageId::SessionImageReadFailed)
    ));
    let file = tempfile::NamedTempFile::new().unwrap();
    file.as_file()
        .set_len((super::MAX_BYTES + 1) as u64)
        .unwrap();
    assert!(matches!(
        load_image(ImageSource::File(file.path().to_owned()), "large".into()),
        Err(MessageId::SessionImageTooLarge)
    ));
}

#[test]
fn a_four_k_tiff_clipboard_capture_converts_below_the_encoded_file_limit() {
    let raster = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        3840,
        2160,
        image::Rgba([255, 0, 0, 255]),
    ));
    let mut tiff = Cursor::new(Vec::new());
    raster
        .write_to(&mut tiff, image::ImageFormat::Tiff)
        .unwrap();
    let tiff = tiff.into_inner();
    assert!(tiff.len() > super::MAX_BYTES);
    assert!(tiff.len() < super::MAX_CLIPBOARD_RASTER_BYTES);
    let loaded = load_image(ImageSource::Clipboard(tiff), "capture".into()).unwrap();
    assert_eq!(loaded.payload.mime_type, "image/png");
    let png = bytes(&loaded.payload.data);
    assert!(png.len() < super::MAX_BYTES);
    let restored = image::ImageReader::new(Cursor::new(png))
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap();
    assert_eq!((restored.width(), restored.height()), (3840, 2160));
    assert_eq!(&restored.to_rgba8().as_raw()[..4], &[255, 0, 0, 255]);
}

#[test]
fn a_huge_png_header_is_rejected_before_decoding_pixels() {
    let mut png = bytes(A);
    png[16..20].copy_from_slice(&16_385_u32.to_be_bytes());
    // PNG's independently calculated IHDR CRC, so the size limit is the rejection.
    let mut crc = u32::MAX;
    for byte in &png[12..29] {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    png[29..33].copy_from_slice(&(!crc).to_be_bytes());
    assert!(matches!(
        load_image(ImageSource::Clipboard(png), "wide".into()),
        Err(MessageId::SessionImageTooLarge)
    ));
}

#[gpui_kit::test]
fn image_only_send_and_refusal_preserve_the_complete_draft(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    let captured = Rc::new(RefCell::new(Vec::<(String, Vec<PromptImage>)>::new()));
    let accepted = Rc::new(Cell::new(false));
    let receipt = captured.clone();
    let accept = accepted.clone();
    panel.update(cx, |panel, cx| {
        panel.set_image_submit_sink(Rc::new(move |_, text, images, _| {
            receipt.borrow_mut().push((text, images));
            accept.get()
        }));
        panel.import_images(
            DraftSlot::Prompt,
            vec![ImageSource::Clipboard(bytes(A))],
            cx,
        );
    });
    // Direct submission is also guarded before the import completes.
    panel.update_in(cx, |panel, window, cx| panel.submit_draft(window, cx));
    assert!(captured.borrow().is_empty());
    cx.run_until_parked();
    for _ in 0..3 {
        paint(&panel, cx);
    }
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert_eq!(captured.borrow().len(), 1);
    assert_eq!(captured.borrow()[0].0, "");
    assert_eq!(&*captured.borrow()[0].1[0].data, A);
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).len()),
        1
    );
    accepted.set(true);
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert_eq!(captured.borrow().len(), 2);
    assert!(resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).is_empty()));
    assert!(panel.read_with(cx, |p, _| p.notice.is_none()));
}

#[gpui_kit::test]
fn imports_keep_selection_order_and_removed_jobs_never_revive(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    let (first, second) = panel.update(cx, |p, cx| {
        p.import_images(
            DraftSlot::Prompt,
            vec![
                ImageSource::Clipboard(bytes(A)),
                ImageSource::Clipboard(bytes(B)),
            ],
            cx,
        );
        let first = p.composer_state.attachments.jobs[0].id;
        let second = p.composer_state.attachments.jobs[1].id;
        p.finish_image_job(second, Ok(loaded(B)), cx);
        assert!(p.attachments_loading());
        (first, second)
    });
    assert!(resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).is_empty()));
    paint(&panel, cx);
    cx.update(|window, cx| window.click(format!("session-image-import-remove-{first}"), cx));
    panel.update(cx, |p, cx| {
        p.finish_image_job(first, Ok(loaded(A)), cx);
        p.finish_image_job(second, Ok(loaded(B)), cx);
    });
    cx.run_until_parked();
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .draft_images(DraftMode::Prompt)
            .iter()
            .map(|p| p.data.to_string())
            .collect::<Vec<_>>()),
        [B]
    );
}

#[gpui_kit::test]
fn reverse_completions_append_in_order_to_the_original_mode(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    panel.update(cx, |p, cx| {
        p.import_images(
            DraftSlot::Steer,
            vec![
                ImageSource::Clipboard(bytes(A)),
                ImageSource::Clipboard(bytes(B)),
            ],
            cx,
        );
        let first = p.composer_state.attachments.jobs[0].id;
        let second = p.composer_state.attachments.jobs[1].id;
        let editor = p.composer_state.composer.read(cx).value().to_string();
        p.resource.update(cx, |resource, _| {
            let _ = p.composer_state.draft_binding.rebind(
                DraftSlot::FollowUp,
                &editor,
                resource.drafts_mut(),
            );
        });
        assert_eq!(p.composer_state.draft_binding.slot(), DraftSlot::FollowUp);
        p.finish_image_job(second, Ok(loaded(B)), cx);
        p.finish_image_job(first, Ok(loaded(A)), cx);
    });
    cx.run_until_parked();
    resource.read_with(cx, |r, _| {
        assert_eq!(
            r.draft_images(DraftMode::Steer)
                .iter()
                .map(|p| p.data.to_string())
                .collect::<Vec<_>>(),
            [A, B]
        );
        assert!(r.draft_images(DraftMode::FollowUp).is_empty());
        assert!(r.draft_images(DraftMode::Prompt).is_empty());
    });
}

#[gpui_kit::test]
fn native_paste_imports_an_image_and_plain_text_once(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    let image = Image::from_bytes(ImageFormat::Png, bytes(A));
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_image(&image)));
    cx.simulate_keystrokes("cmd-v");
    cx.run_until_parked();
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).len()),
        1
    );
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("plain text".into())));
    cx.simulate_keystrokes("cmd-v");
    cx.run_until_parked();
    assert_eq!(
        panel.read_with(cx, |p, cx| p
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
        "plain text"
    );
    let mut mixed = ClipboardItem::new_string(" + mixed".into());
    mixed
        .entries
        .extend(ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, bytes(B))).entries);
    cx.update(|_, cx| cx.write_to_clipboard(mixed));
    cx.simulate_keystrokes("cmd-v");
    cx.run_until_parked();
    assert_eq!(
        panel.read_with(cx, |p, cx| p
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
        "plain text + mixed"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).len()),
        2
    );
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-draft-image-remove-0", cx));
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).len()),
        1
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt)[0]
            .data
            .to_string()),
        B
    );
    assert!(panel.read_with(cx, |p, _| p.image_viewer.is_none()));
}

#[gpui_kit::test]
fn native_file_selection_keeps_the_mode_captured_when_the_picker_opened(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    let directory = tempfile::tempdir().unwrap();
    let paths = vec![
        directory.path().join("画面.png"),
        directory.path().join("other.txt"),
    ];
    std::fs::write(&paths[0], bytes(A)).unwrap();
    std::fs::write(&paths[1], bytes(B)).unwrap();
    for _ in 0..3 {
        paint(&panel, cx);
    }
    cx.update(|window, cx| window.click("session-attach-images", cx));
    cx.run_until_parked();
    presentation_source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Running);
    presentation_source.publish(&resource, cx);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && options.multiple && !options.directories);
        Some(paths)
    });
    cx.run_until_parked();
    resource.read_with(cx, |r, _| {
        let images = r.draft_images(DraftMode::Prompt);
        assert_eq!(images.len(), 2);
        assert_eq!(&*images[0].data, A);
        assert_eq!(&*images[1].data, B);
        assert_eq!(images[0].display_name.as_deref(), Some("画面.png"));
        assert_eq!(images[1].mime_type, "image/png");
        assert!(r.draft_images(DraftMode::Steer).is_empty());
    });
}

#[gpui_kit::test]
fn external_file_drop_reaches_the_production_composer(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&bytes(B)).unwrap();
    for _ in 0..3 {
        paint(&panel, cx);
    }
    let position = cx.update(|window, _| window.find("session-composer-input").bounds().center());
    cx.simulate_event(gpui_kit::FileDropEvent::Entered {
        position,
        paths: gpui_kit::ExternalPaths(vec![file.path().to_owned()].into()),
    });
    paint(&panel, cx);
    cx.simulate_event(gpui_kit::FileDropEvent::Submit { position });
    cx.run_until_parked();
    resource.read_with(cx, |r, _| {
        assert_eq!(r.draft_images(DraftMode::Prompt).len(), 1);
        assert_eq!(&*r.draft_images(DraftMode::Prompt)[0].data, B);
    });
}

#[gpui_kit::test]
fn attachment_limit_keeps_the_first_twelve_selections(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    panel.update(cx, |p, cx| {
        p.import_images(
            DraftSlot::Prompt,
            (0..13).map(|_| ImageSource::Clipboard(bytes(A))).collect(),
            cx,
        )
    });
    assert!(panel.read_with(cx, |p, _| p.notice.is_some()));
    cx.run_until_parked();
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).len()),
        12
    );
}

#[gpui_kit::test]
fn user_gallery_shares_one_bubble_and_opens_the_selected_original(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    source.resource.apply_session_event(
        (crate::pi::protocol::PiEvent::MessageEnd {
            message: crate::pi::protocol::normalize_message(
                serde_json::json!({"role":"user", "content":[{"type":"text","text":"compare these"},
                {"type":"image","mimeType":"image/png","data":A},
                {"type":"image","mimeType":"image/png","data":B}]}),
            ),
        })
        .into(),
    );
    source.publish(&resource, cx);
    cx.run_until_parked();
    assert_eq!(
        panel.read_with(cx, |p, _| p.transcript.presentation.borrow().rows.len()),
        1
    );
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::register_themes(cx);
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx);
        });
        for width in [400., 1200.] {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(900.)));
            for _ in 0..4 {
                paint(&panel, cx);
            }
            cx.update(|window, _| {
                let bubble = window.find("session-user-bubble").bounds();
                let left = window.find("session-user-image-1").bounds();
                let right = window.find("session-user-image-2").bounds();
                assert_eq!(left.top(), right.top());
                assert!(left.right() <= right.left());
                assert!(left.left() >= bubble.left() && right.right() <= bubble.right());
                assert!(left.size.width > gpui_kit::px(0.));
            });
        }
    }
    cx.update(|window, cx| window.click("session-user-image-2", cx));
    assert_eq!(
        panel.read_with(cx, |p, _| p
            .image_viewer
            .as_ref()
            .unwrap()
            .image
            .bytes()
            .to_vec()),
        bytes(B)
    );
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-image-viewer-close", cx));
    assert!(panel.read_with(cx, |p, _| p.image_viewer.is_none()));
}
