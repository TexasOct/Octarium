//! Bounded, content-independent paint decisions. Coordinates stay in cell units
//! until the native grid applies its current font metrics and backing scale.
use alacritty_terminal::term::cell::Flags;

use super::{
    presentation::Theme,
    protocol::{Cell, Frame, Ink, Selection},
};

mod reuse;
pub(super) use reuse::Reuse;
#[cfg(test)]
mod tests;

pub(super) fn resolve(ink: Ink, theme: Theme, frame: &Frame) -> [u8; 3] {
    match ink {
        Ink::Rgb(rgb) => rgb,
        Ink::Named(index) => theme.color(usize::from(index), &frame.overrides),
        Ink::Indexed(index) => theme.color(usize::from(index), &frame.overrides),
    }
}

/// Block and linear selections hit different cells for the same endpoints.
fn selected(selection: Option<&Selection>, line: i32, column: u16) -> bool {
    let Some(selection) = selection else {
        return false;
    };
    let column = usize::from(column);
    if selection.block {
        let rows = selection.start.0.min(selection.end.0)..=selection.start.0.max(selection.end.0);
        let columns =
            selection.start.1.min(selection.end.1)..=selection.start.1.max(selection.end.1);
        rows.contains(&line) && columns.contains(&column)
    } else {
        (line, column) >= selection.start && (line, column) <= selection.end
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BackgroundRun {
    pub(super) line: i32,
    pub(super) column: u16,
    pub(super) end: u32,
    pub(super) rgb: [u8; 3],
}

/// Merge only consecutive, same-color, exactly adjacent rectangles on one
/// row. Overlapping wide/spacer and selection fills must keep their original
/// order/count: even opaque fills accumulate coverage at antialiased clip edges.
/// The native caller also requires backing-pixel-aligned origins/cell metrics;
/// otherwise the original rectangles are emitted. One pending run, no plan Vec.
pub(super) fn backgrounds(
    frame: &Frame,
    theme: Theme,
    coalesce: bool,
) -> impl Iterator<Item = BackgroundRun> + '_ {
    let mut cells = frame.cells.iter().flat_map(move |cell| {
        let flags = Flags::from_bits_retain(cell.flags);
        let run = BackgroundRun {
            line: cell.line,
            column: cell.column,
            end: u32::from(cell.column)
                + if flags.contains(Flags::WIDE_CHAR) {
                    2
                } else {
                    1
                },
            rgb: resolve(
                if flags.contains(Flags::INVERSE) {
                    cell.foreground
                } else {
                    cell.background
                },
                theme,
                frame,
            ),
        };
        [
            Some(run),
            selected(frame.selection.as_ref(), cell.line, cell.column).then_some(BackgroundRun {
                rgb: theme.selection,
                ..run
            }),
        ]
        .into_iter()
        .flatten()
    });
    let mut pending: Option<BackgroundRun> = None;
    std::iter::from_fn(move || {
        let mut current = pending.take().or_else(|| cells.next())?;
        for next in cells.by_ref() {
            if !coalesce
                || next.line != current.line
                || u32::from(next.column) != current.end
                || next.rgb != current.rgb
            {
                pending = Some(next);
                break;
            }
            current.end = current.end.max(next.end);
        }
        Some(current)
    })
}

/// Exact integer checks deliberately favor a conservative fallback over seams.
pub(super) fn aligned(x: f64, y: f64, width: f64, height: f64) -> bool {
    width > 0.0
        && height > 0.0
        && [x, y, width, height]
            .into_iter()
            .all(|value| value.is_finite() && value.fract() == 0.0)
}

pub(super) fn foreground(cell: &Cell) -> Ink {
    if Flags::from_bits_retain(cell.flags).contains(Flags::INVERSE) {
        cell.background
    } else {
        cell.foreground
    }
}

pub(super) fn decorated(flags: Flags) -> bool {
    flags.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT)
}
