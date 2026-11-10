//! Serializer-envelope copy decisions retained independently of native selection geometry.
use std::ops::Range;

use ::markdown::mdast::Node;

/// Given a source-mapped table selection and the old serializer's plain result,
/// remove only its known structural envelope. Native NSH selection does not
/// expose source ranges; this is not applied to its already-plain clipboard.
pub fn copy_text(source: &str, range: Range<usize>, plain: &str) -> Option<String> {
    if range.is_empty() || range == (0..source.len()) {
        return None;
    }
    let ast = ::markdown::to_mdast(source, &::markdown::ParseOptions::gfm()).ok()?;
    let rows = table_cells(&ast, &range)?;
    let (first_row, first_cell) = endpoint(&rows, range.start, false)?;
    let (last_row, last_cell) = endpoint(&rows, range.end, true)?;
    if first_row == last_row && first_cell == last_cell {
        Some(single_cell_text(plain).to_owned())
    } else {
        remove_envelope(plain, &rows, first_row, first_cell, last_row, last_cell)
    }
}

fn single_cell_text(plain: &str) -> &str {
    plain.strip_suffix("\n\n").unwrap_or(plain)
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
mod tests;
