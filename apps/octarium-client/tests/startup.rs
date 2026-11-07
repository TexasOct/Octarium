use octarium_client::startup::LocalStartup;
use octarium_host::{AppServices, StartupConfig};
use octarium_ui_app::ports::StartupPort;
#[test]
fn unselected_startup_activates_without_process_directory_scope() {
    let dir = tempfile::tempdir().unwrap();
    let result = LocalStartup(AppServices::from_config(
        StartupConfig {
            metadata_path: dir.path().join("ui-metadata.json"),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    ))
    .resolve(42);
    assert_eq!(result.request_id, 42);
    assert!(result.owner.is_some());
    assert!(result.selected.is_none());
    assert!(result.backend_error.is_none());
    assert!(result.writer.activated.is_some());
}
#[test]
fn activation_failure_keeps_legacy_resources_and_error() {
    use octarium_ui_app::client::{ClientPreferencesWriter, ClientWriteEvents};
    let dir = tempfile::tempdir().unwrap();
    let blocked = dir.path().join("blocked");
    std::fs::write(&blocked, "not a directory").unwrap();
    let mut result = LocalStartup(AppServices::from_config(
        StartupConfig {
            metadata_path: blocked.join("ui-metadata.json"),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    ))
    .resolve(43);
    assert_eq!(result.request_id, 43);
    assert!(result.owner.is_none());
    assert!(result.selected.is_none());
    assert!(result.backend_error.is_some());
    assert!(result.writer.activated.is_none());
    assert!(result.writer.drain_client_events().is_empty());
    assert!(result.writer.drain_client_events().is_empty());
    assert_eq!(result.drafts.root(), blocked.join("drafts-v1"));
    let defaults = octarium_store::persistence::UiStateV3::default();
    assert!(
        result
            .writer
            .schedule_preferences(octarium_ui_app::client::Preferences {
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
            .schedule_syntax_theme(octarium_domain::settings::syntax::SyntaxThemePatch::Light(
                None
            ))
            .is_err()
    );
    assert!(
        result
            .writer
            .schedule_navigation(octarium_ui_app::client::Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: None
            })
            .is_err()
    );
}

#[test]
fn original_coordinator_shutdown_refuses_new_admission() {
    use octarium_ui_app::{client::ClientPreferencesWriter, ports::StartupPort};
    let dir = tempfile::tempdir().unwrap();
    let mut result = LocalStartup(AppServices::from_config(
        StartupConfig {
            metadata_path: dir.path().join("metadata.json"),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    ))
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
            .schedule_navigation(octarium_ui_app::client::Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: None
            })
            .is_err()
    );
}

#[test]
fn logging_startup_and_activation_share_original_operation_and_typed_failure() {
    use std::time::Duration;

    use octarium_logging::{IdentityKind, LogContext, LogScope, LoggingOptions};
    for fail in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let logs = tempfile::tempdir().unwrap();
        let guard = octarium_logging::start(
            LoggingOptions::new()
                .with_directory(logs.path())
                .unwrap()
                .with_filter("octarium=debug")
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        let context = LogContext::new().with_reference(
            IdentityKind::Operation,
            logger
                .reference(IdentityKind::Operation, None, "PRIVATE_STARTUP_SENTINEL")
                .unwrap(),
        );
        let metadata = if fail {
            let blocked = dir.path().join("PRIVATE_PATH_SENTINEL");
            std::fs::write(&blocked, "blocked").unwrap();
            blocked.join("ui.json")
        } else {
            dir.path().join("ui.json")
        };
        let mut services = AppServices::from_config(
            StartupConfig {
                metadata_path: metadata,
                session_root_override: None,
            },
            octarium_host::RuntimeDependencies::from_registration(
                octarium_pi::test_support::registration(),
            )
            .unwrap(),
        );
        services.runtime_dependencies = services.runtime_dependencies.with_logger(logger.clone());
        let result = LogScope::new(logger.clone(), context.clone())
            .run(|| LocalStartup(services).resolve(9));
        assert_eq!(result.owner.is_none(), fail);
        drop(result);
        assert_eq!(logger.health().invalid_fields(), 0);
        assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
        let expected = serde_json::to_value(context).unwrap();
        let mut records = Vec::new();
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "log" || e == "jsonl") {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(!text.contains("PRIVATE_"));
                if path.extension().unwrap() == "jsonl" {
                    records.extend(
                        text.lines()
                            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                    );
                }
            }
        }
        let resolved = records
            .iter()
            .find(|r| r["event"] == "app.startup.resolved")
            .unwrap();
        assert_eq!(resolved["context"], expected);
        let activation = records
            .iter()
            .find(|r| {
                r["event"]
                    == if fail {
                        "persistence.activation.failed"
                    } else {
                        "persistence.activation.completed"
                    }
            })
            .unwrap();
        assert_eq!(activation["context"], expected);
        if fail {
            assert_ne!(activation["fields"]["reason"], "unknown");
        } else {
            assert_eq!(activation["fields"]["mode"], "migrated");
        }
    }
}
