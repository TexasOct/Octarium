use super::{FOOTER_HEIGHT, HEADER_HEIGHT, TOOLBAR_WIDTH, card_size};

const CHROME: f32 = HEADER_HEIGHT + FOOTER_HEIGHT;

#[test]
fn wide_screenshot_canvas_follows_source_aspect_not_desktop_height() {
    let card = card_size((1280.0, 900.0), Some((1564, 122)), CHROME);
    assert_eq!(card.0, 960.0);
    assert!((card.1 - (958.0 * 122.0 / 1564.0 + CHROME + 2.0)).abs() < 0.01);
    assert!(card.1 < 170.0);
}

#[test]
fn portrait_is_height_bounded_and_tiny_source_is_never_upscaled() {
    let card = card_size((1280.0, 900.0), Some((300, 1200)), CHROME);
    assert_eq!(card, (178.0, 720.0));
    let tiny = card_size((1280.0, 900.0), Some((24, 16)), CHROME);
    assert_eq!(tiny, (TOOLBAR_WIDTH + 2.0, 16.0 + CHROME + 2.0));
    let oriented_landscape = card_size((1280.0, 900.0), Some((1200, 300)), CHROME);
    assert!(oriented_landscape.0 > card.0 && oriented_landscape.1 < card.1);
}

#[test]
fn viewport_resize_and_measured_chrome_bound_each_axis() {
    for viewport in [(320.0, 480.0), (240.0, 200.0), (2000.0, 180.0)] {
        for source in [(1564, 122), (122, 1564), (24, 16)] {
            let size = card_size(viewport, Some(source), CHROME);
            assert!(size.0 <= viewport.0 * 0.8 && size.1 <= viewport.1 * 0.8);
            assert!(size.0 <= 960.0 && size.1 <= 720.0);
        }
    }
    let large = card_size((1280.0, 900.0), Some((1564, 122)), CHROME);
    let small = card_size((320.0, 480.0), Some((1564, 122)), CHROME);
    assert!(small.0 < large.0 && small.1 < large.1);
    let taller_chrome = card_size((1280.0, 900.0), Some((1564, 122)), CHROME + 20.0);
    assert_eq!(taller_chrome, (large.0, large.1 + 20.0));
}

#[test]
fn pending_failure_and_unmeasured_viewport_stay_bounded() {
    assert_eq!(card_size((0.0, 0.0), None, CHROME), (0.0, 0.0));
    assert_eq!(
        card_size((f32::NAN, f32::INFINITY), None, CHROME),
        (0.0, 0.0)
    );
    assert_eq!(card_size((1280.0, 900.0), None, CHROME), (322.0, 250.0));
}
