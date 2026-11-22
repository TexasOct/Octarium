use std::{thread, time::Instant};

use super::*;

mod mounted;

fn catalog(service: &SyntaxService) -> CatalogSnapshot {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match service.catalog_state() {
            CatalogRead::Ready(catalog) => return catalog,
            CatalogRead::Unavailable => {
                panic!("bundled registry failed: {:?}", service.bootstrap_error());
            }
            CatalogRead::Pending => {}
        }
        assert!(Instant::now() < deadline, "syntax catalog did not publish");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn accepted_catalog_populates_settings_with_actual_stable_theme_ids() {
    let directory = tempfile::tempdir().unwrap();
    let service = SyntaxService::start(directory.path().to_path_buf()).unwrap();
    let catalog = catalog(&service);
    let view = catalog_view(SyntaxOwner(7), &catalog);
    assert_eq!(view.themes.len(), catalog.themes().len());
    assert!(!view.themes.is_empty());
    assert_eq!(view.syntax_revision, catalog.status().syntax_revision);
    assert_eq!(view.theme_revision, catalog.status().theme_revision);
    for (shown, actual) in view.themes.iter().zip(catalog.themes()) {
        assert_eq!(shown.id, actual.id);
        assert_eq!(shown.name, actual.name);
    }
}

#[test]
fn unknown_resource_receipt_never_reports_completion() {
    assert!(matches!(
        operation_state(ResourceOutcome::Unknown { request: 42 }),
        SyntaxOperationState::Unconfirmed
    ));
}
