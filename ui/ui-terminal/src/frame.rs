//! Renderer-neutral capture of the emulator's current visible grid.
//!
//! Call [`TerminalFrame::capture`] inside [`crate::runtime::TerminalRuntime::with_term`],
//! then release that lock before resolving fonts, styles, shaping or painting.
//! Indexed points remain in Alacritty grid coordinates: add [`TerminalFrame::display_offset`]
//! to a point's line to obtain its viewport row. Cells retain all flags and zero-width
//! characters; this module neither flattens text nor copies the full scrollback.

use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::{Dimensions, Indexed},
    selection::SelectionRange,
    term::{RenderableCursor, TermMode, cell::Cell, color::Colors},
};

/// An owned, style-neutral visible-grid snapshot from the existing VT emulator.
///
/// Colors are emulator palette overrides, not resolved theme colors. Dimensions
/// are cell counts, not pixels. Capture does not mutate the emulator or own a PTY.
pub struct TerminalFrame {
    cells: Vec<Indexed<Cell>>,
    cursor: RenderableCursor,
    selection: Option<SelectionRange>,
    display_offset: usize,
    colors: Colors,
    mode: TermMode,
    rows: usize,
    columns: usize,
}

impl TerminalFrame {
    /// Clone only the visible cells and associated emulator rendering metadata.
    pub fn capture<T: EventListener>(term: &Term<T>) -> Self {
        let content = term.renderable_content();
        Self {
            cursor: content.cursor,
            selection: content.selection,
            display_offset: content.display_offset,
            colors: *content.colors,
            mode: content.mode,
            rows: term.screen_lines(),
            columns: term.columns(),
            cells: content
                .display_iter
                .map(|indexed| Indexed {
                    point: indexed.point,
                    cell: indexed.cell.clone(),
                })
                .collect(),
        }
    }

    /// Actual Rust Vec capacity times element size, not total retained heap:
    /// shared CellExtra/combining/hyperlink allocations and allocator overhead excluded.
    pub(crate) fn capacity_bytes(&self) -> usize {
        self.cells.capacity() * std::mem::size_of::<Indexed<Cell>>()
    }

    pub fn cells(&self) -> &[Indexed<Cell>] {
        &self.cells
    }

    pub fn cursor(&self) -> &RenderableCursor {
        &self.cursor
    }

    pub fn selection(&self) -> Option<&SelectionRange> {
        self.selection.as_ref()
    }

    pub fn display_offset(&self) -> usize {
        self.display_offset
    }

    pub fn colors(&self) -> &Colors {
        &self.colors
    }

    pub fn mode(&self) -> TermMode {
        self.mode
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn columns(&self) -> usize {
        self.columns
    }
}

#[cfg(test)]
mod tests;
