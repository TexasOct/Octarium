use super::*;

pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        width,
        height,
        image::Rgba([255, 0, 0, 255]),
    ))
    .write_to(&mut out, image::ImageFormat::Png)
    .unwrap();
    out.into_inner()
}
#[test]
fn decoded_image_preserves_dimensions_and_bgra_channels() {
    let image = decode(&png(12, 6)).unwrap();
    assert_eq!((image.width, image.height), (12, 6));
    assert_eq!(image.image.frame_count(), 1);
    assert_eq!(&image.image.as_bytes(0).unwrap()[..4], &[0, 0, 255, 255]);
}
#[test]
fn corrupt_oversized_and_excessive_dimensions_are_rejected() {
    assert!(decode(b"not an image").is_err());
    assert!(decode(&vec![0; MAX_ENCODED_BYTES + 1]).is_err());
    assert!(decode(&png(32_769, 1)).is_err());
}
