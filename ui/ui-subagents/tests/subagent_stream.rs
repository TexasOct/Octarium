//! Public read-only rendering: real Markdown selection, tool attribution and refresh.
use gpui_kit::{
    App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window,
    component::{Root, StyledExt as _},
    div, px,
    test::TestWindowExt as _,
};
use octarium_domain::{
    session::subagents::observation::ObservationInspection, settings::locale::SupportedLocale,
};
use octarium_ui_subagents::render_subagent_stream;
use serde_json::json;

struct StreamFixture {
    inspection: ObservationInspection,
}
impl Render for StreamFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .v_flex()
            .p(px(16.))
            .child(render_subagent_stream(
                "child-one",
                &self.inspection,
                SupportedLocale::EnUs,
                cx,
            ))
    }
}
fn inspection(messages: serde_json::Value) -> ObservationInspection {
    let raw = json!({
        "kind":"octarium.subagents.inspect-reply", "version":1, "requestId":"request-one",
        "target":{"ownerSessionUuid":"owner", "providerId":"pi-subagents", "runId":"one", "nodeId":"child:0", "epoch":"epoch"},
        "revision":1, "producer":"capture", "messages":messages,
        "fields":{"task":"available", "transcript":"available", "output":"available"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}
    });
    ObservationInspection {
        history: None,
        reply: normalized_reply(raw.clone()),
        source: raw.to_string(),
    }
}
fn plugin_inspection(messages: serde_json::Value) -> ObservationInspection {
    let raw = json!({
        "kind":"octarium.subagents.inspect-reply", "version":1, "requestId":"request-one",
        "target":{"ownerSessionUuid":"owner", "providerId":"pi-subagents", "runId":"one", "nodeId":"child:0", "epoch":"epoch"},
        "revision":1, "producer":"plugin", "messages":messages,
        "fields":{"task":"available", "transcript":"available", "output":"available"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}
    });
    ObservationInspection {
        history: None,
        reply: normalized_reply(raw.clone()),
        source: raw.to_string(),
    }
}
fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
}
fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}
fn copied(cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx: &mut App| cx.read_from_clipboard().unwrap().text().unwrap())
}
fn copy_markdown(id: &str, cx: &mut VisualTestContext) -> String {
    let position = cx.update(|window, _| {
        let bounds = window.find(id.to_owned()).bounds();
        gpui_kit::point(bounds.left() + px(6.), bounds.top() + px(8.))
    });
    cx.simulate_click(position, gpui_kit::Modifiers::default());
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    copied(cx)
}

#[gpui_kit::test]
fn child_messages_render_directly_and_markdown_copy_preserves_exact_source(
    cx: &mut TestAppContext,
) {
    init(cx);
    let expected = "**Answer 中文**\n\n- exact item\n";
    let data = inspection(json!([
        {"role":"user", "kind":"text", "text":"task"},
        {"role":"assistant", "kind":"text", "text":expected},
        {"role":"assistant", "kind":"toolCall", "name":"read", "text":" {\"path\":\"file.rs\"} "},
        {"role":"tool", "kind":"toolResult", "name":"read", "isError":true, "text":" exact error\n  "}
    ]));
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let stream = cx.new(|_| StreamFixture { inspection: data });
        Root::new(stream, window, cx)
    });
    draw(cx);
    cx.update(|window, _| {
        assert!(window.find("child-canonical-conversation").visible());
        assert!(window.find("session-user-bubble").visible());
        assert!(window.try_find("subagents-transcript").is_none());
        assert!(window.try_find("subagents-raw").is_none());
    });
    let position = cx.update(|window, _| {
        let bounds = window
            .within("session-message-surface")
            .find("session-message-prose")
            .bounds();
        gpui_kit::point(bounds.left() + px(6.), bounds.top() + px(8.))
    });
    cx.simulate_click(position, Default::default());
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(copied(cx), expected);
}

#[gpui_kit::test]
fn history_fallback_is_readable_without_fabricated_messages_and_refresh_keeps_current_source(
    cx: &mut TestAppContext,
) {
    init(cx);
    let mut data = inspection(json!([]));
    data.reply.task = Some("original task".into());
    data.reply.final_output = Some("saved **output**\n".into());
    let capture = std::rc::Rc::new(std::cell::RefCell::new(None));
    let saved = capture.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let stream = cx.new(|_| StreamFixture { inspection: data });
        *saved.borrow_mut() = Some(stream.clone());
        Root::new(stream, window, cx)
    });
    draw(cx);
    cx.update(|window, _| assert!(window.try_find("child-one-message-0").is_none()));
    assert_eq!(
        copy_markdown("child-one-subagents-output", cx),
        "saved **output**\n"
    );
    let stream = capture.borrow_mut().take().unwrap();
    stream.update(cx, |stream, cx| {
        stream.inspection = inspection(json!([
            {"role":"assistant", "kind":"text", "text":"refreshed *answer*\n"}
        ]));
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        copy_markdown("session-message-prose", cx),
        "refreshed *answer*\n"
    );
}

#[gpui_kit::test]
fn bounded_child_real_user_message_uses_session_geometry_at_narrow_zoom(cx: &mut TestAppContext) {
    init(cx);
    let task = "Task 中文原始派工，不应冒充任务标题。\n".repeat(90);
    let data = inspection(json!([
        {"role":"user", "kind":"text", "text":task},
        {"role":"assistant", "kind":"text", "text":"真实助手结论"},
        {"role":"assistant", "kind":"toolCall", "name":"read", "text":"{\"path\":\"x\"}"},
        {"role":"toolResult", "kind":"toolResult", "name":"read", "text":"大工具输出".repeat(2000)}
    ]));
    let (_, cx) = cx.add_window_view(move |window, cx| {
        Root::new(cx.new(|_| StreamFixture { inspection: data }), window, cx)
    });
    for rem in [16., 20.] {
        cx.update(|_, cx| {
            gpui_kit::component::Theme::update(cx, |theme| theme.font_size = px(rem))
        });
        cx.simulate_resize(gpui_kit::size(px(180.), px(700.)));
        draw(cx);
        cx.update(|window, _| {
            assert!(window.try_find("session-user-bubble").is_some());
            assert!(window.try_find("child-task-disclosure").is_none());
            let column = window.find("session-reading-column-0").bounds();
            assert!(column.left() >= px(0.) && column.right() <= px(180.));
        });
    }
}

#[gpui_kit::test]
fn public_stream_recovers_loss_without_hiding_execution_or_history_errors(cx: &mut TestAppContext) {
    init(cx);
    let mut data = inspection(json!([]));
    data.reply.execution_error = Some("Subagent timed out after 1800000ms.".into());
    data.reply.stream = Some(serde_json::from_value(json!({"attempt":"a","sequence":1,"sessionId":"child",
        "contentLoss":{"canonicalIds":["committed"],"unidentified":false},
        "messages":[{"key":"one","role":"assistant","kind":"text","text":"prefix","phase":"complete","canonicalId":"committed"}]})).unwrap());
    data.reply.history = Some(serde_json::from_value(json!({"version":1,"sessionId":"child","entries":[],"leafId":null,
        "error":"History watcher failed","truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}})).unwrap());
    octarium_pi::agent::child::normalize_observation_reply(&mut data.reply);
    let holder = std::rc::Rc::new(std::cell::RefCell::new(None));
    let saved = holder.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|_| StreamFixture { inspection: data });
        *saved.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    draw(cx);
    cx.update(|window, _| {
        assert!(window.find("child-one-content-loss").visible());
        assert_eq!(
            window.find("child-one-execution-error").label(),
            Some("Subagent timed out after 1800000ms.")
        );
        assert!(window.find("child-one-history-error").visible());
    });
    assert_eq!(copy_markdown("session-message-prose", cx), "prefix");
    holder.borrow().as_ref().unwrap().update(cx, |view, cx| {
        view.inspection.history = Some(octarium_pi::history::entry::decode_history_batch(json!({"leafId":"committed","entries":[
            {"type":"message","id":"committed","parentId":null,"message":{"role":"assistant","content":"complete answer"}},
            {"type":"message","id":"successor-B","parentId":"committed","message":{"role":"assistant","content":"resumed attempt B must stay hidden"}}]})));
        cx.notify();
    });
    draw(cx);
    cx.update(|window, _| {
        assert!(window.try_find("child-one-content-loss").is_none());
        assert!(window.find("child-one-execution-error").visible());
        assert!(window.find("child-one-history-error").visible());
    });
    assert_eq!(
        copy_markdown("session-message-prose", cx),
        "complete answer"
    );
}

#[gpui_kit::test]
fn task_output_fallback_discloses_original_task_without_hiding_output(cx: &mut TestAppContext) {
    init(cx);
    let task = " exact Task 中文\n".repeat(100);
    let original = task.clone();
    let mut data = inspection(json!([]));
    data.reply.task = Some(task);
    data.reply.final_output = Some("真实输出，不是历史会话".into());
    let (_, cx) = cx.add_window_view(move |window, cx| {
        Root::new(cx.new(|_| StreamFixture { inspection: data }), window, cx)
    });
    draw(cx);
    cx.update(|window, cx| {
        assert!(window.try_find("child-one-task-source").is_none());
        assert!(window.find("child-one-subagents-output").visible());
        window.click("child-task-copy", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some(original)
        );
        window.click("child-task-disclosure", cx);
    });
    draw(cx);
    cx.update(|window, _| assert!(window.try_find("child-one-task-source").is_some()));
}

#[gpui_kit::test]
fn plugin_preview_is_status_only_and_never_becomes_a_conversation(cx: &mut TestAppContext) {
    init(cx);
    let mut data = plugin_inspection(json!([
        {"role":"assistant", "kind":"toolCall", "name":"read",
         "text":"[tool: read {\"path\":\"crates/app.rs\"}]"},
        {"role":"tool", "kind":"toolResult", "name":"read", "isError":false,
         "text":"✓ Successfully replaced 1 block(s)"}
    ]));
    data.reply.task = Some("plugin task text".into());
    data.reply.final_output = Some("plugin final output".into());
    let (_, cx) = cx.add_window_view(move |window, cx| {
        Root::new(cx.new(|_| StreamFixture { inspection: data }), window, cx)
    });
    draw(cx);
    cx.update(|window, _| {
        assert!(window.find("child-one-uncaptured").visible());
        assert!(window.try_find("child-canonical-conversation").is_none());
        assert!(window.try_find("session-message-prose").is_none());
        assert!(window.try_find("child-one-subagents-output").is_none());
        assert!(window.try_find("child-task-disclosure").is_none());
    });
}

fn normalized_reply(
    raw: serde_json::Value,
) -> octarium_domain::session::subagents::observation::ObservationInspectReply {
    let mut reply = serde_json::from_value(raw).unwrap();
    octarium_pi::agent::child::normalize_observation_reply(&mut reply);
    reply
}
