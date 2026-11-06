use std::{cell::RefCell, rc::Rc, sync::Weak};

use gpui_kit::{
    AppContext as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualContext as _,
    component::Root,
    div, px,
    test::{TestAppContextExt as _, TestWindowExt as _},
};

use super::*;

fn pool(limit: usize) -> Arc<Budget> {
    Arc::new(Budget {
        bytes: AtomicUsize::new(0),
        decoders: AtomicUsize::new(0),
        limit,
    })
}
fn png(width: u32, height: u32) -> Vec<u8> {
    let pixels = image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]));
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(pixels)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

struct MountedImage {
    source: Arc<Image>,
    visible: bool,
    observed: Rc<RefCell<Option<Weak<RenderImage>>>>,
}
impl Render for MountedImage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut body = div().size_full();
        if self.visible {
            let ImageSource::Custom(load) = thumbnail(self.source.clone()) else {
                unreachable!()
            };
            let observed = self.observed.clone();
            body = body.child(
                gpui_kit::img(move |window: &mut Window, cx: &mut App| {
                    let result = load(window, cx);
                    if let Some(Ok(image)) = &result {
                        *observed.borrow_mut() = Some(Arc::downgrade(image));
                    }
                    result
                })
                .w(px(100.))
                .h(px(100.)),
            );
        }
        body
    }
}

#[gpui_kit::test]
async fn unmount_releases_pixels_and_atlas_without_global_asset_retention(cx: &mut TestAppContext) {
    octarium_test_support::app::init_sessions_app(cx);
    let source = Arc::new(Image::from_bytes(
        gpui_kit::ImageFormat::Png,
        png(1024, 256),
    ));
    let observed = Rc::new(RefCell::new(None));
    let mut view = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|_| MountedImage {
            source: source.clone(),
            visible: true,
            observed: observed.clone(),
        });
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    let view = view.unwrap();
    let handle = visual.window_handle();
    visual
        .wait_for(handle, Duration::from_secs(2), |_, _| {
            observed.borrow().is_some()
        })
        .await;
    let first = observed.borrow().as_ref().unwrap().upgrade().unwrap();
    for _ in 0..3 {
        visual.update(|window, cx| {
            window.refresh();
            window.render_frame(cx);
        });
        visual.run_until_parked();
    }
    assert!(Arc::ptr_eq(
        &first,
        &observed.borrow().as_ref().unwrap().upgrade().unwrap()
    ));
    visual.update(|window, cx| {
        assert!(window.has_image_atlas_entry(&first));
        assert!(!ImageSource::Image(source.clone()).is_asset_cached(cx));
    });
    view.update(visual, |view, cx| {
        view.visible = false;
        cx.notify();
    });
    for _ in 0..3 {
        visual.update(|window, cx| {
            window.refresh();
            window.render_frame(cx);
        });
        visual.run_until_parked();
    }
    visual.update(|window, _| assert!(!window.has_image_atlas_entry(&first)));
    let weak = Arc::downgrade(&first);
    drop(first);
    assert!(weak.upgrade().is_none());
}

#[gpui_kit::test]
fn unmount_cancels_a_decode_waiter_without_retaining_encoded_bytes(cx: &mut TestAppContext) {
    let decoders = budget(Resolution::Thumbnail);
    let first = decoders.decoder().unwrap();
    let second = decoders.decoder().unwrap();
    let source = Arc::new(Image::from_bytes(gpui_kit::ImageFormat::Png, png(2, 2)));
    let weak = Arc::downgrade(&source);
    let lease = cx.new(|cx| ImageLease::new(source, Resolution::Thumbnail, cx));
    cx.run_until_parked();
    assert!(weak.upgrade().is_some());
    // Drop inside an App update so GPUI drains released entities and drops
    // their tasks; merely dropping the handle outside an update defers cleanup.
    cx.update(|_| drop(lease));
    cx.run_until_parked();
    assert!(weak.upgrade().is_none());
    drop(first);
    drop(second);
}

#[test]
fn thumbnail_is_bounded_and_full_preserves_pixels() {
    let bytes = png(1024, 256);
    let pool = pool(RESIDENT_BUDGET);
    let thumb = decode(
        &bytes,
        Resolution::Thumbnail,
        pool.reserve(Resolution::Thumbnail.reservation()).unwrap(),
    )
    .unwrap();
    assert_eq!(thumb.image.size(0).width.0, 512);
    assert_eq!(thumb.image.size(0).height.0, 128);
    assert_eq!(&thumb.image.as_bytes(0).unwrap()[..4], &[30, 20, 10, 255]);
    assert_eq!(thumb.image.frame_count(), 1);
    assert_eq!(pool.bytes.load(Ordering::Relaxed), 512 * 128 * 4);
    let full = decode(
        &bytes,
        Resolution::Full,
        pool.reserve(Resolution::Full.reservation()).unwrap(),
    )
    .unwrap();
    assert_eq!(full.image.size(0).width.0, 1024);
    let weak = Arc::downgrade(&full.image);
    drop(full);
    assert!(weak.upgrade().is_none());
    drop(thumb);
    assert_eq!(pool.bytes.load(Ordering::Relaxed), 0);
}

#[test]
fn small_thumbnail_never_upscales_or_exceeds_its_exact_reservation() {
    let pool = pool(16);
    let decoded = decode(&png(2, 2), Resolution::Thumbnail, pool.reserve(16).unwrap()).unwrap();
    assert_eq!(decoded.image.size(0).width.0, 2);
    assert_eq!(decoded.image.size(0).height.0, 2);
    assert_eq!(pool.bytes.load(Ordering::Relaxed), 16);
    drop(decoded);
    assert_eq!(pool.bytes.load(Ordering::Relaxed), 0);
}

#[test]
fn budget_and_decoder_slots_release_on_failure_or_cancellation() {
    let pool = pool(1024);
    let first = pool.reserve(768).unwrap();
    assert!(pool.reserve(257).is_none());
    drop(first);
    let reservation = pool.reserve(1024).unwrap();
    assert!(decode(b"invalid", Resolution::Full, reservation).is_err());
    assert_eq!(pool.bytes.load(Ordering::Relaxed), 0);
    let a = pool.decoder().unwrap();
    let b = pool.decoder().unwrap();
    assert!(pool.decoder().is_none());
    drop(a);
    assert!(pool.decoder().is_some());
    drop(b);
    assert_eq!(pool.decoders.load(Ordering::Relaxed), 0);
}

#[test]
fn animations_decode_only_one_frame_and_rejected_inputs_release_budget() {
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
        for color in [[255, 0, 0, 255], [0, 255, 0, 255]] {
            encoder
                .encode_frame(image::Frame::new(image::RgbaImage::from_pixel(
                    2,
                    2,
                    image::Rgba(color),
                )))
                .unwrap();
        }
    }
    let pool = pool(RESIDENT_BUDGET);
    let decoded = decode(
        &bytes,
        Resolution::Full,
        pool.reserve(Resolution::Full.reservation()).unwrap(),
    )
    .unwrap();
    assert_eq!(decoded.image.frame_count(), 1);
    assert_eq!(&decoded.image.as_bytes(0).unwrap()[..4], &[0, 0, 255, 255]);
    drop(decoded);
    assert!(
        decode(
            &vec![0; MAX_ENCODED + 1],
            Resolution::Thumbnail,
            pool.reserve(Resolution::Thumbnail.reservation()).unwrap()
        )
        .is_err()
    );
    assert_eq!(pool.bytes.load(Ordering::Relaxed), 0);
}
