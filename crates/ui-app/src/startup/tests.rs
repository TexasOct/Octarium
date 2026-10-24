use super::*;

#[test]
fn stale_startup_returns_original_resources_without_replacing_current() {
    let original = std::sync::Arc::new(());
    let stale = std::sync::Arc::new(());
    let mut publication = StartupPublication::pending(7);
    publication.publish(7, original.clone()).unwrap();
    let returned = publication.publish(6, stale.clone()).unwrap_err();
    assert!(std::sync::Arc::ptr_eq(&returned, &stale));
    assert!(std::sync::Arc::ptr_eq(
        publication.resources().unwrap(),
        &original
    ));
    assert!(publication.publish(7, stale).is_err());
}
