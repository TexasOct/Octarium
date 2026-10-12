use super::{ImageTile, Presentation};
use crate::theme::MaterialTokens;
use gpui_kit::component::{Root, StyledExt as _};
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Context, Image, ImageFormat, IntoElement, ObjectFit, ParentElement as _,
    Render, SharedString, Styled as _, TestAppContext, VisualContext as _, VisualTestContext,
    Window, div, px,
};
use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

type Opened = Rc<RefCell<Vec<(Arc<Image>, SharedString)>>>;

struct Tiles {
    image: Arc<Image>,
    opened: Opened,
    interactive: bool,
}

impl Render for Tiles {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        let mut body = div().v_flex().w(px(320.));
        for (id, mode) in [
            ("thumbnail", Presentation::Thumbnail),
            ("gallery", Presentation::Gallery),
            ("single", Presentation::GallerySingle),
        ] {
            let mut tile = ImageTile::new(
                id,
                self.image.clone(),
                "Open picture",
                "Unreadable picture",
                mode,
            );
            if self.interactive {
                let opened = self.opened.clone();
                tile = tile.on_open(
                    "Preview title",
                    Rc::new(move |image, text, _| {
                        opened.borrow_mut().push((image.clone(), text.clone()));
                    }),
                );
            }
            let tile = tile.render(&tokens);
            body = body.child(match mode {
                Presentation::Thumbnail => tile,
                Presentation::Gallery | Presentation::GallerySingle => tile.w_full().min_w_0(),
            });
        }
        body
    }
}

fn setup(
    cx: &mut TestAppContext,
    interactive: bool,
) -> (Arc<Image>, Opened, &mut VisualTestContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    // Declared PNG with corrupt bytes exercises GPUI's actual error fallback.
    let image = Arc::new(Image::from_bytes(ImageFormat::Png, vec![0, 1, 2]));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let retained = image.clone();
    let sent = opened.clone();
    let (_, visual) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|_| Tiles {
            image: retained,
            opened: sent,
            interactive,
        });
        Root::new(view, window, cx)
    });
    visual.simulate_resize(gpui_kit::size(px(640.), px(800.)));
    draw(visual);
    (image, opened, visual)
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

#[test]
fn presentations_choose_the_source_object_fit() {
    assert!(matches!(Presentation::Thumbnail.fit(), ObjectFit::Cover));
    assert!(matches!(Presentation::Gallery.fit(), ObjectFit::Contain));
    assert!(matches!(
        Presentation::GallerySingle.fit(),
        ObjectFit::Contain
    ));
}

#[gpui_kit::test]
fn thumbnail_and_gallery_keep_independent_bounds_and_labels(cx: &mut TestAppContext) {
    let (_, _, cx) = setup(cx, false);
    cx.update(|window, _| {
        for (id, width, height) in [
            ("thumbnail", 120., 84.),
            ("gallery", 320., 152.),
            ("single", 320., 208.),
        ] {
            let tile = window.find(id);
            assert!(tile.visible());
            assert_eq!(tile.label(), Some("Open picture"));
            assert_eq!(tile.bounds().size, gpui_kit::size(px(width), px(height)));
        }
    });
}

#[gpui_kit::test]
fn actual_tile_click_delivers_the_original_arc_and_supplied_description(cx: &mut TestAppContext) {
    let (image, opened, cx) = setup(cx, true);
    for id in ["thumbnail", "gallery", "single"] {
        cx.update(|window, cx| window.click(id, cx));
    }
    let calls = opened.borrow();
    assert_eq!(calls.len(), 3);
    for (received, description) in calls.iter() {
        assert!(Arc::ptr_eq(received, &image));
        assert_eq!(description.as_str(), "Preview title");
    }
}

#[gpui_kit::test]
fn tile_without_callback_stays_inert(cx: &mut TestAppContext) {
    let (_, opened, cx) = setup(cx, false);
    for id in ["thumbnail", "gallery", "single"] {
        cx.update(|window, cx| window.click(id, cx));
    }
    assert!(opened.borrow().is_empty());
}

#[gpui_kit::test]
async fn corrupt_cached_image_paints_readable_fallback_in_each_mode(cx: &mut TestAppContext) {
    let (_, _, cx) = setup(cx, false);
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(1), |window, _| {
        ["thumbnail", "gallery", "single"]
            .iter()
            .all(|id| window.within(*id).try_find("image-tile-fallback").is_some())
    })
    .await;
    cx.update(|window, _| {
        for id in ["thumbnail", "gallery", "single"] {
            let fallback = window.within(id).find("image-tile-fallback");
            assert!(fallback.visible());
            assert_eq!(fallback.label(), Some("Unreadable picture"));
            assert!(fallback.bounds().size.height > px(0.));
        }
    });
}
