use gpui_kit::{AppContext as _, TestAppContext, component::Root, px, test::TestWindowExt as _};
use minipi_domain::settings::locale::SupportedLocale;
use serde_json::json;

use super::{super::ChildTranscript, CanonicalTestFrame};

#[gpui_kit::test]
fn child_visible_pending_pair_converges_and_wheel_rearms_pairing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
        minipi_component::selection::register(cx);
    });
    let mut entries = (0..80)
        .map(|index| {
            json!({
                "type":"message", "id":format!("m{index}"),
                "parentId":if index == 0 { None } else { Some(format!("m{}",index-1)) },
                "message":{"role":"user", "content":format!("message {index}\nretained reader")}
            })
        })
        .collect::<Vec<_>>();
    entries[0]["message"] = json!({"role":"assistant", "content":[{
        "type":"toolCall", "id":"child-pair", "name":"read", "arguments":{"path":"file"}
    }]});
    let batch = |entries: &Vec<serde_json::Value>| {
        minipi_pi::history::entry::decode_history_batch(json!({"entries":entries,"leafId":"m79"}))
    };
    let initial = batch(&entries);
    let mut owner = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(ChildTranscript::new);
        view.update(cx, |view, cx| {
            view.sync(
                "child".into(),
                "initial".into(),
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
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    // Pause through the real wheel route, not by setting a list offset.
    for _ in 0..40 {
        let viewport = owner.read_with(cx, |view, cx| {
            view.transcript.scroller.read(cx).viewport_bounds()
        });
        cx.simulate_event(gpui_kit::ScrollWheelEvent {
            position: viewport.center(),
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(100_000.))),
            ..Default::default()
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let top = owner.read_with(cx, |view, cx| {
            view.transcript.scroller.read(cx).logical_scroll_top()
        });
        if top.item_ix == 0 && top.offset_in_item == px(0.) {
            break;
        }
    }
    assert_eq!(
        owner.read_with(cx, |view, cx| view
            .transcript
            .scroller
            .read(cx)
            .logical_scroll_top()
            .item_ix),
        0
    );
    for _ in 0..5 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    // Reveal the first action chain through its actual header before result arrival.
    let header = owner.read_with(cx, |view, _| {
        view.transcript.activity_groups.borrow().rows[0]
            .key
            .disclosure()
    });
    cx.update(|window, cx| window.click(format!("{header}-header"), cx));
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    entries[1]["message"] = json!({"role":"toolResult", "toolCallId":"child-pair", "toolName":"read", "content":"final child output"});
    let updated = batch(&entries);
    owner.update(cx, |view, cx| {
        view.sync(
            "child".into(),
            "updated".into(),
            &updated,
            SupportedLocale::EnUs,
            cx,
        )
    });
    for _ in 0..8 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
        });
        cx.run_until_parked();
    }
    assert!(owner.read_with(cx, |view, _| view.transcript.presentation.borrow().pending));
    let before = owner.read_with(cx, |view, _| view.transcript.scheduled_frames);
    for _ in 0..12 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
        });
        cx.run_until_parked();
    }
    assert_eq!(
        owner.read_with(cx, |view, _| view.transcript.scheduled_frames),
        before,
        "a child pending pair must not drive an automatic frame loop"
    );
    let viewport = owner.read_with(cx, |view, cx| {
        view.transcript.scroller.read(cx).viewport_bounds()
    });
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-1200.))),
        ..Default::default()
    });
    for _ in 0..8 {
        // Only actual input/dirty effects may redraw after convergence.
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    }
    owner.read_with(cx, |view, cx| {
        assert!(!view.transcript.presentation.borrow().pending);
        assert!(!view.transcript.scroller.read(cx).is_following_tail());
        let p = view.transcript.presentation.borrow();
        assert_eq!(
            p.source_location(0, 0).unwrap().0,
            p.source_location(1, 0).unwrap().0
        );
    });
}
