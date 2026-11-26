use super::*;
use crate::capture::ImageKind;

/// A 1×1 opaque red PNG.
const RED_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[test]
fn iterm2_inline_png_decodes_to_rgba() {
    let mut payload = b"1337;File=inline=1:".to_vec();
    payload.extend_from_slice(base64(RED_PNG).as_bytes());
    let (width, height, rgba) = decode(ImageKind::Iterm2, &payload).expect("png");
    assert_eq!((width, height), (1, 1));
    assert_eq!(rgba.len(), 4);
    assert!(rgba[3] > 0);
}

#[test]
fn kitty_png_and_raw_rgba_decode() {
    let mut png = b"Gf=100,a=T;".to_vec();
    png.extend_from_slice(base64(RED_PNG).as_bytes());
    assert_eq!(
        decode(ImageKind::Kitty, &png).map(|(w, h, _)| (w, h)),
        Some((1, 1))
    );

    let mut raw = b"Ga=T,f=32,s=2x1;".to_vec();
    raw.extend_from_slice(base64(&[1, 2, 3, 255, 4, 5, 6, 255]).as_bytes());
    let (width, height, rgba) = decode(ImageKind::Kitty, &raw).expect("raw");
    assert_eq!((width, height), (2, 1));
    assert_eq!(rgba, vec![1, 2, 3, 255, 4, 5, 6, 255]);
}

#[test]
fn sixel_is_counted_but_not_decoded() {
    assert!(decode(ImageKind::Sixel, b"q#0;2;0;0;0").is_none());
}

#[test]
fn the_store_bounds_images_and_filters_the_viewport() {
    let store = Store::default();
    let visible = store
        .insert(2, 0, 1, 1, vec![0, 0, 0, 255])
        .expect("insert");
    assert_eq!(store.placements(0, 4), vec![visible]);
    assert!(store.placements(8, 4).is_empty());
    assert!(store.rgba(visible.id).is_some());
    assert!(store.insert(0, 0, 0, 1, vec![]).is_none());
}
