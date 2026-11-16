//! Opt-in native SessionManager fixture; no user sessions or runtime launch.
use std::path::Path;

use octarium_agent_protocol::{AgentCatalog, HistoryOpenLimits, HistoryPageLimits};
use serde_json::Value;

#[test]
#[ignore = "requires newly generated offline SessionManager fixture via OCTARIUM_PI_HISTORY_FIXTURE"]
fn installed_native_file_pages_match_session_manager_without_modification() {
    let manifest = std::env::var_os("OCTARIUM_PI_HISTORY_FIXTURE")
        .expect("explicit synthetic fixture required");
    let fixture: Value = serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    let path = Path::new(fixture["file"].as_str().unwrap());
    let original = std::fs::read(path).unwrap();
    let catalog =
        octarium_pi::agent::catalog::PiCatalog::with_model_reader(std::sync::Arc::new(|_| {
            panic!("history paging must not read model settings")
        }));
    let identity = octarium_agent_protocol::NativeSessionIdentity::new(
        octarium_domain::SessionId::new(fixture["session"].as_str().unwrap()),
        octarium_agent_protocol::NativeSessionRef::file(path),
    );
    let catalog: &dyn AgentCatalog = &catalog;
    let mut reader = catalog
        .open_history_pages(
            Path::new(fixture["workspace"].as_str().unwrap()),
            &identity,
            HistoryOpenLimits::default(),
        )
        .unwrap();
    let mut cursor = None;
    let mut all = Vec::new();
    let mut pages = 0;
    loop {
        let page = reader
            .read(
                cursor.as_ref(),
                HistoryPageLimits::new(17, 8192, 16384).unwrap(),
            )
            .unwrap();
        assert!(page.entries.len() <= 17);
        assert!(page.source_bytes <= 8192);
        assert!(page.scanned_bytes <= 16384);
        all.splice(
            0..0,
            page.entries.into_iter().map(|entry| entry.meta.raw.clone()),
        );
        pages += 1;
        cursor = page.next_older;
        if cursor.is_none() {
            break;
        }
    }
    assert!(pages > 50);
    assert_eq!(Value::Array(all), fixture["entries"]);
    assert_eq!(std::fs::read(path).unwrap(), original);
    eprintln!(
        "Pi native history: {pages} bounded pages; exact native entries/parents preserved; file unchanged"
    );
}
