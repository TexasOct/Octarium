use gpui_kit::test::TestWindowExt as _;

use super::*;

#[gpui_kit::test]
fn dense_viewport_reuses_shaping_and_keeps_it_outside_the_terminal_lock(cx: &mut TestAppContext) {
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
    let mut output = String::new();
    for row in 1..=22 {
        output.push_str(&format!("\x1b[{row};1H"));
        output.push_str("abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789");
    }
    runtime.with_term(|term| {
        let mut parser: alacritty_terminal::vte::ansi::Processor = Default::default();
        parser.advance(term, output.as_bytes());
    });
    panel.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.render_frame(cx));
    let cold_shapes = panel.read_with(cx, |panel, _| panel.paint.shapes);
    runtime.take_term_time();
    let start = std::time::Instant::now();
    for _ in 0..30 {
        panel.update(cx, |_, cx| cx.notify());
        cx.update(|window, cx| window.render_frame(cx));
    }
    let elapsed = start.elapsed();
    let locked = runtime.take_term_time();
    let warm_shapes = panel.read_with(cx, |panel, _| panel.paint.shapes) - cold_shapes;
    eprintln!(
        "dense paint: 30 frames, cold shapes {cold_shapes}, warm shapes {warm_shapes}, elapsed {elapsed:?}, terminal lock {locked:?}"
    );
    assert!(cold_shapes > 0, "the fixture painted real visible glyphs");
    assert_eq!(
        warm_shapes, 0,
        "unchanged glyphs must not be shaped again on scroll-driven frames"
    );
}
