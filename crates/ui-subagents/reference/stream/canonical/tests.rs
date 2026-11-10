use gpui_kit::{TestAppContext, component::Root, test::TestWindowExt as _};
use serde_json::json;

use super::*;

mod pending;
mod tool_facts;

// Production mounts the child under a bounded flex column; Root itself is not one.
struct CanonicalTestFrame(gpui_kit::Entity<ChildTranscript>);
impl Render for CanonicalTestFrame {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().flex_col().child(self.0.clone())
    }
}

#[gpui_kit::test]
fn canonical_child_disclosure_and_original_identity_survive_refresh(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
    let entries = json!([{"type":"message","id":"assistant-original","parentId":null,"message":{"role":"assistant","content":[{"type":"thinking","thinking":"original reasoning"},{"type":"text","text":"**Answer**\n\n```rust\nlet x = 1;\n```"}]}}]);
    let batch = octarium_pi::history::entry::decode_history_batch(
        json!({"entries":entries,"leafId":"assistant-original"}),
    );
    let initial = batch.clone();
    let mut owner = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let view = cx.new(ChildTranscript::new);
        view.update(cx, |view, cx| {
            view.sync(
                "exact-owner/run/node/epoch".into(),
                "first".into(),
                &initial,
                SupportedLocale::EnUs,
                cx,
            )
        });
        owner = Some(view.clone());
        Root::new(cx.new(|_| CanonicalTestFrame(view)), window, cx)
    });
    let owner = owner.unwrap();
    for _ in 0..5 {
        window.update(|window, cx| window.render_frame(cx));
        window.run_until_parked();
    }
    let key = owner.read_with(window, |view,_| {
        assert_eq!(view.conversation.history_entries[0].id.as_deref(),Some("assistant-original"));
        let presentation = view.transcript.presentation.borrow();
        presentation.rows.iter().find(|row| matches!(&row.body,messages::presentation::DisplayBody::Information(info) if info.kind == messages::presentation::InformationKind::Thinking)).expect("same thinking row as parent").key.disclosure()
    });
    let group = owner.read_with(window, |view, _| {
        let projection = view.transcript.presentation.borrow();
        let index = projection
            .rows
            .iter()
            .position(|row| row.key.disclosure() == key)
            .unwrap();
        view.transcript
            .activity_groups
            .borrow()
            .headers
            .iter()
            .find(|(_, group)| group.range.contains(&index))
            .map(|(key, _)| key.disclosure())
    });
    if let Some(group) = group {
        window.update(|window, cx| window.click(format!("{group}-header"), cx));
        for _ in 0..3 {
            window.update(|window, cx| window.render_frame(cx));
            window.run_until_parked();
        }
    }
    window.update(|window, cx| window.click(format!("{key}-header"), cx));
    assert!(owner.read_with(window, |view, _| view.expanded.contains(&key)));
    window.update(|window, cx| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("sentinel".into()));
        window.click(format!("{key}-payload-0-0-copy-control"), cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("original reasoning".into())
        );
    });
    owner.update(window, |view, cx| {
        view.sync(
            "exact-owner/run/node/epoch".into(),
            "refresh".into(),
            &batch,
            SupportedLocale::EnUs,
            cx,
        )
    });
    for _ in 0..3 {
        window.update(|window, cx| window.render_frame(cx));
        window.run_until_parked();
    }
    assert!(owner.read_with(window, |view, _| view.expanded.contains(&key)));
    assert_eq!(
        owner.read_with(window, |view, _| view.conversation.history_entries[0]
            .raw
            .clone()),
        entries[0]
    );
}

#[gpui_kit::test]
fn canonical_child_uses_parent_presentation_for_all_retained_semantics(cx: &mut TestAppContext) {
    let batch = octarium_pi::history::entry::decode_history_batch(json!({"leafId":"f","entries":[
        {"type":"message","id":"u","parentId":null,"message":{"role":"user","content":[{"type":"text","text":"**task**"},{"type":"image","mimeType":"image/png","data":"AAAA"}]}},
        {"type":"message","id":"a","parentId":"u","message":{"role":"assistant","content":[{"type":"thinking","thinking":"reason"},{"type":"toolCall","id":"call","name":"read","arguments":{"path":"file.rs"}}]}},
        {"type":"message","id":"t","parentId":"a","message":{"role":"toolResult","toolCallId":"call","toolName":"read","details":{"retained":true},"isError":true,"content":[{"type":"text","text":"failure"}]}},
        {"type":"future","id":"f","parentId":"t","opaque":{"keep":true}}
    ]}));
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |child, cx| {
            child.sync(
                "child".into(),
                "evidence".into(),
                &batch,
                SupportedLocale::EnUs,
                cx,
            )
        });
        let mut parent = ConversationState::default();
        let _ = parent.apply_history_batch(batch, HistoryApplyMode::Full);
        let read = TranscriptRead::new(
            &parent.timeline,
            None,
            false,
            &parent.phase,
            &parent.activities,
            TranscriptRevision::Canonical(1),
            TranscriptRevision::NoStream,
            None,
            None,
            &[],
            None,
        );
        let mut presentation = messages::presentation::Presentation::default();
        presentation.update_read(read, |_, _| true);
        let child = child.read(cx);
        assert_eq!(child.conversation.history_entries, parent.history_entries);
        assert_eq!(child.conversation.timeline, parent.timeline);
        assert!(!presentation.rows.is_empty());
        assert_eq!(
            child.transcript.presentation.borrow().rows,
            presentation.rows
        );
    });
}

#[gpui_kit::test]
fn canonical_child_paints_the_shared_quiet_question_geometry(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
    let batch = octarium_pi::history::entry::decode_history_batch(json!({"leafId":"u","entries":[
        {"type":"message","id":"u","parentId":null,"message":{"role":"user","content":"A long child question should retain the same bounded reading surface. ".repeat(16)}}
    ]}));
    let (_, window) = cx.add_window_view(|window, cx| {
        let view = cx.new(ChildTranscript::new);
        view.update(cx, |view, cx| {
            view.sync(
                "quiet-child".into(),
                "first".into(),
                &batch,
                SupportedLocale::EnUs,
                cx,
            )
        });
        Root::new(cx.new(|_| CanonicalTestFrame(view)), window, cx)
    });
    for _ in 0..3 {
        window.update(|window, cx| window.render_frame(cx));
        window.run_until_parked();
    }
    window.update(|window, _| {
        assert!(window.find("session-user-bubble").visible());
        assert!(window.try_find("child-task-disclosure").is_none());
    });
    for (width, expected_narrow) in [
        (1200., false),
        (703., true),
        (705., false),
        (360., true),
        (1200., false),
    ] {
        window.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(1200.)));
        for _ in 0..5 {
            window.update(|window, cx| window.render_frame(cx));
            window.run_until_parked();
        }
        window.update(|window, _| {
            let column = window.find("session-reading-column-0").bounds();
            let bubble = window.find("session-user-bubble").bounds();
            let inset = octarium_ui_theme::sizing::STREAM_CONTENT_INSET;
            let reading_width = column.size.width - inset * 2.;
            let ratio = if reading_width <= gpui_kit::px(640.) {
                0.78
            } else {
                0.74
            };
            assert_eq!(
                reading_width <= gpui_kit::px(640.),
                expected_narrow,
                "pane {width}: T={reading_width:?}"
            );
            assert!(
                bubble.size.width <= reading_width * ratio + gpui_kit::px(1.),
                "pane {width}: bubble {:?}, T {reading_width:?}, ratio {ratio}",
                bubble.size.width
            );
            assert_eq!(bubble.right(), column.right() - inset);
            let scale = window.scale_factor();
            let painted = window
                .painted_quads()
                .into_iter()
                .find(|quad| {
                    (quad.bounds.origin.x.as_f32() / scale - bubble.left().as_f32()).abs() < 1.
                        && (quad.bounds.origin.y.as_f32() / scale - bubble.top().as_f32()).abs()
                            < 1.
                        && (quad.bounds.size.width.as_f32() / scale - bubble.size.width.as_f32())
                            .abs()
                            < 1.
                        && quad
                            .background
                            .as_solid()
                            .is_some_and(|color| color.a == 1.)
                })
                .expect("child uses the shared opaque question surface");
            assert_eq!(
                painted.corner_radii.top_left.as_f32() / scale,
                octarium_ui_theme::shape::MESSAGE.as_f32()
            );
        });
    }
}

#[gpui_kit::test]
fn canonical_child_retains_paused_viewport_after_tail_refresh(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
    let entries = (0..80).map(|i| json!({"type":"message","id":format!("m{i}"),"parentId":if i == 0 { serde_json::Value::Null } else { json!(format!("m{}",i-1)) },"message":{"role":"user","content":format!("message {i}\n\nretained reading position")}})).collect::<Vec<_>>();
    let batch = octarium_pi::history::entry::decode_history_batch(
        json!({"entries":entries,"leafId":"m79"}),
    );
    let mut owner = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let view = cx.new(ChildTranscript::new);
        view.update(cx, |view, cx| {
            view.sync(
                "child".into(),
                "first".into(),
                &batch,
                SupportedLocale::EnUs,
                cx,
            )
        });
        owner = Some(view.clone());
        Root::new(cx.new(|_| CanonicalTestFrame(view)), window, cx)
    });
    let owner = owner.unwrap();
    for _ in 0..5 {
        window.update(|w, cx| w.render_frame(cx));
        window.run_until_parked();
    }
    owner.update(window, |view, cx| {
        view.transcript.scroller.update(cx, |state, cx| {
            state.record_navigation();
            state.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 25,
                    offset_in_item: gpui_kit::px(0.),
                },
                cx,
            );
        });
    });
    for _ in 0..5 {
        window.update(|w, cx| w.render_frame(cx));
        window.run_until_parked();
    }
    let before = owner.read_with(window, |view, cx| {
        let state = view.transcript.scroller.read(cx);
        assert!(!state.is_following_tail());
        (
            state.logical_scroll_top().item_ix,
            state.logical_scroll_top().offset_in_item,
            state.navigation(),
            view.transcript.scroller.entity_id(),
        )
    });
    let mut refreshed = entries;
    refreshed.push(
        json!({"type":"message","id":"new","parentId":"m79","message":{"role":"assistant","content":"new tail"}}),
    );
    let refreshed = octarium_pi::history::entry::decode_history_batch(
        json!({"entries":refreshed,"leafId":"new"}),
    );
    owner.update(window, |view, cx| {
        view.sync(
            "child".into(),
            "refresh".into(),
            &refreshed,
            SupportedLocale::EnUs,
            cx,
        )
    });
    for _ in 0..5 {
        window.update(|w, cx| w.render_frame(cx));
        window.run_until_parked();
    }
    owner.read_with(window, |view, cx| {
        let state = view.transcript.scroller.read(cx);
        assert!(!state.is_following_tail());
        assert_eq!(
            (
                state.logical_scroll_top().item_ix,
                state.logical_scroll_top().offset_in_item,
                state.navigation(),
                view.transcript.scroller.entity_id()
            ),
            before
        );
    });
}

#[gpui_kit::test]
fn direct_child_sync_filters_abandoned_branch_before_display(cx: &mut TestAppContext) {
    let entries = json!([
        {"type":"message","id":"u","parentId":null,"message":{"role":"user","content":"task"}},
        {"type":"message","id":"a","parentId":"u","message":{"role":"assistant","content":[{"type":"text","text":"ABANDONED"},{"type":"toolCall","id":"wrong","name":"read","arguments":{}}]}},
        {"type":"message","id":"b","parentId":"u","message":{"role":"toolResult","toolCallId":"wrong","content":"replacement"}}
    ]);
    let physical =
        octarium_pi::history::entry::decode_history_batch(json!({"entries":entries,"leafId":"b"}));
    let selected = octarium_pi::history::entry::decode_history_batch(
        json!({"entries":[entries[0],entries[2]],"leafId":"b"}),
    );
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |view, cx| {
            view.sync(
                "child".into(),
                "raw".into(),
                &physical,
                SupportedLocale::EnUs,
                cx,
            )
        });
        let mut parent = ConversationState::default();
        parent.apply_history_batch(selected, HistoryApplyMode::Full);
        let child = child.read(cx);
        assert_eq!(child.conversation.timeline, parent.timeline);
        assert_eq!(child.conversation.history_entries, parent.history_entries);
        assert_eq!(child.transcript.presentation.borrow().rows.len(), 2);
    });
}

#[gpui_kit::test]
fn complete_child_replay_has_no_wire_tail_limit_and_failed_refresh_retains_rows(
    cx: &mut TestAppContext,
) {
    let entries: Vec<_> = (0..300usize).map(|n| json!({"type":"message","id":format!("entry-{n}"),"parentId":n.checked_sub(1).map(|p|format!("entry-{p}")),"message":{"role":"user","content":"x".repeat(2048)}})).collect();
    let batch = octarium_pi::history::entry::decode_history_batch(
        json!({"entries":entries,"leafId":"entry-299"}),
    );
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |view, cx| {
            view.sync(
                "exact-child".into(),
                "first".into(),
                &batch,
                SupportedLocale::EnUs,
                cx,
            )
        });
        assert_eq!(child.read(cx).conversation.history_entries.len(), 300);
        let mut broken = batch.clone();
        broken.entries[1].meta.id = Some("entry-0".into());
        child.update(cx, |view, cx| {
            view.sync(
                "exact-child".into(),
                "bad-refresh".into(),
                &broken,
                SupportedLocale::EnUs,
                cx,
            )
        });
        assert_eq!(child.read(cx).conversation.history_entries.len(), 300);
        assert_eq!(child.read(cx).evidence, "first");
    });
}

#[gpui_kit::test]
fn bounded_tool_evidence_uses_shared_disclosure_and_copies_complete_formatted_arguments(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
    let input = " {\"path\":\"中文.rs\"} ";
    let evidence: Vec<octarium_domain::session::subagents::InspectionMessage> = decode_evidence(json!([
        {"role":"assistant","kind":"text","text":"Actual assistant output"},
        {"role":"assistant","kind":"toolCall","name":"read","text":input},
        {"role":"toolResult","kind":"toolResult","name":"read","text":"original result\n".repeat(1000)}
    ])).unwrap();
    let mut owner = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let view = cx.new(ChildTranscript::new);
        view.update(cx, |view, cx| {
            view.sync_messages(
                "bounded".into(),
                &evidence,
                &crate::stream::messages_evidence(&evidence),
                SupportedLocale::EnUs,
                cx,
            )
        });
        owner = Some(view.clone());
        Root::new(cx.new(|_| CanonicalTestFrame(view)), window, cx)
    });
    let owner = owner.unwrap();
    for _ in 0..5 {
        window.update(|window, cx| window.render_frame(cx));
        window.run_until_parked();
    }
    let (key, group) = owner.read_with(window, |view, _| {
        assert!(view.conversation.history_entries.is_empty(), "bounded evidence is not canonical history");
        let presentation = view.transcript.presentation.borrow();
        let (index, row) = presentation.rows.iter().enumerate().find(|(_, row)| matches!(&row.body, messages::presentation::DisplayBody::Information(info) if info.kind == messages::presentation::InformationKind::Tool)).unwrap();
        let group = view.transcript.activity_groups.borrow().headers.iter()
            .find(|(_, group)| group.range.contains(&index)).map(|(key, _)| key.disclosure());
        (row.key.disclosure(), group)
    });
    if let Some(group) = group {
        window.update(|window, cx| window.click(format!("{group}-header"), cx));
        for _ in 0..3 {
            window.update(|window, cx| window.render_frame(cx));
            window.run_until_parked();
        }
    }
    assert!(!owner.read_with(window, |view, _| view.expanded.contains(&key)));
    window.update(|window, cx| window.click(format!("{key}-header"), cx));
    for _ in 0..3 {
        window.update(|window, cx| window.render_frame(cx));
        window.run_until_parked();
    }
    window.update(|window, cx| {
        window.click(format!("{key}-payload-0-0-copy-control"), cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("{\n  \"path\": \"中文.rs\"\n}".into())
        );
    });
}

#[gpui_kit::test]
fn canonical_child_initial_task_disclosure_boundaries_preserve_other_turns(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
        for (role, length, mixed, disclosed) in [
            ("user", 600, false, false),
            ("user", 601, false, false),
            ("assistant", 601, false, false),
            ("user", 601, true, false),
        ] {
            let task = "任".repeat(length);
            let mut content = vec![json!({"type":"text","text":task})];
            if mixed {
                content.push(json!({"type":"image","mimeType":"image/png","data":"AAAA"}));
            }
            let batch = octarium_pi::history::entry::decode_history_batch(json!({"leafId":"later-user","entries":[
                {"type":"message","id":"first","parentId":null,"message":{"role":role,"content":content}},
                {"type":"message","id":"answer","parentId":"first","message":{"role":"assistant","content":"real answer"}},
                {"type":"message","id":"later-user","parentId":"answer","message":{"role":"user","content":"later user stays"}}
            ]}));
            let child = cx.new(ChildTranscript::new);
            child.update(cx, |child, cx| child.sync("boundary-child".into(), "first".into(), &batch, SupportedLocale::EnUs, cx));
            let child = child.read(cx);
            assert_eq!(child.conversation.timeline.len(), 3);
            let read = TranscriptRead::new(
                &child.conversation.timeline[usize::from(disclosed)..], None, false,
                &child.conversation.phase, &child.conversation.activities,
                TranscriptRevision::Canonical(1), TranscriptRevision::NoStream, None, None, &[], None,
            );
            let mut expected = messages::presentation::Presentation::default();
            expected.update_read(read, |_, _| true);
            assert!(!expected.rows.is_empty());
            assert_eq!(child.transcript.presentation.borrow().rows, expected.rows);
        }
    });
}

// Constructed replay of the producer's actual toolCall/toolResult wire shape;
// no captured user prompt or runtime trace is used here.
#[gpui_kit::test]
fn child_tool_identity_matches_normal_projection(cx: &mut TestAppContext) {
    let call = json!({"type":"toolCall","id":"real-call","name":"bash","arguments":{"command":"printf ok"}});
    let result = json!({"role":"toolResult","toolCallId":"real-call","toolName":"bash","content":[{"type":"text","text":"ok"}],"isError":false});
    let batch = octarium_pi::history::entry::decode_history_batch(
        json!({"leafId":"result","entries":[
            {"type":"message","id":"call","parentId":null,"message":{"role":"assistant","content":[call.clone()]}},
            {"type":"message","id":"result","parentId":"call","message":result}
        ]}),
    );
    let evidence: Vec<octarium_domain::session::subagents::InspectionMessage> = decode_evidence(json!([
        {"role":"assistant","kind":"toolCall","name":"bash","text":"{\"command\":\"printf ok\"}","toolCallId":"real-call","content":[call]},
        {"role":"toolResult","kind":"toolResult","name":"bash","text":"ok","toolCallId":"real-call","content":[{"type":"text","text":"ok"}],"isError":false,"rawMessage":result}
    ])).unwrap();
    cx.update(|cx| {
        let normal = cx.new(ChildTranscript::new);
        normal.update(cx, |view, cx| {
            view.sync(
                "normal".into(),
                "first".into(),
                &batch,
                SupportedLocale::EnUs,
                cx,
            )
        });
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |view, cx| {
            view.sync_messages(
                "child".into(),
                &evidence,
                &crate::stream::messages_evidence(&evidence),
                SupportedLocale::EnUs,
                cx,
            )
        });
        let normal = normal.read(cx);
        let child = child.read(cx);
        let expected = normal.transcript.presentation.borrow();
        let actual = child.transcript.presentation.borrow();
        assert_eq!(expected.rows.len(), 1, "normal agent pairs the actual ID");
        assert_eq!(
            actual.rows.len(),
            expected.rows.len(),
            "child must not split call/returned success"
        );
        assert_eq!(actual.rows[0].body, expected.rows[0].body);
    });
}

#[gpui_kit::test]
fn child_legacy_missing_identity_stays_unpaired_and_progress_is_not_success(
    cx: &mut TestAppContext,
) {
    let evidence: Vec<octarium_domain::session::subagents::InspectionMessage> =
        decode_evidence(json!([
            {"role":"assistant","kind":"toolCall","name":"bash","text":"{}"},
            {"role":"toolResult","kind":"toolResult","name":"bash","text":"ok"}
        ]))
        .unwrap();
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |view, cx| {
            view.sync_messages(
                "legacy".into(),
                &evidence,
                &crate::stream::messages_evidence(&evidence),
                SupportedLocale::EnUs,
                cx,
            )
        });
        let view = child.read(cx);
        assert_eq!(view.transcript.presentation.borrow().rows.len(), 2);
        for item in &view.conversation.timeline {
            if let octarium_domain::session::conversation::TimelineItem::Message(message) = item {
                assert!(message.tool_call_id.is_none());
                for block in &message.blocks {
                    if let octarium_domain::session::message::ContentBlock::ToolCall {
                        id, ..
                    } = block
                    {
                        assert!(id.is_empty());
                    }
                }
            }
        }
    });
    let progress = decode_evidence(json!({"role":"toolResult","kind":"toolResult","toolCallId":"real","name":"bash","text":"partial","phase":"streaming"})).unwrap();
    let mut conversation = ConversationState::default();
    apply_evidence(&mut conversation, &progress);
    assert!(
        conversation.timeline.is_empty(),
        "partial output must not settle a tool"
    );
}

#[gpui_kit::test]
fn child_live_structured_pair_hands_off_to_history_without_duplicate(cx: &mut TestAppContext) {
    let call =
        json!({"type":"toolCall","id":"actual","name":"bash","arguments":{"command":"printf ok"}});
    let live: Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage> = decode_evidence(json!([
        {"key":"display-call","role":"assistant","kind":"text","text":"reason","content":[{"type":"thinking","thinking":"reason"}],"phase":"streaming"},
        {"key":"different-display-key","role":"assistant","kind":"toolCall","toolCallId":"actual","text":"{}","name":"bash","content":[call.clone()],"phase":"complete"},
        {"key":"display-result","role":"toolResult","kind":"toolResult","toolCallId":"actual","name":"bash","text":"ok","content":[{"type":"text","text":"ok"}],"phase":"complete"}
    ])).unwrap();
    let batch = octarium_pi::history::entry::decode_history_batch(
        json!({"leafId":"result","entries":[
            {"type":"message","id":"call","parentId":null,"message":{"role":"assistant","content":[{"type":"thinking","thinking":"reason"},call]}},
            {"type":"message","id":"result","parentId":"call","message":{"role":"toolResult","toolCallId":"actual","toolName":"bash","content":[{"type":"text","text":"ok"}]}}
        ]}),
    );
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |view, cx| {
            view.sync_with_live(
                "exact".into(),
                "live".into(),
                &octarium_domain::session::history::HistoryBatch {
                    entries: vec![],
                    leaf_id: None,
                    usage: None,
                    hooks: vec![],
                    hook_retention: None,
                },
                &live,
                SupportedLocale::EnUs,
                cx,
            )
        });
        assert_eq!(
            child.read(cx).transcript.presentation.borrow().rows.len(),
            2,
            "thinking and one paired tool"
        );
        child.update(cx, |view, cx| {
            view.sync_with_live(
                "exact".into(),
                "commit".into(),
                &batch,
                &[],
                SupportedLocale::EnUs,
                cx,
            )
        });
        assert_eq!(
            child.read(cx).transcript.presentation.borrow().rows.len(),
            2
        );
        assert_eq!(child.read(cx).conversation.history_entries.len(), 2);
    });
}

#[gpui_kit::test]
fn child_running_partial_matches_normal_session_events_in_both_paths(cx: &mut TestAppContext) {
    use octarium_domain::session::event::SessionEvent;
    let call = json!({"type":"toolCall","id":"running-real","name":"bash","arguments":{"command":"printf partial"}});
    let partial = json!({"content":[{"type":"text","text":"complete partial output"}]});
    let evidence: Vec<octarium_domain::session::subagents::InspectionMessage> = decode_evidence(json!([
        {"role":"assistant","kind":"toolCall","name":"bash","text":"{}","toolCallId":"running-real","content":[call.clone()],"phase":"complete"},
        {"role":"toolResult","kind":"toolResult","name":"bash","text":"complete partial output","toolCallId":"running-real","content":partial["content"],"phase":"streaming"}
    ])).unwrap();
    let live = decode_evidence::<Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage>>(json!([
        {"key":"call","role":"assistant","kind":"toolCall","name":"bash","text":"{}","toolCallId":"running-real","content":[call.clone()],"phase":"complete"},
        {"key":"result","role":"toolResult","kind":"toolResult","name":"bash","text":"complete partial output","toolCallId":"running-real","content":partial["content"],"phase":"streaming"}
    ])).unwrap();
    let mut normal = ConversationState::default();
    normal.apply(SessionEvent::MessageEnd {
        message: octarium_pi::protocol::normalize_message(
            json!({"role":"assistant","content":[call]}),
        ),
    });
    for event in [
        SessionEvent::ToolStart {
            tool_call_id: "running-real".into(),
            tool_name: "bash".into(),
            args: json!({"command":"printf partial"}),
        },
        SessionEvent::ToolUpdate {
            tool_call_id: "running-real".into(),
            tool_name: "bash".into(),
            partial_result: partial.clone(),
        },
    ]
    .into_iter()
    .flat_map(octarium_pi::tools::events)
    {
        normal.apply(event);
    }
    let mut expected = messages::presentation::Presentation::default();
    expected.update_read(
        TranscriptRead::new(
            &normal.timeline,
            None,
            false,
            &normal.phase,
            &normal.activities,
            TranscriptRevision::Canonical(1),
            TranscriptRevision::NoStream,
            None,
            None,
            &[],
            None,
        ),
        |_, _| true,
    );
    cx.update(|cx| {
        for path in 0..3 {
            let child = cx.new(ChildTranscript::new);
            child.update(cx, |view, cx| {
                if path > 0 {
                    let batch = if path == 2 {
                        octarium_pi::history::entry::decode_history_batch(json!({"leafId":"committed-call","entries":[{"type":"message","id":"committed-call","parentId":null,"message":{"role":"assistant","content":live[0].content}}]}))
                    } else { octarium_domain::session::history::HistoryBatch { entries:vec![], leaf_id:None, usage:None, hooks:vec![], hook_retention:None } };
                    view.sync_with_live(
                        "running".into(),
                        "first".into(),
                        &batch,
                        if path == 2 { &live[1..] } else { &live },
                        SupportedLocale::EnUs,
                        cx,
                    );
                } else {
                    view.sync_messages("running".into(), &evidence, &crate::stream::messages_evidence(&evidence), SupportedLocale::EnUs, cx);
                }
            });
            let child = child.read(cx);
            let actual = child.transcript.presentation.borrow();
            assert_eq!(
                actual.rows.len(),
                1,
                "one actual-ID tool row, path={path}"
            );
            assert_eq!(
                child.conversation.activities["running-real"],
                normal.activities["running-real"]
            );
            let messages::presentation::DisplayBody::Information(actual_info) =
                &actual.rows[0].body
            else {
                panic!("tool disclosure")
            };
            let messages::presentation::DisplayBody::Information(expected_info) =
                &expected.rows[0].body
            else {
                panic!("normal tool disclosure")
            };
            assert_eq!(
                actual_info.state, expected_info.state,
                "normal Running state"
            );
            assert_eq!(
                actual_info.state,
                Some(octarium_domain::ActivityState::Running)
            );
            // Provenance differs: observed live rows are not canonical timeline
            // entries. The shared presentation and payload must still match.
            assert_eq!(actual_info.sections[0].kind, expected_info.sections[0].kind);
            assert_eq!(actual_info.sections[0].contents, expected_info.sections[0].contents);
            assert_eq!(actual_info.sections.len(), 2, "path={path}, sections={:?}", actual_info.sections);
            assert_eq!(
                actual_info.sections[1].kind,
                messages::presentation::SectionKind::Output
            );
            assert_eq!(
                actual_info.sections[1].contents[0].text.as_ref(),
                "complete partial output"
            );
            assert_eq!(
                child.conversation.activities["running-real"].latest,
                Some(partial.clone())
            );
        }
    });
}

#[gpui_kit::test]
fn child_token_updates_do_not_replay_or_copy_canonical_history(cx: &mut TestAppContext) {
    let batch = octarium_pi::history::entry::decode_history_batch(
        json!({"leafId":"original", "entries":[
            {"type":"message","id":"original","parentId":null,"message":{"role":"assistant","content":"large history ".repeat(20000)}}
        ]}),
    );
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        let mut retained = None;
        let mut row_key = None;
        for sequence in 0..20 {
            let live: Vec<
                octarium_domain::session::subagents::observation::ObservationStreamMessage,
            > = decode_evidence(json!([{
                "key":"actual-message:0","blockOffset":0,"role":"assistant","kind":"text",
                "text":format!("live {sequence}"),"phase":"streaming"
            }]))
            .unwrap();
            child.update(cx, |view, cx| {
                view.sync_with_live(
                    "exact".into(),
                    sequence.to_string(),
                    &batch,
                    &live,
                    SupportedLocale::EnUs,
                    cx,
                )
            });
            let view = child.read(cx);
            assert_eq!(view.history_replays, 1);
            assert_eq!(
                view.conversation.timeline.len(),
                1,
                "temporary messages never enter canonical history"
            );
            let entry = &view.conversation.history_entries[0];
            let pointer = std::ptr::from_ref(&**entry);
            assert_eq!(
                *retained.get_or_insert(pointer),
                pointer,
                "canonical metadata stays shared"
            );
            let rows = view.transcript.presentation.borrow();
            assert_eq!(rows.rows.len(), 2);
            assert_eq!(*row_key.get_or_insert(rows.rows[1].key), rows.rows[1].key);
        }
    });
}

#[gpui_kit::test]
fn producer_message_slots_preserve_the_main_conversation_bubble_structure(cx: &mut TestAppContext) {
    let live: Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage> = decode_evidence(json!([
        {"key":"user:0","messageKey":"user","blockOffset":0,"role":"user","kind":"text","text":"task","content":[{"type":"text","text":"task"}],"phase":"complete"},
        {"key":"user:1","messageKey":"user","blockOffset":1,"role":"user","kind":"text","text":"image","content":[{"type":"image","mimeType":"image/png","data":"AAAA"}],"phase":"complete"},
        {"key":"assistant:0","messageKey":"assistant","blockOffset":0,"role":"assistant","kind":"text","text":"reason","content":[{"type":"thinking","thinking":"reason"}],"phase":"streaming"},
        {"key":"assistant:1","messageKey":"assistant","blockOffset":1,"role":"assistant","kind":"text","text":"answer","content":[{"type":"text","text":"answer"}],"phase":"streaming"}
    ])).unwrap();
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |view, cx| {
            view.sync_with_live(
                "exact".into(),
                "first".into(),
                &HistoryBatch {
                    entries: vec![],
                    leaf_id: None,
                    usage: None,
                    hooks: vec![],
                    hook_retention: None,
                },
                &live,
                SupportedLocale::EnUs,
                cx,
            )
        });
        let child = child.read(cx);
        let actual = child.transcript.presentation.borrow();
        assert_eq!(actual.rows.len(), 3, "one user bubble, thinking, answer");
        let messages::presentation::DisplayBody::Prose { blocks, .. } = &actual.rows[0].body else {
            panic!("user bubble")
        };
        assert_eq!(blocks.len(), 2, "text and image stay in the same message");
        let mut normal = ConversationState::default();
        for (role, content) in [
            (
                "user",
                serde_json::to_value(live[0].content.as_ref().unwrap()).unwrap(),
            ),
            (
                "assistant",
                serde_json::to_value(live[1].content.as_ref().unwrap()).unwrap(),
            ),
        ] {
            normal.apply(octarium_domain::session::event::SessionEvent::MessageEnd {
                message: octarium_pi::protocol::normalize_message(
                    json!({"role":role,"content":content}),
                ),
            });
        }
        let mut expected = messages::presentation::Presentation::default();
        expected.update_read(
            TranscriptRead::new(
                &normal.timeline,
                None,
                false,
                &normal.phase,
                &normal.activities,
                TranscriptRevision::Canonical(1),
                TranscriptRevision::NoStream,
                None,
                None,
                &[],
                None,
            ),
            |_, _| true,
        );
        for (actual, expected) in actual.rows.iter().zip(&expected.rows) {
            let mut expected = expected.body.clone();
            if let messages::presentation::DisplayBody::Information(info) = &mut expected {
                for section in &mut info.sections {
                    for source in &mut section.sources {
                        source.timeline_index = None;
                    }
                }
            }
            assert_eq!(actual.body, expected);
        }
    });
}

#[gpui_kit::test]
fn committed_hidden_and_context_only_records_never_reappear_as_live_messages(
    cx: &mut TestAppContext,
) {
    let batch = octarium_pi::history::entry::decode_history_batch(json!({
        "leafId":"context","entries":[
            {"type":"custom_message","id":"hidden","parentId":null,"customType":"observer-private","display":false,"content":"private source"},
            {"type":"context_edit","id":"context","parentId":"hidden","targetId":"hidden","replacement":null}
        ]
    }));
    let live: Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage> = decode_evidence(json!([
        {"key":"hidden:0","messageKey":"hidden","blockOffset":0,"role":"assistant","kind":"text","text":"private source","phase":"complete","canonicalId":"hidden"},
        {"key":"context:0","messageKey":"context","blockOffset":0,"role":"assistant","kind":"text","text":"not a transcript message","phase":"complete","canonicalId":"context"}
    ])).unwrap();
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |view, cx| {
            view.sync_with_live(
                "exact".into(),
                "first".into(),
                &batch,
                &live,
                SupportedLocale::EnUs,
                cx,
            )
        });
        let view = child.read(cx);
        assert_eq!(view.conversation.history_entries.len(), 2);
        assert!(view.conversation.timeline.is_empty());
        assert_eq!(view.conversation.hidden_history_entries.len(), 2);
        assert!(
            view.live.is_empty(),
            "committed hidden evidence is not a live fallback"
        );
        assert!(view.transcript.presentation.borrow().rows.is_empty());
    });
}

#[gpui_kit::test]
fn child_original_tool_envelopes_match_main_session_sections_and_metadata(cx: &mut TestAppContext) {
    let call = json!({"role":"assistant","content":[{"type":"toolCall","id":"actual-tool","name":"read","arguments":{"path":"src/example.rs"}}]});
    let result = json!({"role":"toolResult","toolCallId":"actual-tool","toolName":"read","content":[{"type":"text","text":"original output"}],"details":{"lines":7,"metadata":{"source":"actual"}},"durationMs":1240,"isError":false,"futureMeta":{"keep":true}});
    let evidence:Vec<octarium_domain::session::subagents::InspectionMessage>=decode_evidence(json!([
        {"role":"assistant","kind":"toolCall","toolCallId":"actual-tool","name":"read","text":"{}","content":call["content"],"rawMessage":call,"phase":"complete"},
        {"role":"toolResult","kind":"toolResult","toolCallId":"actual-tool","name":"read","text":"original output","content":result["content"],"isError":false,"rawMessage":result,"phase":"complete"}
    ])).unwrap();
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |view, cx| {
            view.sync_messages(
                "child".into(),
                &evidence,
                &crate::stream::messages_evidence(&evidence),
                SupportedLocale::EnUs,
                cx,
            )
        });
        let mut main = ConversationState::default();
        for raw in [call, result.clone()] {
            main.apply(octarium_domain::session::event::SessionEvent::MessageEnd {
                message: octarium_pi::protocol::normalize_message(raw),
            });
        }
        let mut expected = messages::presentation::Presentation::default();
        expected.update_read(
            TranscriptRead::new(
                &main.timeline,
                None,
                false,
                &main.phase,
                &main.activities,
                TranscriptRevision::Canonical(1),
                TranscriptRevision::NoStream,
                None,
                None,
                &[],
                None,
            ),
            |_, _| true,
        );
        let view = child.read(cx);
        assert_eq!(
            view.conversation.timeline, main.timeline,
            "child must retain the same original envelopes as main session"
        );
        assert_eq!(
            view.transcript.presentation.borrow().rows,
            expected.rows,
            "same call/result sections and metadata"
        );
    });
}

#[gpui_kit::test]
fn observed_tool_progress_uses_main_event_path_without_an_extra_source_section(
    cx: &mut TestAppContext,
) {
    use octarium_pi::protocol::{DecodedRecord, decode_record};
    let call = json!({"role":"assistant","content":[{"type":"toolCall","id":"progress","name":"read","arguments":{"path":"src/file.rs"}}]});
    let update = json!({"type":"tool_execution_update","toolCallId":"progress","toolName":"read","partialResult":{"content":[{"type":"text","text":"partial"}],"details":{"lines":3},"unknown":{"preserve":true}}});
    let live:Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage>=decode_evidence(json!([
        {"key":"call:0","messageKey":"call","blockOffset":0,"role":"assistant","kind":"toolCall","name":"read","toolCallId":"progress","text":"{}","content":call["content"],"rawMessage":call,"phase":"complete"},
        {"key":"tool-progress","role":"toolResult","kind":"toolResult","name":"read","toolCallId":"progress","text":"partial","content":update["partialResult"]["content"],"toolEvent":update,"phase":"streaming"}
    ])).unwrap();
    cx.update(|cx|{
        let child=cx.new(ChildTranscript::new);
        child.update(cx,|view,cx|view.sync_with_live("exact".into(),"first".into(),&HistoryBatch { entries: vec![], leaf_id: None, usage: None, hooks: vec![], hook_retention: None },&live,SupportedLocale::EnUs,cx));
        let mut main=ConversationState::default();
        for raw in [json!({"type":"message_end","message":call}),json!({"type":"tool_execution_start","toolCallId":"progress","toolName":"read","args":{"path":"src/file.rs"}}),update.clone()] {
            let DecodedRecord::Event(event)=decode_record(raw) else {panic!("event")};
            for event in octarium_pi::tools::events((*event).into()) { main.apply(event); }
        }
        let mut expected=messages::presentation::Presentation::default();
        expected.update_read(TranscriptRead::new(&main.timeline,None,false,&main.phase,&main.activities,TranscriptRevision::Canonical(1),TranscriptRevision::NoStream,None,None,&[],None),|_,_|true);
        let view=child.read(cx);let actual=view.transcript.presentation.borrow();
        assert_eq!(view.conversation.activities["progress"],main.activities["progress"],"original partial result including metadata");
        assert_eq!(actual.rows.len(),expected.rows.len());
        let mut body=expected.rows[0].body.clone();
        if let messages::presentation::DisplayBody::Information(info)=&mut body {
            for section in &mut info.sections {for source in &mut section.sources {source.timeline_index=None;}}
        }
        assert_eq!(actual.rows[0].body,body,"progress has exactly the main session sections");
    });
}

#[gpui_kit::test]
fn observed_tool_end_and_canonical_commit_preserve_main_payload_and_duration(
    cx: &mut TestAppContext,
) {
    let call = json!({"role":"assistant","content":[{"type":"toolCall","id":"finish","name":"read","arguments":{"path":"src/file.rs"}}]});
    let result = json!({"content":[{"type":"text","text":"final output"}],"details":{"lines":7},"future":{"keep":true},"durationMs":9999});
    let event = json!({"type":"tool_execution_end","toolCallId":"finish","toolName":"read","result":result,"isError":true,"durationMs":1240});
    let mut final_message = result.clone();
    for (key, value) in [
        ("role", json!("toolResult")),
        ("toolCallId", json!("finish")),
        ("toolName", json!("read")),
        ("isError", json!(true)),
        ("durationMs", json!(1240)),
    ] {
        final_message[key] = value;
    }
    let live:Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage>=decode_evidence(json!([
        {"key":"call:0","messageKey":"call","blockOffset":0,"role":"assistant","kind":"toolCall","name":"read","toolCallId":"finish","text":"{}","content":call["content"],"rawMessage":call,"phase":"complete"},
        {"key":"tool-finish","role":"toolResult","kind":"toolResult","name":"read","toolCallId":"finish","text":"final output","content":result["content"],"toolEvent":event,"phase":"complete","isError":true}
    ])).unwrap();
    cx.update(|cx| {
        let child=cx.new(ChildTranscript::new);
        child.update(cx,|view,cx|view.sync_with_live("exact".into(),"end".into(),&HistoryBatch { entries: vec![], leaf_id: None, usage: None, hooks: vec![], hook_retention: None },&live,SupportedLocale::EnUs,cx));
        let mut main=ConversationState::default();
        for raw in [json!({"type":"message_end","message":call}),json!({"type":"tool_execution_start","toolCallId":"finish","toolName":"read","args":{"path":"src/file.rs"}}),event,json!({"type":"message_end","message":final_message})] {
            let octarium_pi::protocol::DecodedRecord::Event(event)=octarium_pi::protocol::decode_record(raw) else {panic!("event")};
            for event in octarium_pi::tools::events((*event).into()) { main.apply(event); }
        }
        let mut expected=messages::presentation::Presentation::default();
        expected.update_read(TranscriptRead::new(&main.timeline,None,false,&main.phase,&main.activities,TranscriptRevision::Canonical(1),TranscriptRevision::NoStream,None,None,&[],None),|_,_|true);
        let mut expected_body=expected.rows[0].body.clone();
        if let messages::presentation::DisplayBody::Information(info)=&mut expected_body {
            for section in &mut info.sections {for source in &mut section.sources {source.timeline_index=None;}}
        }
        let key={let view=child.read(cx);let presentation=view.transcript.presentation.borrow();assert_eq!(presentation.rows[0].body,expected_body);presentation.rows[0].key};
        let batch=octarium_pi::history::entry::decode_history_batch(json!({"leafId":"result-record","entries":[
            {"type":"message","id":"call-record","parentId":null,"message":call},
            {"type":"message","id":"result-record","parentId":"call-record","message":final_message}
        ]}));
        let receipts:Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage>=decode_evidence(json!([
            {"key":"call:0","messageKey":"call","blockOffset":0,"role":"assistant","kind":"toolCall","name":"read","toolCallId":"finish","text":"{}","content":call["content"],"rawMessage":call,"phase":"complete","canonicalId":"call-record"},
            {"key":"result:0","messageKey":"result","blockOffset":0,"role":"toolResult","kind":"toolResult","name":"read","toolCallId":"finish","text":"final output","content":final_message["content"],"rawMessage":final_message,"phase":"complete","canonicalId":"result-record","isError":true}
        ])).unwrap();
        child.update(cx,|view,cx|view.sync_with_live("exact".into(),"committed".into(),&batch,&receipts,SupportedLocale::EnUs,cx));
        let view=child.read(cx);let presentation=view.transcript.presentation.borrow();
        assert_eq!(presentation.rows.len(),1,"one tool after commit");assert_eq!(presentation.rows[0].key,key,"invocation disclosure survives commit");
        let messages::presentation::DisplayBody::Information(info)=&presentation.rows[0].body else {panic!("tool")};
        assert_eq!(info.execution_duration,Some(std::time::Duration::from_millis(1240)));
        assert!(info.sections.iter().flat_map(|section| &section.contents).any(|content|content.text.contains("keep")),"real unknown metadata remains inspectable");
    });
}

#[gpui_kit::test]
fn exact_delegated_task_stays_visible_with_inherited_and_steering_turns(cx: &mut TestAppContext) {
    let batch = octarium_pi::history::entry::decode_history_batch(
        json!({"leafId":"steer","entries":[
            {"type":"message","id":"parent","parentId":null,"message":{"role":"user","content":"inherited parent"}},
            {"type":"message","id":"task","parentId":"parent","message":{"role":"user","content":"Task: large delegated wrapper and output instructions"}},
            {"type":"message","id":"answer","parentId":"task","message":{"role":"assistant","content":"answer"}},
            {"type":"message","id":"steer","parentId":"answer","message":{"role":"user","content":"keep later steering"}}
        ]}),
    );
    cx.update(|cx| {
        let child = cx.new(ChildTranscript::new);
        child.update(cx, |view, cx| {
            view.sync_observation(
                "exact".into(),
                "first".into(),
                "history-with-task",
                &batch,
                &[],
                Some("task"),
                SupportedLocale::EnUs,
                cx,
            )
        });
        let view = child.read(cx);
        assert_eq!(
            view.conversation.history_entries.len(),
            4,
            "raw task entry stays in canonical history for Copy/audit"
        );
        assert_eq!(view.conversation.timeline.len(), 4);
        let ids: Vec<_> = view
            .conversation
            .timeline
            .iter()
            .filter_map(|item| match item {
                octarium_domain::TimelineItem::HistoryMessage(message) => {
                    message.source_entry_id.as_deref()
                }
                _ => None,
            })
            .collect();
        assert_eq!(ids, vec!["parent", "task", "answer", "steer"]);
        let presentation = view.transcript.presentation.borrow();
        assert!(presentation.rows.iter().any(|row| matches!(&row.body,
            messages::presentation::DisplayBody::Prose { role: octarium_domain::session::message::MessageRole::User, blocks }
                if blocks.iter().any(|block| block.text.as_deref() == Some("Task: large delegated wrapper and output instructions"))
        )), "delegated prompt must render as the same user message as main sessions");
    });
}

trait EvidenceFixture: serde::de::DeserializeOwned {
    fn normalize(&mut self);
}
impl EvidenceFixture for octarium_domain::session::subagents::InspectionMessage {
    fn normalize(&mut self) {
        octarium_pi::agent::child::normalize_child_message(self);
    }
}
impl EvidenceFixture for Vec<octarium_domain::session::subagents::InspectionMessage> {
    fn normalize(&mut self) {
        for message in self {
            octarium_pi::agent::child::normalize_child_message(message);
        }
    }
}
impl EvidenceFixture
    for Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage>
{
    fn normalize(&mut self) {
        octarium_pi::agent::child::normalize_stream_messages(self);
    }
}
fn decode_evidence<T: EvidenceFixture>(value: serde_json::Value) -> serde_json::Result<T> {
    let mut evidence: T = serde_json::from_value(value)?;
    evidence.normalize();
    Ok(evidence)
}

#[test]
fn raw_child_envelopes_do_not_override_normalized_message_or_execution_facts() {
    let mut evidence: octarium_domain::session::subagents::InspectionMessage = decode_evidence(json!({
        "role":"assistant", "kind":"toolCall", "text":"{}", "name":"read", "toolCallId":"real-call",
        "content":[{"type":"text","text":"typed original"},{"type":"toolCall","id":"real-call","name":"read","arguments":{"path":"original.rs"}}]
    })).unwrap();
    evidence.raw_message = Some(json!({"role":"user","content":"raw impostor"}));
    evidence.tool_event = Some(
        json!({"type":"tool_execution_end","toolCallId":"foreign-call","toolName":"bash","result":{"content":[{"type":"text","text":"foreign"}]},"isError":true}),
    );
    let mut conversation = ConversationState::default();
    apply_evidence(&mut conversation, &evidence);
    assert!(conversation.activities.contains_key("real-call"));
    assert!(!conversation.activities.contains_key("foreign-call"));
    assert!(
        matches!(&conversation.timeline[0], octarium_domain::TimelineItem::Message(message) if message.plain_text() == "typed original\nTool: read")
    );
    evidence.normalized = None;
    let mut unnormalized = ConversationState::default();
    apply_evidence(&mut unnormalized, &evidence);
    assert!(unnormalized.timeline.is_empty());
    assert!(unnormalized.activities.is_empty());
}
