//! Table-local range Copy over the stock renderer and its exact source mapping.
use std::ops::Range;

use gpui_kit::{
    App, ClipboardItem, Entity, Window,
    base::{SelectionFormat, TextSelection, TextViewState, markdown_ast::Node},
};

/// Keep whole-document Source Copy intact. For a range entirely inside one
/// table, remove only the stock serializer's *known* empty-cell/row envelope.
/// Never trim: spaces selected by the user are data.
pub(super) fn copy(
    view: &Entity<TextViewState>,
    source: &str,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let (range, selected) = {
        let view = view.read(cx);
        (view.selected_source_range(), view.selected_text())
    };
    let Some(range) = range.filter(|range| !range.is_empty() && *range != (0..source.len())) else {
        return false;
    };
    // An enclosing drag may include other participants (mapped blocks/chunks).
    // A table-only override must not discard those other selected bytes.
    if selected.is_empty() || TextSelection::selected_text(window, cx) != selected {
        return false;
    }
    let Ok(ast) = ::markdown::to_mdast(source, &::markdown::ParseOptions::gfm()) else {
        return false;
    };
    let Some(rows) = table_cells(&ast, &range) else {
        return false;
    };
    let Some((first_row, first_cell)) = endpoint(&rows, range.start, false) else {
        return false;
    };
    let Some((last_row, last_cell)) = endpoint(&rows, range.end, true) else {
        return false;
    };
    let plain = view.update(cx, |view, cx| {
        view.set_selection_format(SelectionFormat::Plain, cx);
        let plain = view.selected_text();
        view.set_selection_format(SelectionFormat::Source, cx);
        plain
    });
    // Base's word multi-click has a Plain-text override: unlike a drag it
    // already returns the selected word, without any table envelope.
    let text = if first_row == last_row && first_cell == last_cell && !plain.contains('\n') {
        plain
    } else if let Some(text) =
        remove_envelope(&plain, &rows, first_row, first_cell, last_row, last_cell)
    {
        text
    } else {
        return false;
    };
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    cx.stop_propagation();
    true
}

fn table_cells(node: &Node, selected: &Range<usize>) -> Option<Vec<Vec<Range<usize>>>> {
    if let Node::Table(table) = node {
        let position = table.position.as_ref()?;
        if selected.start < position.start.offset || selected.end > position.end.offset {
            return None;
        }
        return table
            .children
            .iter()
            .map(|row| {
                row.children()?
                    .iter()
                    .map(|cell| {
                        let position = cell.position()?;
                        Some(position.start.offset..position.end.offset)
                    })
                    .collect()
            })
            .collect();
    }
    node.children()?
        .iter()
        .find_map(|child| table_cells(child, selected))
}

fn endpoint(rows: &[Vec<Range<usize>>], offset: usize, end: bool) -> Option<(usize, usize)> {
    rows.iter().enumerate().find_map(|(row, cells)| {
        cells.iter().enumerate().find_map(|(cell, range)| {
            (if end {
                range.start < offset && offset <= range.end
            } else {
                range.contains(&offset)
            })
            .then_some((row, cell))
        })
    })
}

fn remove_envelope(
    plain: &str,
    rows: &[Vec<Range<usize>>],
    first_row: usize,
    first_cell: usize,
    last_row: usize,
    last_cell: usize,
) -> Option<String> {
    let mut prefix = String::new();
    for row in rows.iter().take(first_row) {
        prefix.push_str(&" ".repeat(row.len().saturating_sub(1)));
        prefix.push('\n');
    }
    prefix.push_str(&" ".repeat(first_cell));
    let mut suffix = " ".repeat(rows[last_row].len().checked_sub(last_cell + 1)?);
    suffix.push('\n');
    for row in rows.iter().skip(last_row + 1) {
        suffix.push_str(&" ".repeat(row.len().saturating_sub(1)));
        suffix.push('\n');
    }
    suffix.push('\n');
    Some(
        plain
            .strip_prefix(&prefix)?
            .strip_suffix(&suffix)?
            .to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn envelope_removal_preserves_selected_whitespace_and_removes_unselected_slots() {
        let rows = vec![
            vec![0..4, 5..10],
            vec![11..15, 16..20],
            vec![21..25, 26..30],
        ];
        assert_eq!(
            remove_envelope(" \n  data   \n \n\n", &rows, 1, 0, 1, 0),
            Some("  data  ".into())
        );
        assert_eq!(
            remove_envelope("  left \nright   \n \n\n", &rows, 0, 1, 1, 0),
            Some(" left \nright  ".into())
        );
    }
}
