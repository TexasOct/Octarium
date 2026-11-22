use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};
use serde_json::json;

use super::*;

/// A parent session snapshot with a live runtime and opening, under a service
/// with a nonzero epoch, so an inspection scope can be captured.
fn fixture() -> (ServiceId, SessionSnapshot) {
    let service = ServiceId {
        backend: BackendId::parse("inspection-test").unwrap(),
        epoch: 3,
    };
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: service.backend.clone(),
            workspace: WorkspaceId::new(),
        },
        session: SessionId::new("parent"),
    };
    (
        service,
        crate::controller::drafts::composer::test_snapshot(&key),
    )
}

#[test]
fn inherited_baseline_is_not_received_current_and_retired_reply_cannot_rebuild_reading() {
    let (service, mut snapshot) = fixture();
    let observed = &mut snapshot.conversation.subagent_observation;
    observed.connected = true;
    observed.snapshot = Some(serde_json::from_value(json!({
        "kind":"octarium.subagents.snapshot","version":1,"ownerSessionUuid":"owner","epoch":"epoch","revision":1,
        "coverage":{"complete":true,"modes":[],"limitations":[]},
        "roots":[{"identity":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node"},
            "kind":"agent","label":"child","state":"running","children":[]}],
        "activeExecutions":1,"omitted":{"roots":0,"nodes":0,"history":0}
    })).unwrap());
    let reply = serde_json::from_value(json!({
        "kind":"octarium.subagents.inspect-reply","version":1,"requestId":"request","revision":1,
        "target":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node","epoch":"epoch"},
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
        "stream":{"attempt":"attempt","sequence":1,"sessionId":"child","messages":[]}
    })).unwrap();
    let inspection = Arc::new(ObservationInspection {
        reply,
        history: None,
        source: "original source".into(),
    });
    let scope = InspectionScope::capture(3, &service, &snapshot).unwrap();
    let request = ObservationInspectRequest {
        request_id: inspection.reply.request_id.clone(),
        target: inspection.reply.target.clone(),
        limit: 200,
    };
    let mut reader = Reader::default();
    reader.adopt(&inspection);
    reader.mark_refreshing();
    let mut owner = Inspections::default();
    owner.originals.push(Original {
        scope,
        generation: 1,
        request,
        handle: None,
        terminal: true,
        blocked: false,
        adoptable: true,
        status: "awaiting current".into(),
        adopted: Some(inspection.clone()),
        evidence: None,
        reader,
        received_current: false,
        reading_retired: false,
        observed_revision: None,
        observe_until: Instant::now() + Duration::from_secs(30),
    });
    let mut snapshots = HashMap::from([(snapshot.key.clone(), Arc::new(snapshot.clone()))]);
    owner.reconcile(3, Some(&service), &snapshots, &snapshots);
    assert!(
        !owner.originals[0].received_current,
        "baseline is not this request's reply"
    );
    assert!(owner.originals[0].reader.reading().unwrap().last_good);
    snapshot.revision += 1;
    snapshot
        .conversation
        .subagent_observation
        .inspections
        .push_back(inspection.as_ref().clone());
    snapshots.insert(snapshot.key.clone(), Arc::new(snapshot.clone()));
    // Even a matching reply on the aggregate cannot settle an inspection.
    assert!(!owner.reconcile(3, Some(&service), &snapshots, &HashMap::new()));
    assert!(!owner.originals[0].received_current);
    let mut wrong_lease = snapshot.clone();
    wrong_lease.generation = Some(999);
    let stale = HashMap::from([(snapshot.key.clone(), Arc::new(wrong_lease))]);
    assert!(!owner.reconcile(3, Some(&service), &snapshots, &stale));
    assert!(!owner.originals[0].received_current);
    assert!(owner.reconcile(3, Some(&service), &snapshots, &snapshots));
    assert!(owner.originals[0].received_current);
    assert!(!owner.originals[0].reader.reading().unwrap().last_good);
    owner.originals[0].reading_retired = true;
    owner.originals[0].reader = Reader::default();
    owner.originals[0].received_current = false;
    snapshot.revision += 1;
    snapshots.insert(snapshot.key.clone(), Arc::new(snapshot));
    owner.reconcile(3, Some(&service), &snapshots, &snapshots);
    assert!(owner.originals[0].reader.reading().is_none());
    assert!(!owner.originals[0].received_current);
}

#[test]
fn locale_before_first_submit_is_inherited_by_new_and_refresh_readers() {
    use crate::controller::workspace::client::tests::CommandBackend;
    let backend = CommandBackend::new(4);
    let handle: BackendHandle = backend.clone();
    let mut snapshot =
        crate::controller::drafts::composer::test_snapshot(&backend.session("parent"));
    let observation = &mut snapshot.conversation.subagent_observation;
    observation.connected = true;
    observation.snapshot = Some(serde_json::from_value(json!({
        "kind":"octarium.subagents.snapshot","version":1,"ownerSessionUuid":"owner","epoch":"epoch","revision":1,
        "coverage":{"complete":true,"modes":[],"limitations":[]},
        "roots":[{"identity":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node"},
            "kind":"agent","label":"child","state":"running","children":[]}],
        "activeExecutions":1,"omitted":{"roots":0,"nodes":0,"history":0}
    })).unwrap());
    let target = serde_json::from_value(json!({
        "ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node","epoch":"epoch"
    })).unwrap();
    let scope = InspectionScope::capture(3, &backend.service, &snapshot).unwrap();
    let mut owner = Inspections::default();
    owner.set_locale(SupportedLocale::ZhCn);
    owner
        .submit(
            &handle,
            3,
            &snapshot,
            InspectionIntent {
                scope: scope.clone(),
                target,
                generation: 0,
            },
        )
        .unwrap();
    assert!(
        !owner.originals[0].reader.set_locale(SupportedLocale::ZhCn),
        "a reader born after locale application must already be localized"
    );
    let request = owner.originals[0].request.clone();
    let admitted = backend.try_next().unwrap();
    admitted
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease: scope.lease.clone(),
            request: request.clone(),
        }))
        .unwrap();
    assert!(owner.tick());
    let reply = serde_json::from_value(json!({
        "kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"revision":1,
        "target":request.target,
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
        "stream":{"attempt":"attempt","sequence":1,"sessionId":"child","messages":[]}
    })).unwrap();
    snapshot
        .conversation
        .subagent_observation
        .inspections
        .push_back(ObservationInspection {
            reply,
            history: None,
            source: "correlated fixture".into(),
        });
    let snapshots = HashMap::from([(snapshot.key.clone(), Arc::new(snapshot.clone()))]);
    owner.reconcile(3, Some(&backend.service), &snapshots, &snapshots);
    assert!(owner.originals[0].received_current);
    let before = owner.originals[0].reader.reading().unwrap();
    owner
        .submit(
            &handle,
            3,
            &snapshot,
            InspectionIntent {
                scope,
                target: request.target,
                generation: owner.generation,
            },
        )
        .unwrap();
    assert!(owner.originals[0].reading_retired);
    assert!(owner.originals[0].reader.reading().is_none());
    assert!(!owner.originals[0].reader.set_locale(SupportedLocale::ZhCn));
    assert!(!owner.originals[1].reader.set_locale(SupportedLocale::ZhCn));
    let carried = owner.originals[1].reader.reading().unwrap();
    assert!(carried.last_good);
    assert!(Arc::ptr_eq(&before.rows, &carried.rows));
}

#[test]
fn withdrawal_revokes_adoption_but_keeps_unsettled_originals() {
    let (service, snapshot) = fixture();
    let scope = InspectionScope::capture(3, &service, &snapshot).unwrap();
    let mut owner = Inspections::default();
    owner.originals.push(Original {
        scope: scope.clone(),
        generation: 1,
        request: ObservationInspectRequest {
            request_id: "request".into(),
            target: serde_json::from_value(json!({
                "ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run",
                "nodeId":"node","epoch":"epoch"
            }))
            .unwrap(),
            limit: 200,
        },
        handle: None,
        terminal: false,
        blocked: false,
        adoptable: true,
        status: "awaiting".into(),
        adopted: None,
        evidence: None,
        reader: Reader::default(),
        received_current: false,
        reading_retired: false,
        observed_revision: None,
        observe_until: Instant::now() + Duration::from_secs(30),
    });
    owner.errors.insert(
        snapshot.key.clone(),
        (
            InspectionIntent {
                scope,
                target: owner.originals[0].request.target.clone(),
                generation: 1,
            },
            "refused".into(),
        ),
    );
    owner.withdraw();
    assert!(owner.errors.is_empty());
    assert!(!owner.originals[0].adoptable);
    // The original is still not terminal: withdrawal is not settlement.
    assert!(!owner.is_settled());
    assert_eq!(owner.originals.len(), 1);
}
