//! Execution code, workflow previews, images, and large raw payloads.

use super::*;

/// The shape of a session recorded in this workspace: one system message whose
/// payload sits in non-block fields, plus ordinary tool results and replies.
fn large_raw_items() -> Vec<TimelineItem> {
    let tools = (0..47)
        .map(|i| json!({ "name": format!("tool-{i}"), "description": "d".repeat(600) }))
        .collect::<Vec<_>>();
    let mut items = vec![TimelineItem::Message(NormalizedMessage::new(
        MessageRole::System,
        vec![],
        json!({ "sections": "s".repeat(120_000), "toolsAdded": tools }),
    ))];
    for i in 0..27 {
        items.push(TimelineItem::Message(NormalizedMessage::new(
            MessageRole::ToolResult,
            vec![ContentBlock::Text("t".repeat(2_000))],
            json!({ "index": i }),
        )));
    }
    for i in 0..16 {
        items.push(TimelineItem::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text(format!("answer {i}"))],
            json!({ "index": i }),
        )));
    }
    items
}

#[test]
fn projection_cost_tracks_the_session_shape() {
    let items = large_raw_items();
    let mut p = Presentation::default();
    let projected_started = std::time::Instant::now();
    assert!(p.update(&resource(items.clone()), |_, _| true));
    let projected = projected_started.elapsed();

    // The payload-bearing record must not become a row: a metadata-only message
    // is a pairing boundary, not display content.
    assert_eq!(p.rows.len(), 43, "one record contributes no row");

    // Isolate what the huge payload costs the projection: the same shape with a
    // small raw system message.
    let mut small_raw = items.clone();
    if let TimelineItem::Message(message) = &mut small_raw[0] {
        message.raw = json!({ "sections": "s", "toolsAdded": [] });
    }
    let small_started = std::time::Instant::now();
    let mut small_projection = Presentation::default();
    assert!(small_projection.update(&resource(small_raw), |_, _| true));
    let small_projected = small_started.elapsed();
    assert_eq!(small_projection.rows.len(), p.rows.len());

    eprintln!(
        "items={} rows={} projection={projected:?} projection_small_raw={small_projected:?}",
        items.len(),
        p.rows.len(),
    );

    // An unchanged timeline reuses every cached atom.
    let mut again = Presentation::default();
    again.update(&resource(items.clone()), |_, _| true);
    assert!(!again.update(&resource(items), |_, _| true));
}

/// Real 1x1 PNG payloads: the same bytes Pi sends as base64 in the wire `data`
/// field, decoded by the preparation step.
const PNG_1X1_BLACK: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
const PNG_1X1_RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn prepared_image(p: &Presentation) -> std::sync::Arc<gpui_kit::Image> {
    p.rows
        .iter()
        .find_map(|row| match &row.body {
            DisplayBody::Information(info) => info
                .sections
                .iter()
                .flat_map(|section| section.contents.iter())
                .find_map(|content| content.image_payload().cloned()),
            _ => None,
        })
        .expect("a prepared image payload")
}

fn image_message(data: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: Some(data.into()),
        }],
        json!({"role":"assistant"}),
    ))
}

/// The base64 decode and GPUI payload construction happen while the row is
/// prepared, and the cached projection reuses that result: ordinary wheel
/// redraws re-run `Presentation::update` with an unchanged source revision and
/// must not decode again. A real source change prepares once more.
#[test]
fn image_payload_is_decoded_once_per_source_revision() {
    let before = super::super::super::content::image_decodes();
    let mut r = resource(vec![image_message(PNG_1X1_BLACK)]);
    let mut p = Presentation::default();
    assert!(p.update(&r, |_, _| true));
    assert_eq!(super::super::super::content::image_decodes(), before + 1);
    let first = prepared_image(&p);

    for _ in 0..3 {
        assert!(!p.update(&r, |_, _| true));
        assert_eq!(super::super::super::content::image_decodes(), before + 1);
        assert!(std::sync::Arc::ptr_eq(&first, &prepared_image(&p)));
    }

    // A different source revision (new payload bytes) is prepared once more and
    // yields a distinct prepared image rather than the stale one.
    r.conversation_mut().timeline = vec![image_message(PNG_1X1_RED)];
    assert!(p.update(&r, |_, _| true));
    assert_eq!(super::super::super::content::image_decodes(), before + 2);
    let second = prepared_image(&p);
    assert!(!std::sync::Arc::ptr_eq(&first, &second));
}

/// A tool result whose content array proves image correspondence keeps the
/// typed image payload; without the correspondence arm the unproven envelope
/// would replace the section with raw JSON.
#[test]
fn tool_result_image_correspondence_keeps_the_typed_payload() {
    let mut message = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: Some(PNG_1X1_BLACK.into()),
        }],
        json!({
            "role": "toolResult",
            "toolCallId": "shot",
            "content": [{"type": "image", "mimeType": "image/png", "data": PNG_1X1_BLACK}],
        }),
    );
    message.tool_call_id = Some("shot".into());
    message.tool_name = Some("screenshot".into());
    let r = resource(vec![TimelineItem::Message(message)]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);

    let prepared = prepared_image(&p);
    assert_eq!(prepared.format(), gpui_kit::ImageFormat::Png);
    assert_eq!(&prepared.bytes()[..8], b"\x89PNG\r\n\x1a\n");
}

fn execution_call(name: &str, arguments: serde_json::Value) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: "execution".into(),
            name: name.into(),
            arguments,
            argument_buffer: String::new(),
        }],
        json!({}),
    ))
}
fn execution_text(text: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text(text.into())],
        json!({}),
    ))
}
fn code_rows(p: &Presentation) -> Vec<&projection::DisplayRow> {
    p.rows.iter().filter(|row| matches!(&row.body, DisplayBody::Information(info) if info.kind == projection::InformationKind::ExecutionCode)).collect()
}

#[test]
fn execution_code_requires_invocation_evidence_and_preserves_mixed_source() {
    let text = "Plan first.\n\n```js\nconst runtime = await runs.run({ task: 'build' });\n```\n\nFinished explanation.";
    for (name, args, expected) in [
        ("subagent", json!({"workflow":true}), 0),
        (
            "subagent",
            json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"}),
            1,
        ),
        ("subagent", json!({"workflow":false}), 0),
        ("read", json!({"workflow":true}), 0),
        (
            "execute",
            json!({"code":"const runtime = await runs.run({ task: 'build' });"}),
            1,
        ),
        ("execute", json!({"code":"unrelated()"}), 0),
    ] {
        let r = resource(vec![execution_text(text), execution_call(name, args)]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(code_rows(&p).len(), expected);
        let original: String = p
            .rows
            .iter()
            .take(if expected == 1 { 3 } else { 1 })
            .flat_map(|row| match &row.body {
                DisplayBody::Prose { blocks, .. } => blocks
                    .iter()
                    .filter_map(|b| b.text.as_ref().map(|s| s.to_string()))
                    .collect::<Vec<_>>(),
                DisplayBody::Information(info) => info
                    .sections
                    .iter()
                    .flat_map(|s| s.contents.iter().map(|c| c.text.to_string()))
                    .collect(),
                _ => vec![],
            })
            .collect();
        assert_eq!(original, text);
        let keys: Vec<_> = p.rows.iter().map(|r| r.key).collect();
        assert!(!p.update(&r, |_, _| true));
        assert_eq!(keys, p.rows.iter().map(|r| r.key).collect::<Vec<_>>());
    }
    for items in [
        vec![execution_text(text)],
        vec![
            execution_call("subagent", json!({"workflow":true})),
            execution_text(text),
        ],
        vec![
            execution_text("```js\nconsole.log('tutorial');\n```"),
            execution_call("subagent", json!({"workflow":true})),
        ],
    ] {
        let mut p = Presentation::default();
        p.update(&resource(items), |_, _| true);
        assert!(
            code_rows(&p).is_empty(),
            "answers/tutorials without execution evidence stay visible"
        );
    }
}

#[test]
fn execution_code_live_payload_arrival_and_history_converge() {
    let text = "```js\nconst runtime = await runs.run({ task: 'build' });\n```\n";
    let mut r = resource(vec![execution_text(text)]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert!(code_rows(&p).is_empty());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 0,
                id: "execution".into(),
                name: "subagent".into(),
            },
        })
        .into(),
    );
    apply_pi_event(&mut r, (PiEvent::MessageUpdate {
        delta: MessageDelta::ToolArguments {
            index: 0,
            delta:
                json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"})
                    .to_string(),
        },
    }).into());
    p.update(&r, |_, _| true);
    assert_eq!(code_rows(&p).len(), 1);
    let key = code_rows(&p)[0].key;
    let TimelineItem::Message(call) = execution_call(
        "subagent",
        json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"}),
    ) else {
        unreachable!()
    };
    apply_pi_event(&mut r, (PiEvent::MessageEnd { message: call }).into());
    p.update(&r, |_, _| true);
    assert_eq!(code_rows(&p)[0].key, key);
    let mut history = Presentation::default();
    history.update(
        &resource(vec![
            execution_text(text),
            execution_call("subagent", json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"})),
        ]),
        |_, _| true,
    );
    assert_eq!(recovered(&p), recovered(&history));
}

#[test]
fn execution_code_streaming_text_keeps_disclosure_key_on_completion() {
    let text =
        "Leading prose.\n```js\nconst packaging = await runs.run({ task: 'package' });\n```\n";
    let mut r = resource(vec![]);
    let mut p = Presentation::default();
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 0,
                delta: text.into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert!(code_rows(&p).is_empty());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 1,
                id: "workflow".into(),
                name: "subagent".into(),
            },
        })
        .into(),
    );
    apply_pi_event(&mut r, (PiEvent::MessageUpdate {
        delta: MessageDelta::ToolArguments {
            index: 1,
            delta:
                "{\"code\":\"const packaging = await runs.run({ task: 'package' });\",\"workflow\":"
                    .into(),
        },
    }).into());
    p.update(&r, |_, _| true);
    assert!(code_rows(&p).is_empty(), "incomplete metadata is not proof");
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolArguments {
                index: 1,
                delta: "true}".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let key = code_rows(&p)[0].key;
    let matched = p.matched_atoms();
    for _ in 0..10 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::ToolArguments {
                    index: 1,
                    delta: " ".into(),
                },
            })
            .into(),
        );
        p.update(&r, |_, _| true);
    }
    assert_eq!(
        p.matched_atoms(),
        matched,
        "valid script evidence does not force rematching on argument deltas"
    );
    apply_pi_event(&mut r, (PiEvent::MessageEnd {
        message: NormalizedMessage::new(
            MessageRole::Assistant,
            vec![
                ContentBlock::Text(text.into()),
                ContentBlock::ToolCall {
                    id: "workflow".into(),
                    name: "subagent".into(),
                    arguments: json!({"workflow":true,"code":"const packaging = await runs.run({ task: 'package' });"}),
                    argument_buffer: String::new(),
                },
            ],
            json!({}),
        ),
    }).into());
    p.update(&r, |_, _| true);
    assert_eq!(code_rows(&p)[0].key, key);
    assert!(
        matches!(&p.rows[0].body, DisplayBody::Prose { blocks, .. } if blocks[0].text.as_deref() == Some("Leading prose.\n"))
    );
}

#[test]
fn historical_execution_code_keeps_unrelated_stream_tokens_cached() {
    let script = "const runtime = await runs.run({ task: 'build' });";
    let items = vec![
        execution_text(&format!("```js\n{script}\n```\n")),
        execution_call("execute", json!({"code":script})),
        execution_text("Unrelated answer"),
        call("a"),
    ];
    for output in [false, true] {
        let mut r = resource(items.clone());
        let mut p = Presentation::default();
        let mut message = NormalizedMessage::new(
            if output {
                MessageRole::ToolResult
            } else {
                MessageRole::Assistant
            },
            vec![ContentBlock::Text("start".into())],
            json!({}),
        );
        if output {
            message.tool_call_id = Some("a".into());
        }
        apply_pi_event(&mut r, (PiEvent::MessageStart { message }).into());
        p.update(&r, |_, _| true);
        assert_eq!(code_rows(&p).len(), 1);
        let matched = p.matched_atoms();
        let visited = p.committed_visits();
        for _ in 0..20 {
            apply_pi_event(
                &mut r,
                (PiEvent::MessageUpdate {
                    delta: MessageDelta::Text {
                        index: 0,
                        delta: " token".into(),
                    },
                })
                .into(),
            );
            p.update(&r, |_, _| true);
        }
        assert_eq!(p.matched_atoms(), matched);
        assert_eq!(p.committed_visits(), visited);
    }
    let mut r = resource(items);
    let mut p = Presentation::default();
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 0,
                id: "later".into(),
                name: "execute".into(),
            },
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolArguments {
                index: 0,
                delta: "{\"code\":\"different()\"}".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let matched = p.matched_atoms();
    for _ in 0..20 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::ToolArguments {
                    index: 0,
                    delta: " ".into(),
                },
            })
            .into(),
        );
        p.update(&r, |_, _| true);
    }
    assert_eq!(p.matched_atoms(), matched);
}

#[test]
fn workflow_flag_does_not_bind_examples_comments_or_unrelated_tasks() {
    for body in [
        "const example = await runs.run({ task: 'tutorial' });",
        "// await runs.run({ task: 'example' });",
        "const example = 'await runs.run(';",
        "Promise.all([])",
    ] {
        let r = resource(vec![
            execution_text(&format!("Example only\n```js\n{body}\n```")),
            execution_call(
                "subagent",
                json!({"workflow":true,"task":"unrelated deployment"}),
            ),
        ]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert!(code_rows(&p).is_empty());
    }
}

fn reply_workflow(blocks: Vec<ContentBlock>) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        blocks,
        json!({}),
    ))
}
fn reply_workflow_call(id: &str, arguments: serde_json::Value) -> ContentBlock {
    ContentBlock::ToolCall {
        id: id.into(),
        name: "subagent".into(),
        arguments,
        argument_buffer: String::new(),
    }
}
fn projected_workflow(blocks: Vec<ContentBlock>) -> Presentation {
    let mut p = Presentation::default();
    p.update(&resource(vec![reply_workflow(blocks)]), |_, _| true);
    p
}

#[test]
fn completed_reply_designates_plain_boolean_workflow_without_script_arguments() {
    let text = "```js\nconst runtime = await runs.run({ task: 'build' });\n```\n";
    for workflow in [json!(true), json!("true")] {
        for before in [false, true] {
            let mut blocks = vec![ContentBlock::Text(text.into())];
            let call = reply_workflow_call("native", json!({"workflow":workflow,"async":true}));
            if before {
                blocks.insert(0, call);
            } else {
                blocks.push(call);
            }
            let p = projected_workflow(blocks.clone());
            let rows = code_rows(&p);
            let [row] = rows.as_slice() else {
                panic!("one designated source")
            };
            let DisplayBody::Information(info) = &row.body else {
                unreachable!()
            };
            assert_eq!(info.sections[0].contents[0].text.as_ref(), text);
            assert_eq!(
                info.state,
                Some(octarium_domain::ActivityState::Succeeded),
                "designation preserves Pi's completed message state, not a tool execution receipt"
            );
            let r = resource(vec![TimelineItem::HistoryMessage(NormalizedMessage::new(
                MessageRole::Assistant,
                blocks,
                json!({}),
            ))]);
            let mut history = Presentation::default();
            history.update(&r, |_, _| true);
            assert_eq!(recovered(&history), recovered(&p));
        }
    }
}

#[test]
fn reply_workflow_selector_matches_tagged_priority_and_rejections() {
    let call = reply_workflow_call("native", json!({"workflow":true}));
    let selected =
        "```javascript workflow \t\r\nawait runs.run({ task: 'actual' });\r\n```` \t\r\n";
    let p = projected_workflow(vec![
        ContentBlock::Text(format!("```js\nexample();\n```\n{selected}")),
        call.clone(),
    ]);
    assert_eq!(code_rows(&p).len(), 1);
    let DisplayBody::Information(info) = &code_rows(&p)[0].body else {
        unreachable!()
    };
    assert_eq!(info.sections[0].contents[0].text.as_ref(), selected);
    for text in [
        "```js\na();\n```\n```javascript\nb();\n```",
        "```js workflow\na();\n```\n```js workflow\nb();\n```",
        "```js\nnotClosed();",
        "```js workflow\nnotClosed();",
        "```js\n \t\n```",
        "```js workflow\n\u{feff}\n```",
        "~~~text\n```js\nexample();\n```\n~~~",
        "````js\nexample();\n````",
    ] {
        assert!(
            code_rows(&projected_workflow(vec![
                ContentBlock::Text(text.into()),
                call.clone()
            ]))
            .is_empty(),
            "reject {text:?}"
        );
    }
    let p = projected_workflow(vec![
        ContentBlock::Text("```js\nexample();\n```".into()),
        call.clone(),
        ContentBlock::Text("```javascript workflow\nactual();\n```".into()),
    ]);
    assert_eq!(
        code_rows(&p).len(),
        1,
        "tagged priority spans sibling texts without binding adjacent messages"
    );
    let p = projected_workflow(vec![
        ContentBlock::Text("```js\nactual();\n```".into()),
        call.clone(),
        ContentBlock::Text("ordinary explanation".into()),
    ]);
    assert_eq!(
        code_rows(&p).len(),
        1,
        "joined delimiter after a complete fence is not a crossing fence"
    );
    for field in ["task", "agent", "step"] {
        let mut arguments = json!({"workflow":true});
        arguments[field] = json!("unrelated task mode");
        assert!(
            code_rows(&projected_workflow(vec![
                ContentBlock::Text("```js\nexample();\n```".into()),
                reply_workflow_call("native", arguments)
            ]))
            .is_empty()
        );
    }
    let text = ContentBlock::Text("```js\nactual();\n```".into());
    for calls in [
        vec![
            call.clone(),
            reply_workflow_call("other", json!({"workflow":"true"})),
        ],
        vec![reply_workflow_call("", json!({"workflow":true}))],
        vec![reply_workflow_call(
            "native",
            json!({"workflow":true,"action":"validate"}),
        )],
        vec![reply_workflow_call(
            "native",
            json!({"workflow":true,"action":"list"}),
        )],
        vec![
            call.clone(),
            reply_workflow_call("native", json!({"task":"duplicate id"})),
        ],
    ] {
        let mut blocks = vec![text.clone()];
        blocks.extend(calls);
        assert!(code_rows(&projected_workflow(blocks)).is_empty());
    }
    // A later unclosed plain fence is ignored when a tagged script already won.
    let p = projected_workflow(vec![
        ContentBlock::Text("```js workflow\nactual();\n```\n```js\nunclosed example".into()),
        call.clone(),
    ]);
    assert_eq!(code_rows(&p).len(), 1);
    // Joined text participates in selection; a fence spanning sources stays visible.
    assert!(
        code_rows(&projected_workflow(vec![
            ContentBlock::Text("```js\nactual();".into()),
            ContentBlock::Text("```".into()),
            call
        ]))
        .is_empty()
    );
}

#[test]
fn reply_workflow_preview_preserves_key_and_does_not_use_neighbors() {
    let text = "```js\nconst packaging = await runs.run({ task: 'package' });\n```\n";
    let call = reply_workflow_call("native", json!({"workflow":true,"async":true}));
    let mut r = resource(vec![]);
    let mut p = Presentation::default();
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 0,
                delta: text.into(),
            },
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 1,
                id: "native".into(),
                name: "subagent".into(),
            },
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolArguments {
                index: 1,
                delta: "{\"workflow\":true,\"async\":true}".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert!(code_rows(&p).is_empty());
    let text_key = p.rows[0].key;
    let matched = p.matched_atoms();
    for _ in 0..10 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::ToolArguments {
                    index: 1,
                    delta: " ".into(),
                },
            })
            .into(),
        );
        p.update(&r, |_, _| true);
    }
    assert_eq!(p.matched_atoms(), matched);
    let blocks = vec![ContentBlock::Text(text.into()), call.clone()];
    apply_pi_event(
        &mut r,
        (PiEvent::MessageEnd {
            message: NormalizedMessage::new(MessageRole::Assistant, blocks.clone(), json!({})),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(code_rows(&p)[0].key, text_key);
    assert_eq!(recovered(&p), recovered(&projected_workflow(blocks)));
    let mut neighbor = Presentation::default();
    neighbor.update(
        &resource(vec![
            execution_text(&format!("Example only\n{text}")),
            reply_workflow(vec![call]),
        ]),
        |_, _| true,
    );
    assert!(code_rows(&neighbor).is_empty());
}

#[test]
fn streaming_fences_preview_in_group_and_converge_after_completion() {
    for fence in ["```js", "~~~javascript"] {
        for closed in [false, true] {
            for invocation in [false, true] {
                let mut r = resource(vec![]);
                let mut p = Presentation::default();
                let mut groups = octarium_ui_message::groups::ActivityGroups::default();
                apply_pi_event(
                    &mut r,
                    (PiEvent::MessageStart {
                        message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
                    })
                    .into(),
                );
                let mut text = String::new();
                let mut preview_key = None;
                let mut chunks = vec![
                    format!("Leading prose.\n{fence}\n"),
                    "actual".into(),
                    "();\n".into(),
                    format!("{}\n", &fence[..3]),
                ];
                if !closed {
                    chunks.pop();
                }
                for chunk in chunks {
                    text.push_str(&chunk);
                    apply_pi_event(
                        &mut r,
                        (PiEvent::MessageUpdate {
                            delta: MessageDelta::Text {
                                index: 0,
                                delta: chunk,
                            },
                        })
                        .into(),
                    );
                    p.update(&r, |_, _| true);
                    assert!(
                        code_rows(&p).is_empty(),
                        "preview is not execution evidence"
                    );
                    let previews = p.rows.iter().filter(|row| matches!(&row.body,
                    DisplayBody::Information(info) if info.kind == projection::InformationKind::CodePreview
                )).collect::<Vec<_>>();
                    assert_eq!(previews.len(), 1, "including the unclosed empty fence");
                    let preview = previews[0];
                    assert_eq!(*preview_key.get_or_insert(preview.key), preview.key);
                    let DisplayBody::Information(info) = &preview.body else {
                        unreachable!()
                    };
                    assert_eq!(
                        info.state,
                        Some(octarium_domain::ActivityState::Running),
                        "preview preserves the adapter's live message state"
                    );
                    assert!(!info.error);
                    let displayed = p
                        .rows
                        .iter()
                        .flat_map(|row| match &row.body {
                            DisplayBody::Prose { blocks, .. } => blocks
                                .iter()
                                .filter_map(|block| block.text.as_deref())
                                .collect::<Vec<_>>(),
                            DisplayBody::Information(info) => info
                                .sections
                                .iter()
                                .flat_map(|section| {
                                    section.contents.iter().map(|content| content.text.as_ref())
                                })
                                .collect(),
                            _ => vec![],
                        })
                        .collect::<String>();
                    assert_eq!(displayed, text, "each streamed byte appears exactly once");
                    groups.rebuild(&p.rows, |_| true);
                    assert_eq!(groups.headers.len(), 1);
                    let group = groups.headers.values().next().unwrap();
                    assert!(group.children.iter().any(|row| row.key == preview.key));
                    assert!(matches!(&p.rows[0].body, DisplayBody::Prose { .. }));
                }
                let mut blocks = vec![ContentBlock::Text(text.clone())];
                if invocation {
                    // The existing workflow selector supports backtick JS fences only.
                    blocks.push(reply_workflow_call("workflow", json!({"workflow":true})));
                }
                apply_pi_event(
                    &mut r,
                    (PiEvent::MessageEnd {
                        message: NormalizedMessage::new(
                            MessageRole::Assistant,
                            blocks.clone(),
                            json!({}),
                        ),
                    })
                    .into(),
                );
                p.update(&r, |_, _| true);
                assert!(!p.rows.iter().any(|row| matches!(&row.body,
                DisplayBody::Information(info) if info.kind == projection::InformationKind::CodePreview
            )));
                assert_eq!(recovered(&p), recovered(&projected_workflow(blocks)));
                if invocation && closed && fence == "```js" {
                    assert_eq!(code_rows(&p)[0].key, preview_key.unwrap());
                } else {
                    assert!(code_rows(&p).is_empty());
                    assert!(matches!(&p.rows[0].body, DisplayBody::Prose { .. }));
                }
            }
        }
    }
}
