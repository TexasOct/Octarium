//! Typed extension answers keep observed authority; Backend owns compatibility.

use std::num::NonZeroU64;

use octarium_api::{
    BackendError, Command, CommandResult, ErrorCode, commands::ExtensionAnswer,
    identity::ExtensionRequestVersion,
};
use octarium_domain::session::message::ExtensionRequest;

use super::{CommandFeedback, ExtensionMethod, Probe, SessionId, drain_all, open, resource_entity};
use crate::{controller::typed_client::tests::CommandBackend, host::SessionResourceHandle};

#[test]
fn typed_extension_answers_preserve_observed_authority_and_backend_refusals() {
    let backend = CommandBackend::new(16);
    let probe = Probe::with_backend(backend.clone(), backend.workspace.clone());
    let id = SessionId::new("typed-extension");
    open(&probe, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    let summary = resource_entity(&probe, &id).read(|r| r.summary().clone());
    backend.publish_session(summary, false, None);
    drain_all(&probe);
    let entity = resource_entity(&probe, &id);
    let cases = [
        (ExtensionMethod::Input, ExtensionAnswer::Text(String::new())),
        (
            ExtensionMethod::Editor,
            ExtensionAnswer::Text("  文\t\n\n".into()),
        ),
        (
            ExtensionMethod::Select,
            ExtensionAnswer::Text("not an option label".into()),
        ),
        (ExtensionMethod::Confirm, ExtensionAnswer::Confirm(true)),
        (ExtensionMethod::Confirm, ExtensionAnswer::Confirm(false)),
        (ExtensionMethod::Confirm, ExtensionAnswer::Cancel),
        // The UI forwards a typed but incompatible answer unchanged. Method
        // compatibility remains Backend authority, not a new UI validator.
        (
            ExtensionMethod::Confirm,
            ExtensionAnswer::Text("backend refuses".into()),
        ),
    ];
    for (index, (method, answer)) in cases.into_iter().enumerate() {
        let request_id = format!("dialog-{index}");
        let version = ExtensionRequestVersion::new(NonZeroU64::new(index as u64 + 1).unwrap());
        backend.mutate_session(&id, |snapshot| {
            snapshot.extension_request_version = Some(version);
            snapshot.conversation.pending_extension_request = Some(ExtensionRequest {
                id: request_id.clone(),
                method,
                title: None,
                message: None,
                options: vec!["only listed label".into()],
                placeholder: None,
                prefill: None,
                timeout_ms: None,
                raw: serde_json::json!({}),
            });
        });
        drain_all(&probe);
        probe
            .controller
            .borrow_mut()
            .respond_to_extension(&id, answer.clone())
            .unwrap();
        let original = backend.next();
        assert!(matches!(original.payload, Command::RespondToExtension {
            ref lease, ref request, version: actual_version, answer: ref actual_answer,
        } if lease == &backend.lease(&id.0, 41) && request == &request_id
            && actual_version == version && actual_answer == &answer));
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .respond_to_extension(&id, ExtensionAnswer::Cancel),
            Err(CommandFeedback::Busy)
        );
        assert!(backend.try_next().is_none());
        original
            .completion
            .complete(Err(BackendError::new(
                ErrorCode::InvalidInput,
                "controlled backend refusal",
            )))
            .unwrap();
        drain_all(&probe);
        entity.read(|resource| {
            assert_eq!(
                resource.typed_observation().unwrap().extension_version,
                Some(version)
            );
            assert_eq!(
                resource
                    .conversation()
                    .unwrap()
                    .pending_extension_request
                    .as_ref()
                    .unwrap()
                    .id,
                request_id
            );
        });
        assert!(
            backend.try_next().is_none(),
            "refusal must not replay an answer"
        );
    }
    let legacy = probe.owner.runtime.lock().unwrap();
    assert_eq!(legacy.start_calls, 0);
    assert!(legacy.commands.is_empty());
    assert!(legacy.extension_calls.is_empty());
}
