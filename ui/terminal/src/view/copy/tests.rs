use alacritty_terminal::vte::ansi::NamedColor;

use super::*;
use crate::view::protocol::{Cursor, Ink, Shape};

fn frame(rows: u16, columns: u16) -> Frame {
    Frame {
        mount: 1,
        sequence: 1,
        generation: 1,
        rows,
        columns,
        offset: 0,
        mode: 0,
        cells: (0..rows)
            .flat_map(|line| {
                (0..columns).map(move |column| Cell {
                    line: i32::from(line),
                    column,
                    text: "x".into(),
                    flags: 0,
                    foreground: Ink::Named(NamedColor::Foreground as u16),
                    background: Ink::Named(NamedColor::Background as u16),
                    underline: None,
                })
            })
            .collect(),
        links: Vec::new(),
        images: Vec::new(),
        cursor: Cursor {
            line: 0,
            column: 0,
            shape: Shape::Hidden,
        },
        selection: None,
        overrides: vec![None; alacritty_terminal::term::color::COUNT],
    }
}

fn cell(frame: &mut Frame, line: i32, column: u16) -> &mut Cell {
    let index = frame
        .cells
        .iter()
        .position(|cell| cell.line == line && cell.column == column)
        .expect("cell in frame");
    &mut frame.cells[index]
}

#[test]
fn nothing_is_copied_without_a_selection() {
    assert_eq!(selected(&frame(2, 3)), None);
}

#[test]
fn a_simple_selection_joins_rows_and_trims_trailing_blanks() {
    let mut frame = frame(2, 4);
    cell(&mut frame, 0, 0).text = "a".into();
    cell(&mut frame, 0, 1).text = "b".into();
    cell(&mut frame, 0, 2).text = " ".into();
    cell(&mut frame, 0, 3).text = " ".into();
    cell(&mut frame, 1, 0).text = "c".into();
    cell(&mut frame, 1, 1).text = " ".into();
    cell(&mut frame, 1, 2).text = " ".into();
    cell(&mut frame, 1, 3).text = " ".into();
    frame.selection = Some(crate::view::protocol::Selection {
        start: (0, 0),
        end: (1, 3),
        block: false,
    });
    assert_eq!(selected(&frame).as_deref(), Some("ab\nc"));
}

#[test]
fn hidden_and_spacer_cells_never_add_text() {
    use alacritty_terminal::term::cell::Flags;
    let mut frame = frame(1, 4);
    cell(&mut frame, 0, 0).text = "字".into();
    cell(&mut frame, 0, 0).flags = Flags::WIDE_CHAR.bits();
    cell(&mut frame, 0, 1).text = "x".into();
    cell(&mut frame, 0, 1).flags = Flags::WIDE_CHAR_SPACER.bits();
    cell(&mut frame, 0, 2).text = "y".into();
    cell(&mut frame, 0, 2).flags = Flags::HIDDEN.bits();
    cell(&mut frame, 0, 3).text = "z".into();
    frame.selection = Some(crate::view::protocol::Selection {
        start: (0, 0),
        end: (0, 3),
        block: false,
    });
    assert_eq!(selected(&frame).as_deref(), Some("字z"));
}

#[test]
fn a_block_selection_keeps_its_columns() {
    let mut frame = frame(2, 3);
    cell(&mut frame, 0, 0).text = " ".into();
    cell(&mut frame, 0, 1).text = "a".into();
    cell(&mut frame, 0, 2).text = " ".into();
    cell(&mut frame, 1, 0).text = " ".into();
    cell(&mut frame, 1, 1).text = "b".into();
    cell(&mut frame, 1, 2).text = " ".into();
    frame.selection = Some(crate::view::protocol::Selection {
        start: (0, 1),
        end: (1, 2),
        block: true,
    });
    assert_eq!(selected(&frame).as_deref(), Some("a\nb"));
}

#[test]
fn the_viewport_selection_covers_every_reported_cell() {
    let mut scrolled = frame(3, 5);
    assert_eq!(viewport(&scrolled), Some(((0, 0), (2, 4))));
    scrolled.offset = 7;
    // Scrolled back: viewport row 0 is emulator line -7.
    assert_eq!(viewport(&scrolled), Some(((-7, 0), (-5, 4))));
    assert_eq!(viewport(&frame(0, 0)), None);
}
