use super::*;
use gpui_kit::{TestAppContext, component::Root, test::TestWindowExt as _};
use serde_json::json;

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
        minipi_ui_theme::register_themes(cx);
        minipi_component::selection::register(cx);
    });
    let entries = json!([{"type":"message","id":"assistant-original","parentId":null,"message":{"role":"assistant","content":[{"type":"thinking","thinking":"original reasoning"},{"type":"text","text":"**Answer**\n\n```rust\nlet x = 1;\n```"}]}}]);
    let batch = minipi_pi::history::entry::decode_history_batch(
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
    let batch = minipi_pi::history::entry::decode_history_batch(json!({"leafId":"f","entries":[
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
fn canonical_child_retains_paused_viewport_after_tail_refresh(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
        minipi_component::selection::register(cx);
    });
    let entries = (0..80).map(|i| json!({"type":"message","id":format!("m{i}"),"parentId":if i == 0 { serde_json::Value::Null } else { json!(format!("m{}",i-1)) },"message":{"role":"user","content":format!("message {i}\n\nretained reading position")}})).collect::<Vec<_>>();
    let batch =
        minipi_pi::history::entry::decode_history_batch(json!({"entries":entries,"leafId":"m79"}));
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
    let refreshed = minipi_pi::history::entry::decode_history_batch(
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
        minipi_pi::history::entry::decode_history_batch(json!({"entries":entries,"leafId":"b"}));
    let selected = minipi_pi::history::entry::decode_history_batch(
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
    let batch = minipi_pi::history::entry::decode_history_batch(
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
        broken.entries[1].meta.raw["id"] = json!("entry-0");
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
