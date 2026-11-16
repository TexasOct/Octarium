use std::{
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use super::*;
use crate::parsing::SourceText;

fn catalog(service: &SyntaxService) -> CatalogSnapshot {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match service.catalog_state() {
            CatalogRead::Ready(catalog) => return catalog,
            CatalogRead::Unavailable => {
                panic!("bundled registry failed: {:?}", service.bootstrap_error())
            }
            CatalogRead::Pending => {}
        }
        assert!(Instant::now() < deadline, "bundled registry timed out");
        thread::yield_now();
    }
}

#[test]
fn real_parse_edit_source_close_fences_and_theme_remap_keep_source() {
    let dir = tempfile::tempdir().unwrap();
    let service = SyntaxService::start(dir.path().to_owned()).unwrap();
    let catalog = catalog(&service);
    let language = catalog.detect(Path::new("fixture.rs"), "fn main() {}");
    let mut binding = service
        .open(SourceKey::new("first"), language.clone())
        .unwrap();
    let revision = binding
        .submit(SourceText::from("fn main() { let x = 1; }\n"))
        .unwrap();
    let update = binding
        .wait_current(
            revision,
            Some(catalog.generation()),
            Duration::from_secs(60),
        )
        .expect("real parse completion");
    let AcceptedUpdate::Scopes(scopes) = binding.accept(update.clone(), Some(&catalog)).unwrap()
    else {
        panic!("expected parsed scopes")
    };
    assert_eq!(scopes.scopes().source_str(), "fn main() { let x = 1; }\n");
    let before = binding.accepted_identity();
    binding
        .paint(
            &scopes,
            &catalog,
            &SyntaxAppearance::default(),
            0..scopes.scopes().len(),
        )
        .unwrap();
    binding
        .paint(
            &scopes,
            &catalog,
            &SyntaxAppearance {
                dark: true,
                theme: None,
            },
            0..scopes.scopes().len(),
        )
        .unwrap();
    assert_eq!(binding.accepted_identity(), before);
    let replacement = service.open(SourceKey::new("second"), language).unwrap();
    assert!(matches!(
        replacement.accept(update.clone(), Some(&catalog)),
        Err(StaleAcceptance::ForeignBinding { .. })
    ));
    let next = binding.submit(SourceText::from("fn other() {}\n")).unwrap();
    assert!(matches!(
        binding.accept(update, Some(&catalog)),
        Err(StaleAcceptance::Superseded { .. })
    ));
    let deadline = Instant::now() + Duration::from_secs(60);
    let update = loop {
        if let Some(update) = binding.poll_current(Some(catalog.generation())) {
            if update.edit_revision() == next {
                break update;
            }
            assert!(matches!(
                binding.accept(update, Some(&catalog)),
                Err(StaleAcceptance::Superseded { .. })
            ));
        }
        assert!(Instant::now() < deadline, "newest parse timed out");
        thread::yield_now();
    };
    assert!(binding.accept(update.clone(), Some(&catalog)).is_ok());
    binding.close();
    assert!(matches!(
        binding.accept(update, Some(&catalog)),
        Err(StaleAcceptance::Closed)
    ));
    assert!(binding.submit(SourceText::from("late")).is_err());
}

#[test]
fn real_resource_reload_receipt_is_exact_and_claimed_once() {
    let dir = tempfile::tempdir().unwrap();
    let service = SyntaxService::start(dir.path().to_owned()).unwrap();
    catalog(&service);
    let request = service.reload().unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let receipt = loop {
        if let Some(receipt) = service.claim(request) {
            break receipt;
        }
        assert!(Instant::now() < deadline, "reload receipt timed out");
        thread::yield_now();
    };
    assert!(matches!(receipt, ResourceOutcome::Completed { request: id, .. } if id == request));
    assert!(service.claim(request).is_none());
    assert!(service.claim(request + 1).is_none());
}

#[test]
fn oversized_source_refuses_admission_and_invalidates_older_scopes() {
    let dir = tempfile::tempdir().unwrap();
    let service = SyntaxService::start(dir.path().to_owned()).unwrap();
    let catalog = catalog(&service);
    let language = catalog.detect(Path::new("fixture.rs"), "fn main() {}");
    let mut binding = service.open(SourceKey::new("quota"), language).unwrap();
    let revision = binding.submit(SourceText::from("fn main() {}\n")).unwrap();
    let update = binding
        .wait_current(
            revision,
            Some(catalog.generation()),
            Duration::from_secs(60),
        )
        .unwrap();
    assert!(binding.accept(update.clone(), Some(&catalog)).is_ok());
    let retained = service.retained_source();
    let oversized: Arc<str> = "x".repeat(RETAINED_SOURCE + 1).into();
    assert!(matches!(
        binding.submit(SourceText::from(oversized)),
        Err(SyntaxAdmissionError::SourceBudget { .. })
    ));
    assert_eq!(service.retained_source(), retained);
    assert!(matches!(
        binding.accept(update, Some(&catalog)),
        Err(StaleAcceptance::Superseded { .. })
    ));
    binding.close();
    drop(binding);
    let deadline = Instant::now() + Duration::from_secs(5);
    while service.live_bindings() != 0 || service.retained_source() != 0 {
        assert!(
            Instant::now() < deadline,
            "closed source lease was not reclaimed"
        );
        thread::yield_now();
    }
}
