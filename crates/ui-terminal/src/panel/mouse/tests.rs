use super::*;

#[test]
fn reports_sgr_press_drag_release_and_wheel_with_modifiers() {
    let mode = TermMode::MOUSE_DRAG | TermMode::SGR_MOUSE;
    let cell = Cell { column: 3, row: 2 };
    let modifiers = Modifiers {
        alt: true,
        control: true,
        ..Default::default()
    };
    assert_eq!(
        report(mode, cell, 0, false, modifiers).unwrap(),
        b"\x1b[<24;4;3M"
    );
    assert_eq!(
        report(mode, cell, 32, false, Modifiers::default()).unwrap(),
        b"\x1b[<32;4;3M"
    );
    assert_eq!(
        report(mode, cell, 2, true, Modifiers::default()).unwrap(),
        b"\x1b[<2;4;3m"
    );
    assert_eq!(
        report(mode, cell, 65, false, modifiers).unwrap(),
        b"\x1b[<89;4;3M"
    );
}

#[test]
fn legacy_and_utf8_reports_have_protocol_coordinate_limits() {
    let cell = Cell {
        column: 222,
        row: 222,
    };
    assert_eq!(
        report(TermMode::empty(), cell, 0, false, Modifiers::default()).unwrap(),
        [27, 91, 77, 32, 255, 255]
    );
    assert!(
        report(
            TermMode::empty(),
            Cell {
                column: 223,
                row: 0
            },
            0,
            false,
            Modifiers::default()
        )
        .is_none()
    );
    assert_eq!(
        report(
            TermMode::empty(),
            Cell { column: 0, row: 0 },
            2,
            true,
            Modifiers::default()
        )
        .unwrap(),
        b"\x1b[M#!!"
    );
    assert_eq!(
        report(TermMode::UTF8_MOUSE, cell, 0, false, Modifiers::default()).unwrap(),
        "\x1b[M ÿÿ".as_bytes()
    );
    assert!(
        report(
            TermMode::UTF8_MOUSE,
            Cell {
                column: 2015,
                row: 0
            },
            0,
            false,
            Modifiers::default()
        )
        .is_none()
    );
    assert!(
        report(
            TermMode::SGR_MOUSE,
            Cell {
                column: 999,
                row: 999
            },
            0,
            false,
            Modifiers::default()
        )
        .is_some()
    );
}
