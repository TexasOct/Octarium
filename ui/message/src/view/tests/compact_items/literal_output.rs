//! Typed canonical tool payloads use literal documents; prose keeps Markdown.
use super::*;
use crate::{
    domain::{
        ActivityState, ConversationPhase, TimelineItem,
        session::message::{ContentBlock, NormalizedMessage},
    },
    presentation::Presentation,
    transcript_input::{TranscriptRead, TranscriptRevision},
};

fn output() -> String {
    format!(
        "# raw heading\n\n- item **literal** [link](https://example.test)\n\n```rust\nlet x = 1;\n```\n\n| a | b |\n|---|---|\n| 中文 | log |\n\n{}\n\nlast raw line\n",
        "long_log_".repeat(160)
    )
}
fn canonical() -> Vec<TranscriptRow> {
    let call = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: "literal-call".into(),
            name: "opaque producer".into(),
            arguments: serde_json::json!({"query":"**not prose**"}),
            argument_buffer: String::new(),
        }],
        serde_json::json!({}),
    );
    let mut result = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text(output())],
        serde_json::json!({}),
    );
    result.tool_call_id = Some("literal-call".into());
    result.tool_name = Some("opaque producer".into());
    result.state = Some(ActivityState::Succeeded);
    let terminal = NormalizedMessage::new(
        MessageRole::BashExecution,
        vec![ContentBlock::Text(
            "\u{1b}[31m# ANSI literal\u{1b}[0m\n\nlast ANSI line\n".into(),
        )],
        serde_json::json!({}),
    );
    let reply = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text(output())],
        serde_json::json!({}),
    );
    let timeline = [
        TimelineItem::Message(call),
        TimelineItem::Message(result),
        TimelineItem::Message(reply),
        TimelineItem::Message(terminal),
    ];
    let mut p = Presentation::default();
    let activities = std::collections::BTreeMap::new();
    p.update_read(
        TranscriptRead::new(
            &timeline,
            None,
            false,
            &ConversationPhase::Settled,
            &activities,
            TranscriptRevision::Canonical(0),
            TranscriptRevision::NoStream,
            None,
            None,
            &[],
            None,
        ),
        |_, _| true,
    );
    let mut groups = ActivityGroups::default();
    groups.rebuild(&p.rows, |_| false);
    rows::project(425, &groups, &SessionLocale::new(Default::default()), None)
}
#[derive(Clone, PartialEq, Props)]
struct LiteralProps {
    child: bool,
}
#[component]
fn Literal(props: LiteralProps, _: Scope<NoEvent>) -> impl IntoElement {
    nsh_core::element::set_tokens(style::tokens());
    let source = signal(canonical());
    let stale = signal(false);
    let current = computed(move || {
        let mut live = source.get();
        if stale.get() {
            for row in &mut live {
                for child in &mut row.children {
                    for section in &mut child.sections {
                        section.text = "updated".into();
                    }
                }
            }
        }
        live
    });
    let disclosures = signal(HashMap::new());
    let copy = signal_with(
        std::rc::Rc::new(std::cell::RefCell::new(I18n::new(Default::default()))),
        SignalEquals::Never,
    );
    view()
        .flex_col()
        .w_full()
        .child(
            nsh_base::button()
                .accessibility_label(Some("invalidate literal source".into()))
                .on_press(move || stale.set(true)),
        )
        .child(each(
            move || source.get(),
            |r| r.id,
            move |r, _| {
                message_row(
                    r,
                    disclosures,
                    current,
                    if props.child {
                        RowStyle::Child
                    } else {
                        RowStyle::Session
                    },
                    copy.read_only(),
                )
            },
        ))
}
#[test]
fn canonical_tool_text_uses_literal_code_not_markdown_while_assistant_keeps_markdown() {
    let rows = canonical();
    let tool = &rows[0].children[0];
    assert_eq!(tool.activity_visual, ActivityVisual::Tool);
    assert_eq!(tool.sections[0].text.as_ref(), output());
    assert_eq!(
        tool.sections[0].kind,
        ReadingKind::Code(None),
        "ToolResult Text must not auto-interpret Markdown structure"
    );
    assert_eq!(
        tool.sections[1].kind,
        ReadingKind::Code(Some("json".into()))
    );
    assert_eq!(rows[1].presentation, RowPresentation::Assistant);
    assert_eq!(rows[1].sections[0].kind, ReadingKind::Markdown);
    assert_eq!(rows[1].sections[0].text, tool.sections[0].text);
    assert_eq!(rows[2].children[0].sections[0].kind, ReadingKind::Terminal);
}
fn effective_fill(m: &Mounted, mut id: NodeId) -> nsh_core::Color {
    loop {
        if let Some(s) = m.styles.get(&id)
            && !s.background_color.is_transparent()
        {
            return s.background_color;
        }
        id = m.parents[&id];
    }
}
#[test]
fn mounted_tool_payloads_have_distinct_regions_and_exact_literal_text_copy_and_retention() {
    for child in [false, true] {
        for (width, dark) in [(320.0, false), (760.0, false), (320.0, true), (760.0, true)] {
            let mut core = Core::new(
                ApproxTextEngine,
                nsh_core::Size::new(Points(width), Points(7000.0)),
            );
            core.set_components(nsh_base::registry());
            core.set_content_culling(false);
            core.set_environment(Environment {
                dark,
                ..Default::default()
            });
            core.set_appearance(if dark {
                nsh_core::platform::Appearance::Dark
            } else {
                nsh_core::platform::Appearance::Light
            });
            let clipboard = std::sync::Arc::new(nsh_core::clipboard::MemoryClipboard::default());
            core.set_clipboard(Some(clipboard.clone()));
            core.mount_root(&Root::new::<Literal>(move || LiteralProps { child }));
            let mut m = Mounted::default();
            m.collect(&mut core);
            let projected = canonical();
            let group = &projected[0];
            let group_header = m.header(&header::accessible_facts(group));
            press(&mut core, &mut m, group_header);
            let tool = &group.children[0];
            let header = m.header(&header::accessible_facts(tool));
            press(&mut core, &mut m, header);
            let surface = m.surface(header);
            let output_label = *m
                .texts
                .iter()
                .find(|(id, t)| t.text == "Output" && m.within(**id, surface))
                .unwrap()
                .0;
            let input_label = *m
                .texts
                .iter()
                .find(|(id, t)| t.text == "Input" && m.within(**id, surface))
                .unwrap()
                .0;
            let header_fill = effective_fill(&m, header);
            let output_fill = effective_fill(&m, output_label);
            let input_fill = effective_fill(&m, input_label);
            assert_ne!(
                header_fill, output_fill,
                "thin dividers alone are insufficient: header/payload need different computed fills"
            );
            assert_eq!(header_fill, color(ColorRole::Inset, dark));
            assert_eq!(output_fill, color(ColorRole::Pane, dark));
            assert_eq!(input_fill, color(ColorRole::Chrome, dark));
            let heading = m.text("raw heading");
            assert!(
                m.texts[&heading]
                    .spans
                    .iter()
                    .all(|span| span.style.font_size.0 > typography::BODY.size),
                "assistant keeps its existing Markdown heading scale"
            );
            assert!(
                !m.within(heading, surface),
                "same source stays a real Markdown heading only in assistant prose"
            );
            let literal = *m
                .texts
                .iter()
                .find(|(id, t)| m.within(**id, surface) && t.text == output())
                .expect("one full literal text node, no Markdown AST layout")
                .0;
            for span in &m.texts[&literal].spans {
                assert_eq!(span.style.font_size.0, typography::TOOL_COMMAND.size);
                assert_eq!(
                    span.style.line_height.0,
                    typography::TOOL_COMMAND.line_height
                );
            }
            assert!(
                m.scrolls.iter().any(|&id| m.within(literal, id)),
                "long literal logs scroll locally"
            );
            assert!(
                !m.labels
                    .iter()
                    .any(|(label, &id)| m.within(id, surface)
                        && label.contains("https://example.test")),
                "literal links have no Markdown action"
            );
            assert_eq!(divider_count(&m, surface), 2);
            assert!(
                m.origin(input_label).1 > m.origin(literal).1 + m.frames[&literal].size.height.0
            );
            let output_section = m.parents[&output_label];
            let input_section = m.parents[&input_label];
            let output_region = m.parents[&output_section];
            let input_region = m.parents[&input_section];
            for (region, label) in [(output_region, output_label), (input_region, input_label)] {
                assert_eq!(
                    m.styles[&region].border_radius.0,
                    style::shape::CODE,
                    "every internal payload block has rounded corners, not only the last block"
                );
                assert!(
                    (m.origin(label).0 - m.origin(region).0 - space::SM).abs() < 0.2,
                    "8pt block inset"
                );
                assert!(
                    (m.origin(label).1
                        - m.origin(region).1
                        - space::XS
                        - m.styles
                            .get(&region)
                            .map_or(0.0, |s| s.borders.widths.top.0))
                    .abs()
                        < 0.2,
                    "4pt block inset plus divider"
                );
                assert!(m.origin(region).0 + m.frames[&region].size.width.0 <= width + 0.2);
                assert!(
                    !m.styles.get(&region).is_some_and(|s| s.overflow_hidden),
                    "payload/copy focus not clipped"
                );
            }
            assert!(
                (m.origin(output_region).1 + m.frames[&output_region].size.height.0
                    - m.origin(input_region).1)
                    .abs()
                    < 0.2,
                "payload regions continuous without large gaps/overlap"
            );
            let local_scroll = *m.scrolls.iter().find(|&&id| m.within(literal, id)).unwrap();
            assert!(
                m.origin(local_scroll).0 + m.frames[&local_scroll].size.width.0
                    <= m.origin(output_region).0 + m.frames[&output_region].size.width.0
                        - space::SM
                        + 0.2,
                "code viewport inside payload region"
            );
            assert!(
                !m.styles[&surface].overflow_hidden,
                "outer focus not clipped"
            );
            for (&id, s) in &m.styles {
                if m.within(id, surface) {
                    assert!(
                        !s.borders.is_visible() || s.borders.uniform().is_none(),
                        "no nested thick frame"
                    );
                }
            }
            let copies = m.copies(surface);
            assert_eq!(copies.len(), if child { 0 } else { 2 });
            if !child {
                for &copy in &copies {
                    press(&mut core, &mut m, copy);
                    assert!(
                        tool.sections
                            .iter()
                            .any(|s| Some(s.text.as_ref()) == clipboard.text().as_deref())
                    );
                }
            }
            let terminal_group = &projected[2];
            let terminal_group_header = m.header(&header::accessible_facts(terminal_group));
            press(&mut core, &mut m, terminal_group_header);
            let terminal = &terminal_group.children[0];
            let terminal_header = m.header(&header::accessible_facts(terminal));
            press(&mut core, &mut m, terminal_header);
            let ansi = m.text("# ANSI literal");
            assert_eq!(m.texts[&ansi].text, "# ANSI literal\n\nlast ANSI line\n");
            if !child {
                let copy = m.copies(m.surface(terminal_header))[0];
                press(&mut core, &mut m, copy);
                assert_eq!(
                    clipboard.text().as_deref(),
                    Some(terminal.sections[0].text.as_ref()),
                    "ANSI Copy retains exact control source"
                );
            }
            m.retired.clear();
            press(&mut core, &mut m, header);
            press(&mut core, &mut m, header);
            core.set_viewport(nsh_core::Size::new(
                Points(if width == 320.0 { 760.0 } else { 320.0 }),
                Points(7000.0),
            ));
            m.collect(&mut core);
            assert!(!m.retired.contains(&literal) && !m.retired.contains(&header));
            assert!(
                m.origin(surface).0 + m.frames[&surface].size.width.0
                    <= if width == 320.0 { 760.2 } else { 320.2 }
            );
            if !child {
                let invalidate = m.labels["invalidate literal source"];
                press(&mut core, &mut m, invalidate);
                clipboard.set_text(Some("sentinel".into()));
                for copy in copies {
                    press(&mut core, &mut m, copy);
                    assert_eq!(clipboard.text().as_deref(), Some("sentinel"));
                }
            }
            eprintln!(
                "computed child={child} width={width} dark={dark}: header={header_fill:?} output={output_fill:?} input={input_fill:?}; literal bytes={}",
                output().len()
            );
        }
    }
}
