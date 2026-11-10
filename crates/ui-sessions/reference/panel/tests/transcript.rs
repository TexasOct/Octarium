use gpui_kit::{
    AppContext as _, Entity, Styled as _, VisualTestContext,
    component::{ActiveTheme as _, dock::Panel as _},
    test::TestWindowExt as _,
};
use octarium_api::commands::SettingsIntent;

use super::{
    ContentBlock, MessageRole, NormalizedMessage, PiEvent, RoutedEvent, RuntimeEvent,
    RuntimeEventKind, RuntimeState, SessionPanel, SessionResource, TestAppContext, TimelineItem,
    TimelineMarker, activate, json, message, paint_revealed as paint, setup, setup_source,
    setup_with_source,
    stream_adapters::{apply_pi_event, normalize_items},
};
use crate::{
    domain::{ConversationPhase, DiagnosticOrigin, StreamingMessage},
    panel::presentation::SectionKind,
    resource::fixture::PresentationSource,
    sessions::SettingsStage,
};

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
fn expanded(
    panel: &Entity<SessionPanel>,
    source: usize,
    block: usize,
    cx: &mut VisualTestContext,
) -> bool {
    let key = key(panel, source, block, cx);
    panel.read_with(cx, |panel, cx| panel.resource.read(cx).is_expanded(&key))
}
fn click(panel: &Entity<SessionPanel>, source: usize, block: usize, cx: &mut VisualTestContext) {
    draw(panel, cx);
    let key = key(panel, source, block, cx);
    if cx.update(|window, _| window.try_find(format!("{key}-header")).is_none()) {
        reveal_child(panel, source, block, cx);
    }
    cx.update(|window, cx| window.click(format!("{key}-header"), cx));
}
fn reveal_full_input(panel: &Entity<SessionPanel>, source: usize, cx: &mut VisualTestContext) {
    let id = key(panel, source, 0, cx);
    let should_open = cx.update(|window, _| {
        window.try_find(format!("{id}-Input")).is_none()
            && window.try_find(format!("{id}-Input-disclosure")).is_some()
    });
    if should_open {
        cx.update(|window, cx| window.click(format!("{id}-Input-disclosure"), cx));
        draw(panel, cx);
    }
}
fn reveal_child(
    panel: &Entity<SessionPanel>,
    source: usize,
    block: usize,
    cx: &mut VisualTestContext,
) {
    panel.update(cx, |panel, cx| {
        let index = panel
            .transcript
            .presentation
            .borrow()
            .source_location(source, block)
            .unwrap()
            .0;
        let groups = panel.transcript.activity_groups.borrow();
        let group = &groups.headers[&groups.parent(index).unwrap()];
        group.scroll.scroll_to(gpui_kit::ListOffset {
            item_ix: index - group.range.start,
            offset_in_item: gpui_kit::px(0.),
        });
        cx.notify();
    });
    draw(panel, cx);
}
fn draw(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
    }
}

#[path = "transcript/cold.rs"]
mod cold;
#[path = "transcript/compaction.rs"]
mod compaction;
mod diagnostics;
#[path = "transcript/entry_appended.rs"]
mod entry_appended;
#[path = "transcript/groups.rs"]
mod groups;
#[path = "transcript/hooks.rs"]
mod hooks;
mod layout;
mod markdown;
mod markers;
#[path = "transcript/payloads.rs"]
mod payloads;
#[path = "transcript/pending.rs"]
mod pending;
mod scroll;
#[path = "transcript/source_duration.rs"]
mod source_duration;
mod stream;
#[path = "transcript/tagged_thinking.rs"]
mod tagged_thinking;
mod tool_rows;
fn call(id: &str, arguments: serde_json::Value) -> TimelineItem {
    let mut message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: id.into(),
            name: "read".into(),
            arguments,
            argument_buffer: String::new(),
        }],
        json!({"role":"assistant"}),
    );
    octarium_pi::tools::annotate(&mut message);
    TimelineItem::Message(message)
}

fn install_source(
    source: &mut PresentationSource,
    resource: &Entity<SessionResource>,
    items: Vec<TimelineItem>,
    cx: &mut VisualTestContext,
) {
    source.resource.conversation_mut().timeline = normalize_items(items);
    source.publish(resource, cx);
    cx.run_until_parked();
}
fn result(id: &str, text: &str) -> TimelineItem {
    let mut m = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text(text.into())],
        json!({"role":"toolResult"}),
    );
    m.tool_call_id = Some(id.into());
    m.tool_name = Some("read".into());
    octarium_pi::tools::annotate(&mut m);
    TimelineItem::Message(m)
}
fn thinking(text: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Thinking(text.into())],
        json!({"role":"assistant"}),
    ))
}

/// One stream diagnostic with an explicit origin. The retry tests build the
/// retryable origin; every other row here is a plain, non-retryable failure.
fn diagnostic(message: impl Into<String>, origin: DiagnosticOrigin) -> TimelineItem {
    TimelineItem::Diagnostic {
        message: message.into(),
        origin,
    }
}
fn theme(appearance: crate::theme::AppearancePreference, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        crate::theme::register_themes(cx);
        crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx);
    });
}

fn wheel(panel: &Entity<SessionPanel>, delta: f32, cx: &mut VisualTestContext) {
    let viewport = panel.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(delta),
        )),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn wheel_to_top(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..40 {
        wheel(panel, 100_000., cx);
        let top = panel.read_with(cx, |p, cx| {
            p.transcript.scroller.read(cx).logical_scroll_top()
        });
        if top.item_ix == 0 && top.offset_in_item == gpui_kit::px(0.) {
            return;
        }
    }
    panic!("real wheel input did not reach the transcript start");
}

fn long_read_fixture(body: &str, path: &str) -> Vec<TimelineItem> {
    let mut items = vec![message("before-a"), message("before-b")];
    items.push(call("long-read", json!({ "path": path })));
    items.push(result("long-read", body));
    items.push(message("after-a"));
    items.push(message("after-b"));
    items
}

fn prepared_output(
    panel: &Entity<SessionPanel>,
    source: usize,
    cx: &VisualTestContext,
) -> octarium_ui_text::TextDocument {
    panel.read_with(cx, |panel, _| {
        let projection = panel.transcript.presentation.borrow();
        let (index, _) = projection.source_location(source, 0).unwrap();
        let super::super::presentation::DisplayBody::Information(info) =
            &projection.rows[index].body
        else {
            panic!("information")
        };
        info.sections
            .iter()
            .find(|section| section.kind == SectionKind::Output)
            .unwrap()
            .contents[0]
            .prepared_document()
            .expect("mounted provider render request")
    })
}

fn selection_recovers_whitespace(cx: &mut TestAppContext, thought: bool) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let original = if thought {
        "# Keep this heading literal\n  first  spaces\n\tsecond \"quote\"\n```rust\n  third [done]\n```"
    } else {
        "  first  spaces\n\tsecond \"quote\"\n  third [done]"
    };
    install_source(
        &mut presentation_source,
        &r,
        vec![TimelineItem::Message(NormalizedMessage::new(
            if thought {
                MessageRole::Assistant
            } else {
                MessageRole::BashExecution
            },
            vec![if thought {
                ContentBlock::Thinking(original.into())
            } else {
                ContentBlock::Text(original.into())
            }],
            if thought {
                json!({"role":"assistant","signature":"hidden"})
            } else {
                json!({"role":"bashExecution"})
            },
        ))],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    click(&p, 0, 0, cx);
    draw(&p, cx);
    let id = key(&p, 0, 0, cx);
    let bounds = cx.update(|w, cx| {
        p.read(cx).composer_focus_handle(cx).focus(w, cx);
        w.within(id)
            .find("session-detail-expanded-content")
            .bounds()
    });
    cx.simulate_mouse_down(
        gpui_kit::point(
            bounds.left() + gpui_kit::px(1.),
            bounds.top() + gpui_kit::px(9.),
        ),
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        gpui_kit::point(
            bounds.right() - gpui_kit::px(1.),
            bounds.bottom() - gpui_kit::px(9.),
        ),
        Some(gpui_kit::MouseButton::Left),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        gpui_kit::point(
            bounds.right() - gpui_kit::px(1.),
            bounds.bottom() - gpui_kit::px(9.),
        ),
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    draw(&p, cx);
    cx.update(|w, cx| {
        assert!(p.read(cx).focus_handle.contains_focused(w, cx));
        assert!(!p.read(cx).composer_focus_handle(cx).is_focused(w));
        assert_eq!(
            gpui_kit::base::TextSelection::selected_text(w, cx),
            original
        )
    });
    cx.simulate_keystrokes("cmd-c");
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some(original.to_owned())
        )
    });
    assert!(expanded(&p, 0, 0, cx));
}

fn scrollbar_restore_race(cx: &mut TestAppContext, drag: bool) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 120);
    presentation_source.resource.conversation_mut().timeline[0] =
        message(&"tall anchor line\n\n".repeat(300));
    presentation_source.publish(&r, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    wheel_to_top(&p, cx);
    draw(&p, cx);
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 0,
                    offset_in_item: gpui_kit::px(70.),
                },
                cx,
            );
        });
    });
    draw(&p, cx);
    let viewport = p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
    let thumb = gpui_kit::point(
        viewport.right() - gpui_kit::px(6.),
        viewport.top() + gpui_kit::px(20.),
    );
    cx.simulate_mouse_move(thumb, None, gpui_kit::Modifiers::default());
    draw(&p, cx);
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .insert(0, diagnostic("inserted", DiagnosticOrigin::Unspecified));
    presentation_source.publish(&r, cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    assert!(p.read_with(cx, |p, _| p.transcript.restore_request.is_some()));
    let (before, epoch, notifications) = p.read_with(cx, |p, cx| {
        let s = p.transcript.scroller.read(cx);
        (
            s.logical_scroll_top(),
            s.navigation(),
            s.scroll_notifications(),
        )
    });
    let target = if drag {
        thumb
    } else {
        gpui_kit::point(thumb.x, viewport.top() + viewport.size.height * 0.3)
    };
    cx.simulate_mouse_down(
        target,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation()),
        epoch + 1
    );
    if drag {
        cx.simulate_mouse_move(
            target + gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(1.)),
            Some(gpui_kit::MouseButton::Left),
            gpui_kit::Modifiers::default(),
        );
    }
    let moved = p.read_with(cx, |p, cx| {
        let s = p.transcript.scroller.read(cx);
        assert!(
            s.navigation() == epoch + if drag { 2 } else { 1 },
            "actual scrollbar input advances before next frame"
        );
        s.logical_scroll_top()
    });
    assert_eq!(
        moved.item_ix, before.item_ix,
        "movement stays in the same tall source row"
    );
    assert_ne!(moved.offset_in_item, before.offset_in_item);
    assert!(moved.offset_in_item > gpui_kit::px(0.));
    let released_at = if drag {
        target + gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(1.))
    } else {
        target
    };
    cx.simulate_mouse_up(
        released_at,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation()),
        epoch + if drag { 3 } else { 1 }
    );
    let released = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    for _ in 0..4 {
        cx.update(|w, cx| w.simulate_next_frame(cx));
        draw(&p, cx);
    }
    p.read_with(cx, |p, cx| {
        assert!(p.transcript.restore_request.is_none());
        let s = p.transcript.scroller.read(cx);
        assert!(
            s.scroll_notifications() > notifications,
            "notified retained scroller consumes the observer flag"
        );
        let actual = s.logical_scroll_top();
        assert_eq!(actual.item_ix, released.item_ix);
        assert_eq!(actual.offset_in_item, released.offset_in_item);
    });
}
