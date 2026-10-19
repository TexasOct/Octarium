use minipi_app_ui::ports::StartupPort;
use minipi_backend::app::{AppServices, StartupConfig};
use minipi_desktop::startup::LocalStartup;
#[test]
fn unselected_startup_activates_without_process_directory_scope() {
    let dir = tempfile::tempdir().unwrap();
    let result = LocalStartup(AppServices::from_config(StartupConfig {
        metadata_path: dir.path().join("ui-metadata.json"),
        session_root_override: None,
    }))
    .resolve(42);
    assert_eq!(result.request_id, 42);
    assert!(result.owner.is_some());
    assert!(result.selected.is_none());
    assert!(result.backend_error.is_none());
    assert!(result.writer.activated.is_some());
}
#[test]
fn activation_failure_keeps_legacy_resources_and_error() {
    use minipi_app_ui::client::ClientPreferencesWriter;
    use minipi_app_ui::client::ClientWriteEvents;
    let dir = tempfile::tempdir().unwrap();
    let blocked = dir.path().join("blocked");
    std::fs::write(&blocked, "not a directory").unwrap();
    let mut result = LocalStartup(AppServices::from_config(StartupConfig {
        metadata_path: blocked.join("ui-metadata.json"),
        session_root_override: None,
    }))
    .resolve(43);
    assert_eq!(result.request_id, 43);
    assert!(result.owner.is_none());
    assert!(result.selected.is_none());
    assert!(result.backend_error.is_some());
    assert!(result.writer.activated.is_none());
    assert!(result.writer.drain_client_events().is_empty());
    assert!(result.writer.drain_client_events().is_empty());
    assert_eq!(result.drafts.root(), blocked.join("drafts-v1"));
    let defaults = minipi_backend::persistence::UiStateV3::default();
    assert!(
        result
            .writer
            .schedule_preferences(minipi_app_ui::client::Preferences {
                appearance: defaults.appearance,
                theme_preset: defaults.theme_preset,
                locale_override: None
            })
            .is_err()
    );
    assert!(result.writer.schedule_fonts(Default::default()).is_err());
    assert!(
        result
            .writer
            .schedule_syntax_theme(minipi_domain::settings::syntax::SyntaxThemePatch::Light(
                None
            ))
            .is_err()
    );
    assert!(
        result
            .writer
            .schedule_navigation(minipi_app_ui::client::Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: None
            })
            .is_err()
    );
}

#[test]
fn original_coordinator_shutdown_refuses_new_admission() {
    use minipi_app_ui::{client::ClientPreferencesWriter, ports::StartupPort};
    let dir = tempfile::tempdir().unwrap();
    let mut result = LocalStartup(AppServices::from_config(StartupConfig {
        metadata_path: dir.path().join("metadata.json"),
        session_root_override: None,
    }))
    .resolve(44);
    result
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(std::time::Duration::from_secs(2))
        .unwrap();
    assert!(result.writer.schedule_fonts(Default::default()).is_err());
    assert!(
        result
            .writer
            .schedule_navigation(minipi_app_ui::client::Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: None
            })
            .is_err()
    );
}
