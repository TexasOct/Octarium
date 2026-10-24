//! Public read-only rendering: real Markdown selection, tool attribution and refresh.
use gpui_kit::component::{Root, StyledExt as _};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div, px,
};
use minipi_domain::session::subagents::observation::ObservationInspection;
use minipi_domain::settings::locale::SupportedLocale;
use minipi_ui_subagents::render_subagent_stream;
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
        "kind":"minipi.subagents.inspect-reply", "version":1, "requestId":"request-one",
        "target":{"ownerSessionUuid":"owner", "providerId":"pi-subagents", "runId":"one", "nodeId":"child:0", "epoch":"epoch"},
        "revision":1, "messages":messages,
        "fields":{"task":"available", "transcript":"available", "output":"available"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}
    });
    ObservationInspection {
        history: None,
        reply: serde_json::from_value(raw.clone()).unwrap(),
        source: raw.to_string(),
    }
}
fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
        minipi_component::selection::register(cx);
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
        assert!(window.find("agent-stream-content").visible());
        assert_eq!(
            window.find(("sa-message-kind", 2usize)).label(),
            Some("Tool call")
        );
        assert_eq!(
            window.find(("sa-message-kind", 3usize)).label(),
            Some("Tool result")
        );
        assert!(window.try_find("subagents-transcript").is_none());
        assert!(window.try_find("subagents-raw").is_none());
    });
    assert_eq!(copy_markdown("child-one-message-1", cx), expected);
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
        copy_markdown("child-one-message-0", cx),
        "refreshed *answer*\n"
    );
}
