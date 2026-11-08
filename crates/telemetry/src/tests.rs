use std::time::Duration;

use octarium_agent_protocol::{ObservationOrigin, observation::ObservationProducer};
use octarium_logging::{IdentityKind, LogContext, LoggingOptions};

#[test]
fn canonical_identity_keeps_scope_separation_and_old_observations_after_rebinding() {
    let root = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        LoggingOptions::new()
            .with_directory(root.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let service = octarium_api::ServiceId {
        backend: octarium_api::BackendId::parse("PRIVATE_backend").unwrap(),
        epoch: 1,
    };
    let workspace = octarium_api::WorkspaceKey {
        backend: service.backend.clone(),
        workspace: octarium_domain::workspace::WorkspaceId::parse("PRIVATE_workspace").unwrap(),
    };
    let session = "PRIVATE_session";
    let canonical = crate::service_context(&logger, &service, Some(&workspace), Some(session));
    let operation = logger
        .reference(IdentityKind::Operation, None, "PRIVATE_operation")
        .unwrap();
    let decorated = canonical
        .clone()
        .with_reference(IdentityKind::Operation, operation)
        .with_generation(42);
    assert_eq!(decorated.session_identity(), canonical);
    let producer = ObservationProducer::default().with_session_identity(&decorated);
    let old = producer.observe(ObservationOrigin::Stdout);
    let original = old.context(&logger, session, 7);
    let second = ObservationProducer::default().with_session_identity(&canonical);
    let first = serde_json::to_value(producer.context(&logger, session, 7)).unwrap();
    let second = serde_json::to_value(second.context(&logger, session, 7)).unwrap();
    assert_eq!(first["session_ref"], second["session_ref"]);
    assert_ne!(first["runtime_owner_ref"], second["runtime_owner_ref"]);
    assert!(first.get("operation_id").is_none());
    for replacement in [
        crate::service_context(
            &logger,
            &octarium_api::ServiceId {
                epoch: 2,
                ..service.clone()
            },
            Some(&workspace),
            Some(session),
        ),
        crate::service_context(
            &logger,
            &service,
            Some(&octarium_api::WorkspaceKey {
                workspace: octarium_domain::workspace::WorkspaceId::parse(
                    "PRIVATE_other_workspace",
                )
                .unwrap(),
                ..workspace.clone()
            }),
            Some(session),
        ),
        crate::service_context(
            &logger,
            &service,
            Some(&workspace),
            Some("PRIVATE_other_session"),
        ),
    ] {
        assert_ne!(canonical.session_ref(), replacement.session_ref());
        let replacement = producer
            .clone()
            .with_session_identity(&replacement)
            .observe(ObservationOrigin::Stdout);
        let current = serde_json::to_value(replacement.context(&logger, session, 8)).unwrap();
        let original_json = serde_json::to_value(&original).unwrap();
        assert_ne!(current["session_ref"], original_json["session_ref"]);
        assert_eq!(
            current["runtime_owner_ref"],
            original_json["runtime_owner_ref"]
        );
        assert!(
            current["observation"]["event_seq"].as_u64().unwrap()
                > original_json["observation"]["event_seq"].as_u64().unwrap()
        );
        assert_eq!(
            old.context(&logger, "PRIVATE_replacement_argument", 7),
            original
        );
    }
    let unbound = ObservationProducer::default().with_session_identity(&LogContext::new());
    assert!(unbound.context(&logger, session, 7).session_ref().is_some());
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
}
