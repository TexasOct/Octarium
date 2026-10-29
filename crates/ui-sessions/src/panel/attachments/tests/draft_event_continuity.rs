use gpui_kit::TestAppContext;
use serde_json::json;

use super::{A, B, held_import, loaded};
use crate::{
    domain::{RuntimeState, SessionId},
    panel::{
        DraftSlot,
        tests::{activate, focus_composer, paint, setup_source},
    },
    pi::{
        protocol::decode_record,
        runtime::{RuntimeEvent, RuntimeEventKind},
    },
    sessions::RoutedEvent,
};

#[gpui_kit::test]
fn background_message_interleaving_keeps_pending_image_job_and_exact_payload_owner(
    cx: &mut TestAppContext,
) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    presentation_source.resource.attach_runtime(1).unwrap();
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Idle);
    presentation_source.publish(&resource, cx);
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "caption \n\t".into();
        r.drafts_mut().prompt_images = vec![loaded(B).payload];
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    let (id, release) = held_import(&panel, DraftSlot::Prompt, cx);
    for kind in ["message_start", "message_end"] {
        assert_eq!(presentation_source.resource.route_runtime_event((RuntimeEvent {
            observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
session_id: SessionId::new("session-probe"), generation: 1,
            kind: RuntimeEventKind::Record(decode_record(json!({
                "type":kind,"message":{"role":"custom","customType":"subagent","content":"done"}
            }))),
        }).into()), RoutedEvent::Applied);
        presentation_source.publish(&resource, cx);
        cx.run_until_parked();
        paint(&panel, cx);
        panel.read_with(cx, |p, _| {
            assert_eq!(p.composer_state.draft_binding.slot(), DraftSlot::Prompt);
            assert!(p.attachments_loading());
            let job = p
                .composer_state
                .attachments
                .jobs
                .iter()
                .find(|job| job.id == id)
                .unwrap();
            assert_eq!(job.slot, DraftSlot::Prompt);
            assert!(job.retained.is_none());
        });
    }
    release(loaded(A));
    cx.run_until_parked();
    paint(&panel, cx);
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "caption \n\t");
        assert_eq!(
            r.drafts().prompt_images,
            vec![loaded(B).payload, loaded(A).payload]
        );
        assert!(r.drafts().steer_images.is_empty());
        assert!(r.drafts().follow_up_images.is_empty());
    });
    assert!(!panel.read_with(cx, |p, _| p.attachments_loading()));
}
