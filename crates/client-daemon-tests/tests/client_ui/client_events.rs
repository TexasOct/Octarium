use std::time::{Duration, Instant};

use octarium_store::persistence::*;
use octarium_ui_app::client::{ClientPreferencesWriter, ClientWriteEvent, ClientWriteEvents};

use super::fixture::ClientFixture;

#[test]
fn actual_async_client_success_and_failure_drain_once_with_original_revision_and_error() {
    for fail in [false, true] {
        let fixture = ClientFixture::new(&UiStateV3::default());
        let mut resources = fixture.resources(1);
        assert!(resources.writer.drain_client_events().is_empty());
        let store = fixture.client_store();
        if fail {
            let path = store.client_state_path();
            std::fs::remove_file(&path).unwrap();
            std::fs::create_dir(&path).unwrap();
        }
        let revision = resources.writer.schedule_fonts(Default::default()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let events = loop {
            let events = resources.writer.drain_client_events();
            if !events.is_empty() {
                break events;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(events.len(), 1);
        if fail {
            let ClientWriteEvent::Failed {
                revision: actual,
                error,
            } = &events[0]
            else {
                panic!("actual broken store reported success");
            };
            assert_eq!(*actual, revision);
            assert!(!error.is_empty());
            // Flush returns the same real store error, rather than adapter text.
            assert_eq!(
                resources
                    .writer
                    .activated
                    .as_ref()
                    .unwrap()
                    .flush(Duration::from_secs(2))
                    .unwrap_err(),
                *error
            );
        } else {
            assert_eq!(events, vec![ClientWriteEvent::Persisted { revision }]);
            assert_eq!(store.load_fonts().unwrap(), Default::default());
        }
        // A failed flush may emit a new failure; drain that separately before
        // checking that an unchanged queue never replays a delivered event.
        for event in resources.writer.drain_client_events() {
            assert!(fail);
            assert_eq!(event, events[0]);
        }
        assert!(resources.writer.drain_client_events().is_empty());
    }
}
