//! The alacritty-backed emulator NSH's `Terminal` renders.
//!
//! NSH owns the keyboard, IME, selection, cursor drawing and resize settle; this
//! adapter only turns the bytes the daemon produced into the lines, cursor and
//! modes that component expects. Replies stay with the controller, which already
//! answers the program: this adapter never writes back.
use std::{cell::RefCell, rc::Rc};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    grid::Dimensions,
    term::{
        Config, TermMode,
        cell::{Cell, Flags},
    },
    vte::ansi::{Color, NamedColor, Processor, Rgb},
};
use nsh_base::{
    TerminalColor, TerminalCursor, TerminalEmulator, TerminalEmulatorEvent, TerminalLine,
    TerminalModes, TerminalRun, TerminalSize as NshSize, TerminalStyle,
};

use crate::runtime::TerminalSize;

/// Bytes parsed while no listener cares: title and bell only.
#[derive(Clone, Default)]
struct Events(Rc<RefCell<Vec<Event>>>);

impl EventListener for Events {
    fn send_event(&self, event: Event) {
        self.0.borrow_mut().push(event);
    }
}

pub(super) struct AlacrittyEmulator {
    term: Term<Events>,
    parser: Processor,
    events: Events,
    scrollback: usize,
}

impl AlacrittyEmulator {
    pub(super) fn new(size: NshSize, scrollback: usize) -> Self {
        let dimensions = TerminalSize {
            rows: size.rows.max(2),
            columns: size.cols.max(2),
            cell_width: 8,
            cell_height: 18,
        };
        let events = Events::default();
        let config = Config {
            scrolling_history: scrollback,
            ..Config::default()
        };
        let term = Term::new(config, &dimensions, events.clone());
        Self {
            term,
            parser: Processor::new(),
            events,
            scrollback,
        }
    }

    fn dimensions(&self) -> TerminalSize {
        TerminalSize {
            rows: self.term.screen_lines() as u16,
            columns: self.term.columns() as u16,
            cell_width: 8,
            cell_height: 18,
        }
    }
}

fn style(cell: &Cell) -> TerminalStyle {
    let flags = cell.flags;
    let mut style = TerminalStyle::default();
    style.fg = foreground(cell.fg);
    style.bg = background(cell.bg);
    style.bold = flags.contains(Flags::BOLD);
    style.dim = flags.contains(Flags::DIM);
    style.italic = flags.contains(Flags::ITALIC);
    style.underline = flags.intersects(Flags::ALL_UNDERLINES);
    style.strikethrough = flags.contains(Flags::STRIKEOUT);
    style
}

/// The 16 base named colors are the palette's first entries; every other named
/// color means "the terminal's default", which `TerminalStyle` spells `None`.
fn palette(named: NamedColor) -> Option<u8> {
    Some(match named {
        NamedColor::Black => 0,
        NamedColor::Red => 1,
        NamedColor::Green => 2,
        NamedColor::Yellow => 3,
        NamedColor::Blue => 4,
        NamedColor::Magenta => 5,
        NamedColor::Cyan => 6,
        NamedColor::White => 7,
        NamedColor::BrightBlack => 8,
        NamedColor::BrightRed => 9,
        NamedColor::BrightGreen => 10,
        NamedColor::BrightYellow => 11,
        NamedColor::BrightBlue => 12,
        NamedColor::BrightMagenta => 13,
        NamedColor::BrightCyan => 14,
        NamedColor::BrightWhite => 15,
        _ => return None,
    })
}

fn mapped(color: Color) -> Option<TerminalColor> {
    match color {
        Color::Named(named) => palette(named).map(TerminalColor::Indexed),
        Color::Indexed(index) => Some(TerminalColor::Indexed(index)),
        Color::Spec(Rgb { r, g, b }) => Some(TerminalColor::Rgb(r, g, b)),
    }
}

fn foreground(color: Color) -> Option<TerminalColor> {
    mapped(color).or(Some(TerminalColor::Indexed(7)))
}

fn background(color: Color) -> Option<TerminalColor> {
    match color {
        Color::Named(named) if palette(named).is_none() => None,
        other => mapped(other),
    }
}

impl TerminalEmulator for AlacrittyEmulator {
    fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    fn resize(&mut self, size: NshSize) {
        let dimensions = TerminalSize {
            rows: size.rows.max(2),
            columns: size.cols.max(2),
            cell_width: 8,
            cell_height: 18,
        };
        self.term.resize(dimensions);
    }

    fn line_count(&self) -> usize {
        self.term.grid().total_lines()
    }

    fn line(&self, index: usize) -> TerminalLine {
        let history = self.term.grid().history_size();
        let line = alacritty_terminal::index::Line(index as i32 - history as i32);
        let grid = self.term.grid();
        let columns = self.term.grid().columns();
        let row = &grid[line];
        // A full-width background a program painted (a TUI's status bar, a
        // highlighted candidate) is drawn in cells whose text is a space: the
        // line ends at the last such cell, not at its last glyph.
        let visible = |cell: &Cell| {
            let flags = cell.flags;
            cell.c != ' '
                || flags.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT | Flags::INVERSE)
                || background(cell.bg).is_some()
        };
        let last = (0..columns)
            .rev()
            .find(|column| visible(&row[alacritty_terminal::index::Column(*column)]))
            .map_or(0, |column| column + 1);
        let mut runs: Vec<TerminalRun> = Vec::new();
        let mut text = String::new();
        let mut current = TerminalStyle::default();
        let mut started = false;
        for column in 0..last {
            let cell = &row[alacritty_terminal::index::Column(column)];
            let flags = cell.flags;
            if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let next = style(cell);
            if !started {
                current = next;
                started = true;
            } else if next != current {
                runs.push(TerminalRun::new(std::mem::take(&mut text), current));
                current = next;
            }
            if flags.contains(Flags::HIDDEN) {
                // Hidden text still occupies its column.
                text.push(' ');
                continue;
            }
            text.push(cell.c);
            if let Some(extra) = cell.zerowidth() {
                for character in extra {
                    text.push(*character);
                }
            }
        }
        if started && !text.is_empty() {
            runs.push(TerminalRun::new(text, current));
        }
        TerminalLine::new(runs)
    }

    fn cursor(&self) -> Option<TerminalCursor> {
        if !self.term.mode().contains(TermMode::SHOW_CURSOR) {
            return None;
        }
        let point = self.term.grid().cursor.point;
        let mut at = TerminalCursor::default();
        at.col = point.column.0 as u16;
        at.row = point.line.0.max(0) as u16;
        Some(at)
    }

    /// Where composition and the hidden input go, shown or hidden. A TUI that
    /// paints its own caret clears `SHOW_CURSOR`; the component's default would
    /// then fall back to the first cell, putting IME candidates in the corner.
    fn cursor_position(&self) -> TerminalCursor {
        let point = self.term.grid().cursor.point;
        let mut at = TerminalCursor::default();
        at.col = point.column.0 as u16;
        at.row = point.line.0.max(0) as u16;
        at
    }

    fn take_events(&mut self) -> Vec<TerminalEmulatorEvent> {
        let mut out = Vec::new();
        for event in self.events.0.borrow_mut().drain(..) {
            match event {
                Event::Title(title) => out.push(TerminalEmulatorEvent::Title(title)),
                Event::ResetTitle => out.push(TerminalEmulatorEvent::Title(String::new())),
                Event::Bell => out.push(TerminalEmulatorEvent::Bell),
                // Replies belong to the controller's parser, which already
                // answered the program; answering twice would corrupt it.
                _ => {}
            }
        }
        out
    }

    fn modes(&self) -> TerminalModes {
        let mode = self.term.mode();
        let mut modes = TerminalModes::default();
        modes.application_cursor = mode.contains(TermMode::APP_CURSOR);
        modes.bracketed_paste = mode.contains(TermMode::BRACKETED_PASTE);
        modes
    }
}

impl std::fmt::Debug for AlacrittyEmulator {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AlacrittyEmulator")
            .field("scrollback", &self.scrollback)
            .field("size", &self.dimensions())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_named_colors_are_defaults_not_palette_entries() {
        // The regression that painted every cell red: `NamedColor::Background`
        // cast to u8 is not palette index 1.
        assert_eq!(background(Color::Named(NamedColor::Background)), None);
        assert_eq!(
            foreground(Color::Named(NamedColor::Foreground)),
            Some(TerminalColor::Indexed(7))
        );
        assert_eq!(
            background(Color::Named(NamedColor::Background)),
            None,
            "a default cell keeps the component's background"
        );
    }

    #[test]
    fn a_hidden_cursor_still_reports_where_the_caret_is() {
        let mut emulator = AlacrittyEmulator::new(NshSize::default(), 100);
        // Move to row 5, column 10, then hide the hardware cursor as TUIs do.
        emulator.feed(b"\x1b[6;11H\x1b[?25l");
        assert_eq!(emulator.cursor(), None, "hidden, so nothing is drawn");
        let at = emulator.cursor_position();
        assert_eq!(
            (at.col, at.row),
            (10, 5),
            "but composition stays at the caret"
        );
    }

    #[test]
    fn plain_trailing_cells_are_left_out_of_the_line() {
        let mut emulator = AlacrittyEmulator::new(NshSize::default(), 100);
        emulator.feed(b"hi");
        let first = emulator.line_count() - 24;
        let line = emulator.line(first);
        assert_eq!(line.text(), "hi");
    }

    #[test]
    fn a_painted_background_keeps_the_cells_it_covers() {
        let mut emulator = AlacrittyEmulator::new(NshSize::default(), 100);
        // Red background over two spaces: a TUI's status bar/highlight.
        emulator.feed(b"hi\x1b[41m  ");
        let first = emulator.line_count() - 24;
        let line = emulator.line(first);
        assert_eq!(line.text(), "hi  ");
        let last = line.runs.last().expect("styled run");
        assert_eq!(last.style.bg, Some(TerminalColor::Indexed(1)));
    }

    #[test]
    fn base_named_colors_map_to_their_palette_index() {
        assert_eq!(
            background(Color::Named(NamedColor::Red)),
            Some(TerminalColor::Indexed(1))
        );
        assert_eq!(
            foreground(Color::Named(NamedColor::BrightWhite)),
            Some(TerminalColor::Indexed(15))
        );
        assert_eq!(
            background(Color::Spec(Rgb { r: 1, g: 2, b: 3 })),
            Some(TerminalColor::Rgb(1, 2, 3))
        );
    }
}
