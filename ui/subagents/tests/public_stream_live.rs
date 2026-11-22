//! Public adapter keeps committed calls and live results in one retained reader.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window,
    component::{Root, StyledExt as _},
    div,
    test::TestWindowExt as _,
};
use octarium_domain::{
    session::subagents::observation::ObservationInspection, settings::locale::SupportedLocale,
};
use serde_json::json;

struct StreamFixture {
    inspection: ObservationInspection,
}
impl Render for StreamFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .v_flex()
            .child(octarium_ui_subagents::render_subagent_stream(
                "public-live",
                &self.inspection,
                SupportedLocale::EnUs,
                cx,
            ))
    }
}
fn draw(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}
fn data(text: &str, sequence: u64) -> ObservationInspection {
    let history = json!({
        "version":1,"sessionId":"child","leafId":"call-record",
        "entries":[{"type":"message","id":"call-record","parentId":null,
            "message":{"role":"assistant","content":[{"type":"toolCall","id":"call","name":"bash","arguments":{"command":"printf partial"}}]}}],
        "truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0},"error":null
    });
    let raw = json!({
        "kind":"octarium.subagents.inspect-reply","version":1,"requestId":"public-request",
        "target":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"one","nodeId":"child:0","epoch":"epoch"},
        "revision":sequence,"messages":[],"history":history,
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "stream":{"attempt":"attempt","sequence":sequence,"sessionId":"child","messages":[{
            "key":"display-only","role":"toolResult","kind":"toolResult","toolCallId":"call","name":"bash",
            "text":text,"content":[{"type":"text","text":text}],"phase":"streaming"
        }]}
    });
    ObservationInspection {
        history: Some(octarium_pi::history::entry::decode_history_batch(history)),
        source: raw.to_string(),
        reply: normalized_reply(raw),
    }
}

#[gpui_kit::test]
fn public_stream_updates_running_output_after_call_commits(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
    let capture = Rc::new(RefCell::new(None));
    let retained = capture.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|_| StreamFixture {
            inspection: data("first partial", 1),
        });
        *retained.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = capture.borrow_mut().take().unwrap();
    let running = octarium_i18n::I18n::new(SupportedLocale::EnUs).tr(
        octarium_i18n::message::MessageId::SessionActivityRunning,
        &[],
    );
    draw(cx);
    let group_header = "session-display-9223372036854775810-header";
    cx.update(|window, cx| window.click(group_header, cx));
    draw(cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-detail-state").label(),
            Some(running.as_str())
        );
    });
    cx.update(|window, cx| window.click("session-display-2-header", cx));
    draw(cx);
    for (sequence, text) in [(1, "first partial"), (2, "second partial")] {
        if sequence > 1 {
            view.update(cx, |view, cx| {
                view.inspection = data(text, sequence);
                cx.notify();
            });
            draw(cx);
        }
        cx.update(|window, cx| {
            assert_eq!(
                window.find("session-detail-state").label(),
                Some(running.as_str())
            );
            let payload = window.find("session-display-2-payload-1-0");
            assert!(payload.visible());
            assert_eq!(payload.label(), Some(text));
            window.click("session-display-2-payload-1-0-copy-control", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(text.into())
            );
        });
    }
}

fn normalized_reply(
    raw: serde_json::Value,
) -> octarium_domain::session::subagents::observation::ObservationInspectReply {
    let mut reply = serde_json::from_value(raw).unwrap();
    octarium_pi::agent::child::normalize_observation_reply(&mut reply);
    reply
}
