use std::{
    thread,
    time::{Duration, Instant},
};

use super::*;
use crate::service::CatalogRead;

fn catalog(service: &SyntaxService) -> CatalogSnapshot {
    // Bootstrap links the real grammar closure on a worker; use the same
    // loaded-machine allowance as the service integration tests.
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match service.catalog_state() {
            CatalogRead::Ready(catalog) => return catalog,
            CatalogRead::Unavailable => {
                panic!("syntax bootstrap failed: {:?}", service.bootstrap_error())
            }
            CatalogRead::Pending => {}
        }
        assert!(Instant::now() < deadline, "syntax catalog did not publish");
        thread::sleep(Duration::from_millis(2));
    }
}

fn appearances(light: Option<String>, dark: Option<String>) -> [SyntaxAppearance; 2] {
    [
        SyntaxAppearance {
            dark: false,
            theme: light,
        },
        SyntaxAppearance {
            dark: true,
            theme: dark,
        },
    ]
}

fn painted(
    preview: &mut Preview,
    catalog: &CatalogSnapshot,
    themes: &[SyntaxAppearance; 2],
) -> [PreviewPaint; 2] {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let paint = preview.paint(catalog, themes);
        if paint.iter().all(|paint| !paint.runs.is_empty()) {
            return paint;
        }
        assert!(
            Instant::now() < deadline,
            "preview did not publish: {paint:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn accepted_theme_choices_drive_actual_preview_colors_without_reparsing_or_losing_source() {
    let directory = tempfile::tempdir().unwrap();
    let service = SyntaxService::start(directory.path().to_path_buf()).unwrap();
    let catalog = catalog(&service);
    let mut preview = Preview::new(service.clone());
    let default = painted(&mut preview, &catalog, &appearances(None, None));
    for paint in &default {
        assert_eq!(
            paint
                .runs
                .iter()
                .map(|run| run.text.as_str())
                .collect::<String>(),
            SOURCE
        );
        assert!(paint.diagnostic.is_none());
    }
    assert_ne!(default[0].runs, default[1].runs);
    assert_ne!(default[0].background, default[1].background);
    let mut changed = false;
    for theme in catalog.themes() {
        let selected = painted(
            &mut preview,
            &catalog,
            &appearances(Some(theme.id.clone()), None),
        );
        assert_eq!(
            selected[1], default[1],
            "light selection must not change dark"
        );
        changed |= selected[0] != default[0];
    }
    assert!(
        changed,
        "accepted theme selection must change actual preview styling"
    );
    assert_eq!(
        service.live_bindings(),
        1,
        "theme changes reuse one parsed source"
    );
    let missing = painted(
        &mut preview,
        &catalog,
        &appearances(Some("removed-theme".into()), None),
    );
    assert!(
        missing[0]
            .diagnostic
            .as_deref()
            .unwrap()
            .contains("removed-theme")
    );
    assert_eq!(missing[0].runs, default[0].runs);
}
