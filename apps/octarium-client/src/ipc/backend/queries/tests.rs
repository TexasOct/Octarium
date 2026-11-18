use std::{sync::mpsc, time::Duration};

use octarium_api::{BackendId, RequestPoll, SessionKey};
use octarium_domain::SessionId;

use super::*;

#[test]
fn bounded_history_page_roundtrips_through_the_remote_query_lane() {
    use octarium_api::SessionHistoryPage;

    use super::super::permissions::tests::{pair, reply, request, workspace};
    let workspace = workspace();
    let key = SessionKey {
        workspace: workspace.to_api().unwrap(),
        session: SessionId::new("paged"),
    };
    let page = SessionHistoryPage {
        session: key.clone(),
        service: ServiceId {
            backend: key.workspace.backend.clone(),
            epoch: 7,
        },
        incarnation: 9,
        view: "opaque-view".into(),
        entries: Vec::new(),
        next_older: Some("opaque-older".into()),
        source_bytes: 0,
        scanned_bytes: 0,
    };
    let server_page = page.clone();
    let expected_key = key.clone();
    let (client, server) = pair(move |mut lane, session| {
        let call = request(&mut lane, &session);
        assert_eq!(call.name.as_str(), OPERATION_QUERY);
        let decoded: WireQueryRequest = serde_json::from_value(call.arguments.clone()).unwrap();
        let query = Query::try_from(decoded.query).unwrap();
        assert!(
            matches!(query, Query::SessionHistoryPage { session, before: Some(token), anchor: None } if session == expected_key && token == "opaque-before")
        );
        let result = QueryResult::SessionHistoryPage(Arc::new(server_page));
        reply(
            &mut lane,
            &session,
            call,
            serde_json::to_value(WireQueryResult::try_from(&result).unwrap()).unwrap(),
        );
    });
    let result = execute_query(
        &client,
        &workspace,
        77,
        &Query::SessionHistoryPage {
            session: key.clone(),
            before: Some("opaque-before".into()),
            anchor: None,
        },
    )
    .unwrap();
    let QueryResult::SessionHistoryPage(actual) = result else {
        panic!("wrong query result")
    };
    assert_eq!(actual.session, key);
    assert_eq!(actual.service, page.service);
    assert_eq!(actual.incarnation, 9);
    assert_eq!(actual.view, page.view);
    assert_eq!(actual.next_older, page.next_older);
    server.join().unwrap();
    client.disconnect("test complete");
}

#[test]
fn session_snapshot_is_not_queued_behind_slow_discovery() {
    let backend = BackendId::parse("query-scheduling-test").unwrap();
    let workspace = WorkspaceKey {
        backend: backend.clone(),
        workspace: WorkspaceId::parse("workspace").unwrap(),
    };
    let service = ServiceId { backend, epoch: 1 };
    let (entered, observed) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let gate = Mutex::new(gate);
    let queries = Queries::start(
        RequestSequence::new(service),
        NonZeroUsize::new(2).unwrap(),
        move |sequence, query| {
            entered
                .send((sequence, matches!(query, Query::Session { .. })))
                .unwrap();
            if matches!(query, Query::DiscoverSessions { .. }) {
                gate.lock().unwrap().recv().unwrap();
            }
            Ok(QueryResult::Sessions(Vec::new()))
        },
    )
    .unwrap();
    let discovery = queries
        .submit(Query::DiscoverSessions {
            workspace: workspace.clone(),
        })
        .unwrap();
    let (discovery_sequence, _) = observed.recv_timeout(Duration::from_secs(1)).unwrap();
    let summary = queries
        .submit(Query::Session {
            session: SessionKey {
                workspace,
                session: SessionId::new("new-session"),
            },
        })
        .unwrap();
    let before_release = observed.recv_timeout(Duration::from_secs(1));
    // Always release/join the earlier request, even when the regression fails.
    release.send(()).unwrap();
    assert!(matches!(
        discovery.wait_timeout(Duration::from_secs(1)).unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(matches!(
        summary.wait_timeout(Duration::from_secs(1)).unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let (summary_sequence, is_session) =
        before_release.expect("session summary was blocked behind discovery");
    assert!(is_session);
    assert_ne!(
        summary_sequence, discovery_sequence,
        "both lanes must share correlation IDs"
    );
}
