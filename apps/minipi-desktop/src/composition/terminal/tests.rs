use std::time::Duration;

use super::*;
#[test]
fn adapter_shutdown_waits_for_real_pty_cleanup() {
    let root = std::env::current_dir().unwrap();
    let runtime = LocalTerminalFactory.spawn(&root).unwrap();
    runtime
        .resize(TerminalSize {
            rows: 30,
            columns: 100,
            ..TerminalSize::default()
        })
        .unwrap();
    let resize_deadline = Instant::now() + Duration::from_secs(5);
    let dimensions = loop {
        let dimensions = runtime.with_term(|term| {
            use alacritty_terminal::grid::Dimensions;
            (term.screen_lines(), term.columns())
        });
        if dimensions == (30, 100) || Instant::now() >= resize_deadline {
            break dimensions;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    runtime.request_shutdown();
    runtime
        .shutdown_until(Instant::now() + Duration::from_secs(5))
        .unwrap();
    assert!(runtime.cleanup_finished());
    assert_eq!(dimensions, (30, 100));
}
