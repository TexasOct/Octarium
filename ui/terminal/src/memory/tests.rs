use alacritty_terminal::{event::VoidListener, term::Config, vte::ansi::Processor};

use super::*;

#[test]
fn registration_and_snapshot_follow_captured_opt_in_without_mutating_environment() {
    let controller = register();
    let display = register_display(true);
    assert_eq!(controller.is_some(), enabled());
    assert_eq!(display.is_some(), enabled());
    assert_eq!(snapshot().is_some(), enabled());
    if let Some(display) = display {
        let weak = Arc::downgrade(&display);
        assert!(display.lock_or_recover().native);
        drop(display);
        assert!(
            weak.upgrade().is_none(),
            "registry never owns display custody"
        );
    }
    if let Some(controller) = controller {
        let weak = Arc::downgrade(&controller);
        drop(controller);
        assert!(
            weak.upgrade().is_none(),
            "registry never owns controller custody"
        );
    }
}

#[test]
fn grid_measurement_is_public_logical_size_not_heap_or_inactive_capacity() {
    let size = crate::runtime::TerminalSize {
        rows: 3,
        columns: 8,
        ..Default::default()
    };
    let mut term = Term::new(Config::default(), &size, VoidListener);
    let mut parser: Processor = Processor::new();
    parser.advance(&mut term, b"0\r\n1\r\n2\r\n3\r\n4");
    let stats = GridMemory::of(&term);
    assert_eq!((stats.rows, stats.columns, stats.history_rows), (3, 8, 2));
    assert_eq!(
        stats.logical_cell_bytes_estimate,
        5 * 8 * std::mem::size_of::<Cell>()
    );
    assert!(!format!("{stats:?}").contains("01234"));
}
