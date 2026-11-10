use super::*;

#[derive(Default)]
struct Consumer {
    syncs: usize,
    draft: String,
}

#[gpui_kit::test]
fn weak_observation_tracks_actual_resource_owner_lifetime(cx: &mut gpui_kit::TestAppContext) {
    let owner =
        cx.new(|_| SessionResource::new(crate::test_support::pi::session_summary("weak-observed")));
    let observation = SessionObservation(owner.clone());
    let original = observation.entity_id();
    let weak = observation.downgrade();
    drop(observation);
    cx.run_until_parked();
    let retained = weak
        .upgrade()
        .expect("actual resource owner still retains entity");
    assert_eq!(retained.entity_id(), original);
    retained.read_with(cx, |resource, _| {
        assert_eq!(resource.summary().id, SessionId::new("weak-observed"));
        assert!(matches!(
            resource.close_phase(),
            super::super::super::resource::ClosePhase::Open
        ));
    });
    drop(retained);
    drop(owner);
    cx.run_until_parked();
    assert!(
        weak.upgrade().is_none(),
        "last actual strong entity released after GPUI settlement"
    );
}

#[gpui_kit::test]
fn retained_observation_notifications_sync_only_live_consumer_subscription(
    cx: &mut gpui_kit::TestAppContext,
) {
    let resource =
        cx.new(|_| SessionResource::new(crate::test_support::pi::session_summary("observed")));
    let observation = SessionObservation(resource.clone());
    let original = observation.entity_id();
    let consumer = cx.new(|_| Consumer::default());
    let read = observation.clone();
    let subscription = consumer.update(cx, |_, cx| {
        observation.observe(cx, move |consumer: &mut Consumer, cx| {
            consumer.syncs += 1;
            consumer.draft = read.read_with(cx, |resource, _| resource.drafts().prompt.clone());
            cx.notify();
        })
    });
    cx.run_until_parked();
    resource.update(cx, |resource, cx| {
        resource.drafts_mut().prompt = "original notify".into();
        cx.notify();
    });
    cx.run_until_parked();
    consumer.read_with(cx, |consumer, _| {
        assert_eq!(consumer.syncs, 1);
        assert_eq!(consumer.draft, "original notify");
    });
    drop(subscription);
    resource.update(cx, |resource, cx| {
        resource.drafts_mut().prompt = "after disposal".into();
        cx.notify();
    });
    cx.run_until_parked();
    consumer.read_with(cx, |consumer, _| {
        assert_eq!(consumer.syncs, 1);
        assert_eq!(consumer.draft, "original notify");
    });
    assert_eq!(observation.entity_id(), original);
    assert_eq!(resource.entity_id(), original);
    assert_eq!(
        observation.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "after disposal"
    );
}
