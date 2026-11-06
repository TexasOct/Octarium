use gpui_kit::{
    Entity, Modifiers, MouseDownEvent, MouseUpEvent, ScrollDelta, ScrollEvent, VisualTestContext,
    point, test::TestWindowExt as _,
};

use super::*;

type Panel = TerminalPanel<Fixture>;

fn mount<'a>(
    cx: &'a mut TestAppContext,
    escapes: &[u8],
) -> (Entity<Panel>, Arc<Fixture>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let runtime = Arc::new(Fixture::new());
    let supplied = runtime.clone();
    let (panel, cx) = cx.add_window_view(move |window, cx| {
        TerminalPanel::new(
            WorkspaceTerminalId::new(),
            PathBuf::from("/"),
            Factory(supplied),
            window,
            cx,
        )
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    runtime.with_term(|term| {
        let mut parser: alacritty_terminal::vte::ansi::Processor = Default::default();
        parser.advance(term, escapes);
    });
    assert!(panel.read_with(cx, |panel, _| panel.runtime.is_some()));
    (panel, runtime, cx)
}

fn cell(
    panel: &Entity<Panel>,
    cx: &mut VisualTestContext,
    column: f32,
    row: f32,
) -> gpui_kit::Point<gpui_kit::Pixels> {
    panel.read_with(cx, |panel, _| {
        panel.bounds.origin
            + point(
                panel.cell_width * (column + 0.5),
                panel.cell_height * (row + 0.5),
            )
    })
}

fn wheel(
    cx: &mut VisualTestContext,
    position: gpui_kit::Point<gpui_kit::Pixels>,
    delta: ScrollDelta,
    modifiers: Modifiers,
) {
    cx.simulate_mouse_move(position, None, modifiers);
    cx.simulate_event(ScrollEvent {
        position,
        delta,
        modifiers,
        ..Default::default()
    });
}

#[gpui_kit::test]
fn native_tui_wheel_uses_pointer_coordinates_instead_of_composer_arrow_keys(
    cx: &mut TestAppContext,
) {
    let (panel, runtime, cx) = mount(cx, b"\x1b[?1049h\x1b[?1002h\x1b[?1006h");
    let transcript = cell(&panel, cx, 3., 2.);
    wheel(
        cx,
        transcript,
        ScrollDelta::Lines(point(0., 1.)),
        Modifiers::default(),
    );
    assert_eq!(
        runtime.writes(),
        [b"\x1b[<64;4;3M".to_vec()],
        "wheel targets the transcript cell, never sends Up to the focused composer"
    );
    let composer = cell(&panel, cx, 6., 15.);
    wheel(
        cx,
        composer,
        ScrollDelta::Lines(point(0., -1.)),
        Modifiers {
            control: true,
            ..Default::default()
        },
    );
    assert_eq!(runtime.writes()[1], b"\x1b[<81;7;16M");
}

#[gpui_kit::test]
fn native_drag_reports_press_cell_motion_and_release_even_outside(cx: &mut TestAppContext) {
    let (panel, runtime, cx) = mount(cx, b"\x1b[?1049h\x1b[?1002h\x1b[?1006h");
    let start = cell(&panel, cx, 3., 2.);
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.simulate_event(MouseDownEvent {
        position: start,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    cx.simulate_mouse_move(start, Some(MouseButton::Left), Modifiers::default());
    let next = cell(&panel, cx, 4., 3.);
    cx.simulate_mouse_move(next, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_event(MouseUpEvent {
        position: next,
        button: MouseButton::Left,
        ..Default::default()
    });
    assert_eq!(
        runtime.writes(),
        [
            b"\x1b[<0;4;3M".to_vec(),
            b"\x1b[<32;5;4M".to_vec(),
            b"\x1b[<0;5;4m".to_vec()
        ]
    );
    assert!(runtime.with_term(|term| term.selection.is_none()));
    cx.simulate_event(MouseDownEvent {
        position: start,
        button: MouseButton::Right,
        click_count: 1,
        ..Default::default()
    });
    let outside = point(px(-10.), px(-10.));
    cx.simulate_mouse_move(outside, Some(MouseButton::Right), Modifiers::default());
    cx.simulate_event(MouseUpEvent {
        position: outside,
        button: MouseButton::Right,
        ..Default::default()
    });
    assert_eq!(runtime.writes().last().unwrap(), b"\x1b[<2;1;1m");
    let written = runtime.writes().len();
    cx.simulate_mouse_move(next, None, Modifiers::default());
    assert_eq!(
        runtime.writes().len(),
        written,
        "release outside ends the native drag"
    );
}

#[gpui_kit::test]
fn tracking_modes_distinguish_click_drag_and_all_motion(cx: &mut TestAppContext) {
    let (panel, runtime, cx) = mount(cx, b"\x1b[?1000h\x1b[?1006h");
    let start = cell(&panel, cx, 1., 1.);
    let next = cell(&panel, cx, 2., 1.);
    cx.simulate_mouse_move(start, None, Modifiers::default());
    assert!(
        runtime.writes().is_empty(),
        "click tracking does not report hovering"
    );
    cx.simulate_event(MouseDownEvent {
        position: start,
        button: MouseButton::Middle,
        click_count: 1,
        ..Default::default()
    });
    cx.simulate_mouse_move(next, Some(MouseButton::Middle), Modifiers::default());
    cx.simulate_event(MouseUpEvent {
        position: next,
        button: MouseButton::Middle,
        ..Default::default()
    });
    assert_eq!(
        runtime.writes(),
        [b"\x1b[<1;2;2M".to_vec(), b"\x1b[<1;3;2m".to_vec()],
        "click tracking does not report dragging"
    );
    runtime.with_term(|term| {
        let mut parser: alacritty_terminal::vte::ansi::Processor = Default::default();
        parser.advance(term, b"\x1b[?1003h");
    });
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.simulate_mouse_move(start, None, Modifiers::default());
    assert_eq!(
        runtime.writes().len(),
        3,
        "same-cell motion is deduplicated"
    );
    assert_eq!(runtime.writes()[2], b"\x1b[<35;2;2M");
    runtime.with_term(|term| {
        let mut parser: alacritty_terminal::vte::ansi::Processor = Default::default();
        parser.advance(term, b"\x1b[?1003l");
    });
    cx.simulate_mouse_move(next, None, Modifiers::default());
    assert_eq!(
        runtime.writes().len(),
        3,
        "disabling tracking restores local input"
    );
}

#[gpui_kit::test]
fn shift_keeps_local_selection_and_does_not_leak_to_native_mouse(cx: &mut TestAppContext) {
    let (panel, runtime, cx) = mount(cx, b"\x1b[?1049h\x1b[?1003h\x1b[?1006h");
    let start = cell(&panel, cx, 1., 1.);
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    cx.simulate_mouse_move(start, None, shift);
    cx.simulate_event(MouseDownEvent {
        position: start,
        button: MouseButton::Left,
        modifiers: shift,
        click_count: 1,
        ..Default::default()
    });
    let end = cell(&panel, cx, 7., 2.);
    cx.simulate_mouse_move(end, Some(MouseButton::Left), shift);
    cx.simulate_event(MouseUpEvent {
        position: end,
        button: MouseButton::Left,
        modifiers: shift,
        ..Default::default()
    });
    wheel(cx, end, ScrollDelta::Lines(point(0., 1.)), shift);
    assert!(runtime.writes().is_empty());
    assert!(runtime.with_term(|term| {
        term.selection
            .as_ref()
            .is_some_and(|selection| !selection.is_empty())
    }));
}

#[gpui_kit::test]
fn wheel_fallback_and_fractional_trackpad_input_preserve_terminal_behavior(
    cx: &mut TestAppContext,
) {
    let (panel, runtime, cx) = mount(cx, b"\x1b[?1049h\x1b[?1h");
    let position = cell(&panel, cx, 2., 2.);
    wheel(
        cx,
        position,
        ScrollDelta::Lines(point(0., 1.)),
        Modifiers::default(),
    );
    assert_eq!(
        runtime.writes(),
        [b"\x1bOA".to_vec()],
        "alternate-scroll fallback respects application cursor mode"
    );
    runtime.with_term(|term| {
        let mut parser: alacritty_terminal::vte::ansi::Processor = Default::default();
        parser.advance(term, b"\x1b[?1000h\x1b[?1006h");
    });
    let height = panel.read_with(cx, |panel, _| panel.cell_height);
    for _ in 0..3 {
        wheel(
            cx,
            position,
            ScrollDelta::Pixels(point(px(0.), height * 0.25)),
            Modifiers::default(),
        );
    }
    assert_eq!(
        runtime.writes().len(),
        1,
        "sub-cell deltas do not become a whole arrow or wheel tick each"
    );
    wheel(
        cx,
        position,
        ScrollDelta::Pixels(point(px(0.), height * 0.25)),
        Modifiers::default(),
    );
    assert_eq!(runtime.writes()[1], b"\x1b[<64;3;3M");
    wheel(
        cx,
        position,
        ScrollDelta::Lines(point(-1., 0.)),
        Modifiers::default(),
    );
    assert_eq!(runtime.writes()[2], b"\x1b[<67;3;3M");
}

#[gpui_kit::test]
fn wheel_bursts_batch_transport_and_do_not_repaint_before_native_output(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (panel, runtime, cx) = mount(cx, b"\x1b[?1049h\x1b[?1002h\x1b[?1006h");
    let notifications = Arc::new(AtomicUsize::new(0));
    let observed = notifications.clone();
    let _subscription = cx.update(|_, cx| {
        cx.observe(&panel, move |_, _| {
            observed.fetch_add(1, Ordering::SeqCst);
        })
    });
    let position = cell(&panel, cx, 3., 2.);
    let height = panel.read_with(cx, |panel, _| panel.cell_height);
    let start = std::time::Instant::now();
    for _ in 0..240 {
        wheel(
            cx,
            position,
            ScrollDelta::Pixels(point(px(0.), height * 0.25)),
            Modifiers::default(),
        );
        cx.run_until_parked();
    }
    let fractional_notifications = notifications.load(Ordering::SeqCst);
    wheel(
        cx,
        position,
        ScrollDelta::Lines(point(0., 20.)),
        Modifiers::default(),
    );
    cx.run_until_parked();
    let writes = runtime.writes();
    let bytes: Vec<_> = writes.iter().flatten().copied().collect();
    eprintln!(
        "scroll burst: 241 events, {} submissions, {} notifications (fractional {}), {:?}",
        writes.len(),
        notifications.load(Ordering::SeqCst),
        fractional_notifications,
        start.elapsed()
    );
    assert_eq!(
        bytes,
        b"\x1b[<64;4;3M".repeat(80),
        "batching preserves every report and its cell"
    );
    assert_eq!(
        writes.len(),
        61,
        "one transport submission per nonempty wheel event, not per tick"
    );
    assert_eq!(
        notifications.load(Ordering::SeqCst),
        0,
        "native input and fractional no-ops do not redraw an unchanged viewport"
    );
    runtime.mark_changed();
    assert!(panel.update(cx, |panel, cx| panel.poll(cx)));
    cx.run_until_parked();
    assert_eq!(
        notifications.load(Ordering::SeqCst),
        1,
        "parsed output still schedules a frame"
    );
    assert!(!panel.update(cx, |panel, cx| panel.poll(cx)));
    cx.run_until_parked();
    assert_eq!(notifications.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn local_scroll_only_repaints_when_the_visible_history_moves(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (panel, runtime, cx) = mount(cx, &b"output\r\n".repeat(100));
    let notifications = Arc::new(AtomicUsize::new(0));
    let observed = notifications.clone();
    let _subscription = cx.update(|_, cx| {
        cx.observe(&panel, move |_, _| {
            observed.fetch_add(1, Ordering::SeqCst);
        })
    });
    let position = cell(&panel, cx, 2., 2.);
    // Already at the bottom: scrolling down cannot change the viewport.
    wheel(
        cx,
        position,
        ScrollDelta::Lines(point(0., -20.)),
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert_eq!(notifications.load(Ordering::SeqCst), 0);
    wheel(
        cx,
        position,
        ScrollDelta::Lines(point(0., 3.)),
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert_eq!(runtime.with_term(|term| term.grid().display_offset()), 3);
    assert_eq!(notifications.load(Ordering::SeqCst), 1);
    wheel(
        cx,
        position,
        ScrollDelta::Lines(point(0., -3.)),
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert_eq!(runtime.with_term(|term| term.grid().display_offset()), 0);
    assert_eq!(notifications.load(Ordering::SeqCst), 2);
    wheel(
        cx,
        position,
        ScrollDelta::Lines(point(0., -1.)),
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert_eq!(notifications.load(Ordering::SeqCst), 2);
    assert!(runtime.writes().is_empty());
}

#[gpui_kit::test]
fn ordinary_scrollback_and_panel_padding_do_not_send_pty_input(cx: &mut TestAppContext) {
    let (panel, runtime, cx) = mount(cx, &b"output\r\n".repeat(100));
    let position = cell(&panel, cx, 2., 2.);
    wheel(
        cx,
        position,
        ScrollDelta::Lines(point(0., 3.)),
        Modifiers::default(),
    );
    assert_eq!(runtime.with_term(|term| term.grid().display_offset()), 3);
    assert!(runtime.writes().is_empty());
    runtime.with_term(|term| {
        let mut parser: alacritty_terminal::vte::ansi::Processor = Default::default();
        parser.advance(term, b"\x1b[?1000h\x1b[?1006h");
    });
    // Root panel includes padding outside the painted grid. It is not a cell.
    let padding = panel.read_with(cx, |panel, _| panel.bounds.origin - point(px(1.), px(1.)));
    wheel(
        cx,
        padding,
        ScrollDelta::Lines(point(0., 1.)),
        Modifiers::default(),
    );
    cx.simulate_event(MouseDownEvent {
        position: padding,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    cx.simulate_event(MouseUpEvent {
        position: padding,
        button: MouseButton::Left,
        ..Default::default()
    });
    assert!(
        runtime.writes().is_empty(),
        "chrome is outside the terminal hit area"
    );
    wheel(
        cx,
        position,
        ScrollDelta::Lines(point(0., 1.)),
        Modifiers::default(),
    );
    assert_eq!(
        runtime.writes(),
        [b"\x1b[<64;3;3M".to_vec()],
        "wire row is independent of the emulator's scrollback offset"
    );
    assert_eq!(
        runtime.with_term(|term| term.grid().display_offset()),
        3,
        "pointer bytes do not jump scrollback to the bottom"
    );
}
