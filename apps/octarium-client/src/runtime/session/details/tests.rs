use octarium_domain::{SessionId, workspace::WorkspaceId};

use super::*;

#[test]
fn viewport_measurements_cannot_cross_a_hide_and_reveal_with_inspector_open() {
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: BackendId::parse("detail-visibility").unwrap(),
            workspace: WorkspaceId::parse("workspace").unwrap(),
        },
        session: SessionId::new("session"),
    };
    let service = ServiceId {
        backend: key.workspace.backend.clone(),
        epoch: 1,
    };
    let start = Instant::now();
    let after = |millis| start + Duration::from_millis(millis);
    let visible = |previous, request, at| {
        Demand::replace(
            previous,
            request,
            service.clone(),
            HashSet::from([key.clone()]),
            Some(key.clone()),
            after(at),
        )
    };
    let first = visible(None, 1, 0);
    let same = visible(Some(&first), 1, 20);
    assert!(same.viewport_visible(1, Some(&service), &key, after(10)));
    let hidden = Demand::replace(
        Some(&same),
        1,
        service.clone(),
        HashSet::new(),
        Some(key.clone()),
        after(30),
    );
    assert!(!hidden.viewport_visible(1, Some(&service), &key, after(10)));
    let revealed = visible(Some(&hidden), 1, 40);
    assert!(!revealed.viewport_visible(1, Some(&service), &key, after(10)));
    assert!(revealed.viewport_visible(1, Some(&service), &key, after(41)));
    let next_request = visible(Some(&revealed), 2, 50);
    assert!(!next_request.viewport_visible(2, Some(&service), &key, after(41)));
    assert!(next_request.viewport_visible(2, Some(&service), &key, after(51)));
}
