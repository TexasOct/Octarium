use super::*;

#[test]
fn repeated_prompt_receipts_keep_the_original_remote_request_identity() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let mut fixture = open_fixture(directory.path(), "ws-request-identity");
    let backend = fixture.remote.backend();
    let independent = octarium_client::RemoteClient::connect(
        connect_unix(directory.path().join("daemon.sock")).expect("an independent connection"),
        &octarium_client::hello_for_socket(
            &directory.path().join("daemon.sock"),
            &identity().name,
            &identity().version,
        )
        .expect("an authenticated hello"),
    )
    .expect("an independent client")
    .0;
    independent
        .acquire_workspace(&octarium_wire::WireWorkspaceKey::from(fixture.remote.key()))
        .expect("an independent workspace lease");
    for _ in 0..3 {
        let text = "fixture-live";
        // Advance the daemon queue independently of this adapter's sequence.
        let _ = independent
            .call::<octarium_wire::WireQueryResult>(
                octarium_wire::OPERATION_QUERY,
                serde_json::to_value(octarium_wire::WireQueryRequest::new(
                    octarium_wire::WireWorkspaceKey::from(fixture.remote.key()),
                    octarium_wire::WireQuery::Session {
                        session: octarium_wire::WireSessionKey::from(&fixture.session),
                    },
                ))
                .expect("query encoding"),
            )
            .expect("an independently numbered query");
        let request = backend
            .command(ApiCommand::Prompt {
                session: fixture.session.clone(),
                text: text.into(),
                mode: PromptMode::Prompt,
            })
            .expect("prompt admission");
        let original = request.id().clone();
        let CommandResult::Delivered(receipt) = wait(request).expect("delivery") else {
            panic!("expected a delivery receipt");
        };
        assert_eq!(
            receipt.request, original,
            "command result disagrees with its original request"
        );
        let query = backend
            .query(Query::RequestOutcome {
                request: original.clone(),
            })
            .expect("retained outcome query");
        let query_id = query.id().clone();
        let QueryResult::RequestOutcome(octarium_api::requests::RetainedOutcome::Command(Ok(
            retained,
        ))) = wait(query).expect("retained delivery")
        else {
            panic!("expected the retained original delivery");
        };
        let CommandResult::Delivered(retained) = *retained else {
            panic!("expected retained Delivered");
        };
        assert_eq!(retained.request, original);
        assert_eq!(retained.lease, receipt.lease);
        let QueryResult::RequestOutcome(octarium_api::requests::RetainedOutcome::Query(Ok(nested))) =
            wait(
                backend
                    .query(Query::RequestOutcome { request: query_id })
                    .expect("nested retained query"),
            )
            .expect("nested retained outcome")
        else {
            panic!("expected a retained query");
        };
        let QueryResult::RequestOutcome(octarium_api::requests::RetainedOutcome::Command(Ok(
            command,
        ))) = *nested
        else {
            panic!("expected a nested retained command");
        };
        let CommandResult::Delivered(nested) = *command else {
            panic!("expected nested delivery");
        };
        assert_eq!(
            nested.request, original,
            "nested receipt keeps the client's identity"
        );
        wait_session(
            &backend,
            &mut fixture.subscription,
            &fixture.session,
            |conversation, _| {
                conversation.phase
                    == octarium_domain::session::conversation::ConversationPhase::Settled
                    && timeline_has_text(conversation, "fixture response")
            },
        );
    }
    fixture.daemon.kill().expect("stop the owned fixture");
    fixture.daemon.wait().expect("reap the owned fixture");
}
