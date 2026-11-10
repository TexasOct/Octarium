//! Focused tests for the stream row and payload text boundaries.
//!
//! These pin the two row-surface contracts the reading-column foundation hands
//! to this layer: unboxed rows and payloads share the frame's symmetric text
//! edges, and the user bubble's tonal surface ends at the prose edge with
//! its inner text inset by the bubble padding. They also
//! check that an expanded payload reserves its copy slot exactly once. Layout is
//! read back from real rendered bounds in the stock `Root` harness; equal
//! backgrounds or labels alone would not establish the text geometry.

use gpui_kit::{ClipboardItem, Entity, VisualTestContext, px, test::TestWindowExt as _};

use super::{
    ContentBlock, ConversationPhase, MessageRole, NormalizedMessage, SessionPanel, SessionResource,
    TestAppContext, TimelineItem, activate, json, message, paint_revealed as paint, setup_source,
};
use crate::{
    domain::StreamingMessage,
    panel::{information, layout, rows},
    resource::fixture::PresentationSource,
    theme,
};

fn draw(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
    }
}

fn resize(cx: &mut VisualTestContext, pane_width: f32, height: f32) {
    cx.simulate_resize(gpui_kit::size(px(pane_width * 2.), px(height)));
}

fn appearance(appearance: theme::AppearancePreference, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        theme::register_themes(cx);
        theme::apply_theme(theme::ThemePreset::Teal, appearance, window, cx);
    });
}

fn install(
    presentation_source: &mut PresentationSource,
    resource: &Entity<SessionResource>,
    items: Vec<TimelineItem>,
    cx: &mut VisualTestContext,
) {
    presentation_source.resource.conversation_mut().timeline =
        super::stream_adapters::normalize_items(items);
    presentation_source.publish(resource, cx);
    cx.run_until_parked();
}

fn key(
    panel: &Entity<SessionPanel>,
    source: usize,
    block: usize,
    cx: &mut VisualTestContext,
) -> String {
    panel.read_with(cx, |panel, _| {
        let projection = panel.transcript.presentation.borrow();
        let (index, _) = projection
            .source_location(source, block)
            .expect("visible source location");
        projection.rows[index].key.disclosure()
    })
}

fn click_header(
    panel: &Entity<SessionPanel>,
    source: usize,
    block: usize,
    cx: &mut VisualTestContext,
) {
    draw(panel, cx);
    let key = key(panel, source, block, cx);
    cx.update(|window, cx| window.click(format!("{key}-header"), cx));
}

fn open_full_input(panel: &Entity<SessionPanel>, source: usize, cx: &mut VisualTestContext) {
    let id = key(panel, source, 0, cx);
    if cx.update(|window, _| window.try_find(format!("{id}-Input")).is_none()) {
        cx.update(|window, cx| window.click(format!("{id}-Input-disclosure"), cx));
        draw(panel, cx);
    }
}
fn is_expanded(
    panel: &Entity<SessionPanel>,
    source: usize,
    block: usize,
    cx: &mut VisualTestContext,
) -> bool {
    let key = key(panel, source, block, cx);
    panel.read_with(cx, |panel, cx| panel.resource.read(cx).is_expanded(&key))
}

fn user(text: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::User,
        vec![ContentBlock::Text(text.into())],
        json!({"role":"user"}),
    ))
}

fn assistant(text: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text(text.into())],
        json!({"role":"assistant"}),
    ))
}

fn thinking(text: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Thinking(text.into())],
        json!({"role":"assistant","signature":"hidden"}),
    ))
}

fn call(id: &str, arguments: serde_json::Value) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: id.into(),
            name: "read".into(),
            arguments,
            argument_buffer: String::new(),
        }],
        json!({"role":"assistant"}),
    ))
}

fn result(id: &str, text: &str) -> TimelineItem {
    let mut m = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text(text.into())],
        json!({"role":"toolResult"}),
    );
    m.tool_call_id = Some(id.into());
    m.tool_name = Some("read".into());
    TimelineItem::Message(m)
}

fn diagnostic(message: impl Into<String>) -> TimelineItem {
    TimelineItem::Diagnostic {
        message: message.into(),
        origin: crate::domain::DiagnosticOrigin::Unspecified,
    }
}

fn near(actual: gpui_kit::Pixels, expected: gpui_kit::Pixels) -> bool {
    (actual - expected).abs() <= px(1.)
}

/// Quiet aligns the question surface with the unboxed prose boundary while
/// keeping its text inset inside that surface. Short questions hug their text;
/// long questions wrap within the reading area's 74%/78% cap.
#[gpui_kit::test]
fn user_bubble_inner_text_matches_the_unboxed_right_edge(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install(
        &mut presentation_source,
        &r,
        vec![
            user("Hi"),
            user(&"a long user message that must wrap inside a narrow pane ".repeat(6)),
            assistant(&"正文段落需要足够长才能看出真正的换行右边界在哪里。".repeat(6)),
        ],
        cx,
    );
    activate(&p, true, cx);
    for appearance_preference in [
        theme::AppearancePreference::Light,
        theme::AppearancePreference::Dark,
    ] {
        appearance(appearance_preference, cx);
        for width in [1200., 470., 360.] {
            resize(cx, width, 1600.);
            draw(&p, cx);
            cx.update(|window, _| {
                let column = window.find("session-reading-column-0").bounds();
                let text_left = column.left() + layout::TEXT_INSET;
                let text_right = column.right() - layout::TEXT_INSET;

                let short = window
                    .within("session-row-0")
                    .find("session-user-bubble")
                    .bounds();
                let short_text = window
                    .within("session-row-0")
                    .find("session-message-prose")
                    .bounds();
                let long = window
                    .within("session-row-1")
                    .find("session-user-bubble")
                    .bounds();
                let long_text = window
                    .within("session-row-1")
                    .find("session-message-prose")
                    .bounds();
                let assistant_text = window
                    .within("session-row-2")
                    .find("session-message-prose")
                    .bounds();

                // The question's surface, not its inset text, shares the
                // assistant reading boundary.
                assert!(
                    near(short_text.right(), text_right - rows::BUBBLE_PADDING),
                    "width {width}: short bubble text right {:?} vs T.right {:?}",
                    short_text.right(),
                    text_right
                );
                assert!(
                    near(long_text.right(), text_right - rows::BUBBLE_PADDING),
                    "width {width}: long bubble text right {:?} vs T.right {:?}",
                    long_text.right(),
                    text_right
                );
                assert!(near(assistant_text.left(), text_left));
                assert!(near(assistant_text.right(), text_right));

                assert!(
                    near(short.right(), text_right),
                    "width {width}: short bubble right {:?} vs {:?}",
                    short.right(),
                    text_right
                );
                assert!(near(long.right(), text_right));
                assert!(short.right() <= column.right());
                assert!(long.right() <= column.right());

                // Short questions remain intrinsic; longer ones use the
                // permitted fraction of the reading area, never the whole row.
                assert!(short.size.width < long.size.width);
                assert!(
                    long.left() >= text_left - px(1.),
                    "width {width}: long bubble left {:?} before text left {:?}",
                    long.left(),
                    text_left
                );
                let reading_width = text_right - text_left;
                let cap = if reading_width <= px(640.) {
                    0.78
                } else {
                    0.74
                };
                assert!(long.size.width <= reading_width * cap + px(1.));
                assert!(long_text.size.height > short_text.size.height);
            });
        }
    }
}

/// Prose defines T; expanded chains span T and children use that own column.
/// Direct information retains its semantic inset inside its singleton chain.
#[gpui_kit::test]
fn unboxed_information_rows_use_the_shared_text_frame(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install(
        &mut presentation_source,
        &r,
        vec![
            assistant(&"正文段落需要足够长才能看出右边界在哪里。".repeat(6)),
            call("a", json!({"path":"/repo/src/main.rs"})),
            assistant("separate the chain from direct information"),
            diagnostic("直接显示的信息应该停在同一条右边界上。".repeat(4)),
        ],
        cx,
    );
    activate(&p, true, cx);
    for width in [1200., 470., 360.] {
        resize(cx, width, 1600.);
        draw(&p, cx);
        let tool = key(&p, 1, 0, cx);
        let direct = key(&p, 3, 0, cx);
        let (chain, direct_chain) = p.read_with(cx, |panel, _| {
            let projection = panel.transcript.presentation.borrow();
            let groups = panel.transcript.activity_groups.borrow();
            let tool_index = projection.source_location(1, 0).unwrap().0;
            let direct_index = projection.source_location(3, 0).unwrap().0;
            (
                groups.parent(tool_index).unwrap().disclosure(),
                groups.parent(direct_index).unwrap().disclosure(),
            )
        });
        cx.update(|window, _| {
            let column = window.find("session-reading-column-0").bounds();
            let text_left = column.left() + layout::TEXT_INSET;
            let text_right = column.right() - layout::TEXT_INSET;

            // The prose row's own content box spans the symmetric text area.
            let prose_box = window
                .within("session-row-0")
                .find("session-message-content")
                .bounds();
            assert!(near(prose_box.left(), text_left), "width {width}");
            assert!(near(prose_box.right(), text_right), "width {width}");

            // The expanded chain spans T; child headers span that own column.
            let viewport = window.find(format!("{chain}-chain-viewport")).bounds();
            assert!(near(viewport.left(), text_left));
            assert!(near(viewport.right(), text_right));
            let header = window
                .within(tool.clone())
                .find("session-detail-summary")
                .bounds();
            assert!(near(header.left(), viewport.left()));
            assert!(near(header.right(), viewport.right()));
            let preview = window
                .within(tool.clone())
                .find("session-detail-preview")
                .bounds();
            assert!(
                preview.right() <= header.right() - information::BODY_INSET + px(1.),
                "width {width}: preview right {:?} past T.right {:?}",
                preview.right(),
                text_right
            );

            // Direct information still owns its semantic text inset; a singleton
            // information chain supplies its own column, not an extra BODY_INSET.
            let direct_column = window
                .find(format!("{direct_chain}-chain-viewport"))
                .bounds();
            assert!(near(direct_column.left(), text_left));
            assert!(near(direct_column.right(), text_right));
            let direct_right = direct_column.right() - layout::TEXT_INSET;
            let body = window
                .within("session-row-3")
                .find("session-diagnostic-content")
                .bounds();
            assert!(near(body.left(), direct_column.left()), "width {width}");
            assert!(near(body.right(), direct_column.right()), "width {width}");
            let payload = window
                .within(direct.clone())
                .find(format!("{direct}-payload-0-0"))
                .bounds();
            assert!(
                near(payload.right(), direct_right),
                "width {width}: direct payload right {:?} vs T.right {:?}",
                payload.right(),
                text_right
            );
            assert!(near(
                payload.left(),
                direct_column.left()
                    + layout::TEXT_INSET
                    + information::SEMANTIC_ICON_SLOT
                    + theme::spacing::SM
            ));
            let payload_text = window
                .within(direct.clone())
                .find("session-detail-expanded-content")
                .bounds();
            assert!(
                near(
                    payload_text.right(),
                    direct_right - information::PAYLOAD_COPY_SLOT
                ),
                "width {width}: direct payload text right {:?}",
                payload_text.right()
            );
        });
    }
}

/// Expanded payloads subtract BODY_INSET once from their own chain column,
/// then their text padding once. Labelled Copy stays on the shared heading
/// spine; plain Thinking reserves exactly one overlay Copy slot.
#[gpui_kit::test]
fn expanded_tool_controls_sit_above_payload_and_thinking_reserves_copy_slot(
    cx: &mut TestAppContext,
) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install(
        &mut presentation_source,
        &r,
        vec![
            call(
                "a",
                json!({"path":"/repo/src/main.rs","offset":12,"content":"完整 payload 内容"}),
            ),
            result("a", "  terminal output\n\tquoted\n"),
            thinking("literal **thinking** body"),
        ],
        cx,
    );
    activate(&p, true, cx);
    click_header(&p, 0, 0, cx);
    click_header(&p, 2, 0, cx);
    draw(&p, cx);
    let tool = key(&p, 0, 0, cx);
    open_full_input(&p, 0, cx);
    let thought = key(&p, 2, 0, cx);
    let chain_id = p.read_with(cx, |panel, _| {
        format!(
            "{}-chain-viewport",
            panel
                .transcript
                .activity_groups
                .borrow()
                .headers
                .keys()
                .next()
                .unwrap()
                .disclosure()
        )
    });
    for appearance_preference in [
        theme::AppearancePreference::Light,
        theme::AppearancePreference::Dark,
    ] {
        appearance(appearance_preference, cx);
        for width in [1200., 470., 360.] {
            resize(cx, width, 1600.);
            draw(&p, cx);
            cx.update(|window, _| {
                let column = window.find("session-reading-column-0").bounds();
                let chain = window.find("session-activity-group").bounds();
                let viewport = window.find(chain_id.clone()).bounds();
                assert!(near(chain.left(), column.left()));
                assert!(near(chain.right(), column.right()));
                assert!(near(viewport.left(), column.left() + layout::TEXT_INSET));
                assert!(near(viewport.right(), column.right() - layout::TEXT_INSET));
                let header = window
                    .within(tool.clone())
                    .find("session-detail-summary")
                    .bounds();
                assert!(near(header.left(), viewport.left()));
                assert!(near(header.right(), viewport.right()));
                let text_right = viewport.right() - information::BODY_INSET;
                for (section, section_index) in [("Input", 0usize), ("Output", 1)] {
                    let payload_id = format!("{tool}-payload-{section_index}-0");
                    let payload = window
                        .within(format!("{tool}-{section}"))
                        .find(payload_id.clone());
                    let payload_bounds = payload.bounds();
                    // Technical text may be intrinsically wider/narrower than
                    // its horizontal viewport; the viewport owns the inset.
                    let content = window
                        .within(format!("{tool}-{section}"))
                        .find(format!("{payload_id}-selection-horizontal"))
                        .bounds();
                    let copy = window
                        .within(format!("{tool}-{section}"))
                        .find(format!("{payload_id}-copy-control"))
                        .bounds();

                    // Each section subtracts BODY_INSET once from its own chain column.
                    assert!(
                        near(
                            payload_bounds.left(),
                            viewport.left() + information::BODY_INSET
                        ),
                        "width {width} {section}: payload left {:?}",
                        payload_bounds.left()
                    );
                    assert!(
                        near(payload_bounds.right(), text_right),
                        "width {width} {section}: payload right {:?} vs T.right {:?}",
                        payload_bounds.right(),
                        text_right
                    );
                    // Surface padding subtracted once from the left.
                    assert!(
                        near(content.left(), payload_bounds.left() + theme::spacing::MD),
                        "width {width} {section}: content left {:?}",
                        content.left()
                    );
                    // A labelled payload has symmetric surface padding. Its
                    // Copy control lives in the heading, leaving this line free.
                    assert!(
                        near(content.right(), payload_bounds.right() - theme::spacing::MD),
                        "width {width} {section}: content right {:?}",
                        content.right()
                    );
                    // Square control, above its payload and inside its heading.
                    assert_eq!(copy.size.width, information::PAYLOAD_COPY_CONTROL);
                    assert_eq!(copy.size.height, information::PAYLOAD_COPY_CONTROL);
                    assert!(
                        near(copy.right(), payload_bounds.right()),
                        "width {width} {section}: copy right {:?}",
                        copy.right()
                    );
                    assert!(
                        copy.bottom() + theme::spacing::XS <= payload_bounds.top() + px(1.),
                        "width {width} {section}: copy overlaps payload vertically"
                    );
                    let heading = window.find(format!("{payload_id}-heading")).bounds();
                    assert!(near(heading.left(), payload_bounds.left()));
                    assert!(near(heading.right(), payload_bounds.right()));
                    assert!(near(
                        heading.bottom() + theme::spacing::XS,
                        payload_bounds.top()
                    ));
                    assert!(
                        heading.contains(&copy.center()),
                        "width {width} {section}: copy escaped its heading"
                    );
                }
                let thought_header = window
                    .within(thought.clone())
                    .find("session-detail-summary")
                    .bounds();
                assert!(near(thought_header.left(), viewport.left()));
                assert!(near(thought_header.right(), viewport.right()));
                // A plain (unfilled) payload has no surface padding of its own:
                // its text starts at the section indent, not one step further in.
                let plain = window
                    .within(format!("{thought}-Detail"))
                    .find(format!("{thought}-payload-0-0"))
                    .bounds();
                let plain_text = window
                    .within(format!("{thought}-Detail"))
                    .find("session-detail-expanded-content")
                    .bounds();
                assert!(
                    near(plain.left(), viewport.left() + information::BODY_INSET),
                    "width {width}: thinking payload left {:?}",
                    plain.left()
                );
                assert!(near(
                    plain.right(),
                    viewport.right() - information::BODY_INSET
                ));
                assert!(near(
                    plain_text.right(),
                    plain.right() - information::PAYLOAD_COPY_SLOT
                ));
                let thought_copy = window
                    .find(format!("{thought}-payload-0-0-copy-control"))
                    .bounds();
                assert!(near(
                    thought_copy.right(),
                    plain.right() - information::PAYLOAD_COPY_SLOT
                        + information::PAYLOAD_COPY_CONTROL
                ));
                assert!(near(thought_copy.top(), plain.top()));
                assert!(
                    near(plain_text.left(), plain.left()),
                    "width {width}: thinking payload text left {:?}",
                    plain_text.left()
                );
            });
        }
    }
}

/// The production fixture drives the real disclosure and copy controls: the
/// header toggles the row and each payload's square copy control writes exactly
/// its own source bytes, checked through the test clipboard the existing panel
/// tests already use.
#[gpui_kit::test]
fn payload_copy_and_disclosure_controls_use_the_production_fixture(cx: &mut TestAppContext) {
    const SENTINEL: &str = "octarium-row-layout-sentinel";
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    let input = json!({"path":"/repo/src/main.rs","offset":12,"content":"完整 payload\n  line"});
    let output = "  terminal [done]\n\t\"quoted\" output\n";
    install(
        &mut presentation_source,
        &r,
        vec![call("a", input.clone()), result("a", output)],
        cx,
    );
    draw(&p, cx);
    let tool = key(&p, 0, 0, cx);
    assert!(!is_expanded(&p, 0, 0, cx));
    click_header(&p, 0, 0, cx);
    draw(&p, cx);
    assert!(is_expanded(&p, 0, 0, cx));
    open_full_input(&p, 0, cx);

    let cases = [
        (
            format!("{tool}-payload-0-0-copy-control"),
            serde_json::to_string_pretty(&input).unwrap(),
        ),
        (
            format!("{tool}-payload-1-0-copy-control"),
            output.to_owned(),
        ),
    ];
    for (control_id, expected) in cases {
        cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(SENTINEL.into())));
        cx.update(|window, cx| window.click(control_id.clone(), cx));
        let copied = cx.update(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        });
        assert_eq!(
            copied, expected,
            "control {control_id} wrote the wrong source"
        );
    }

    // The header keeps its identity across a collapse/expand round trip.
    click_header(&p, 0, 0, cx);
    draw(&p, cx);
    assert!(!is_expanded(&p, 0, 0, cx));
    assert_eq!(key(&p, 0, 0, cx), tool);
    click_header(&p, 0, 0, cx);
    draw(&p, cx);
    assert!(is_expanded(&p, 0, 0, cx));
    assert_eq!(key(&p, 0, 0, cx), tool);
}

/// The unfilled streaming placeholder keeps the same left text inset as the
/// unboxed rows, so its label starts where prose does rather than at the column
/// edge.
#[gpui_kit::test]
fn streaming_placeholder_keeps_the_unboxed_text_inset(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install(&mut presentation_source, &r, vec![message("")], cx);
    presentation_source.resource.conversation_mut().phase = ConversationPhase::Streaming;
    presentation_source.resource.conversation_mut().streaming = Some(StreamingMessage::default());
    presentation_source.publish(&r, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    for width in [1200., 470., 360.] {
        resize(cx, width, 1600.);
        draw(&p, cx);
        cx.update(|window, _| {
            let column = window.find("session-reading-column-0").bounds();
            let text_left = column.left() + layout::TEXT_INSET;
            let placeholder = window.find("session-thinking-placeholder").bounds();
            assert_eq!(placeholder.left(), text_left, "width {width}");
            let dots = window.find("session-working-dots").bounds();
            assert!(dots.left() > placeholder.right());
            assert!(dots.right() <= column.right() - layout::TEXT_INSET);
        });
    }
}
