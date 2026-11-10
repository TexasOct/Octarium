use super::*;

#[test]
fn native_transport_reencodes_only_admitted_static_rgba_and_holds_reservation() {
    let _lock = super::super::tests::TEST_LOCK.lock().unwrap();
    let pool = super::super::tests::pool(super::super::RESIDENT_BUDGET);
    let decoded = super::super::decode_reserved(
        &super::super::tests::png(2, 2),
        Resolution::Thumbnail,
        pool.reserve(16).unwrap(),
    )
    .unwrap();
    let native = encode(decoded).unwrap();
    assert_eq!(pool.bytes.load(std::sync::atomic::Ordering::Relaxed), 16);
    let png = base64::engine::general_purpose::STANDARD
        .decode(native.uri.strip_prefix("data:image/png;base64,").unwrap())
        .unwrap();
    let raster = image::load_from_memory(&png).unwrap().into_rgba8();
    assert_eq!((raster.width(), raster.height()), (2, 2));
    assert_eq!(&raster.as_raw()[..4], &[10, 20, 30, 255]);
    drop(native);
    assert_eq!(pool.bytes.load(std::sync::atomic::Ordering::Relaxed), 0);
}
