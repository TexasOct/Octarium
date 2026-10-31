use super::*;

#[test]
fn single_cell_terminator_preserves_selected_spaces_and_newlines() {
    assert_eq!(single_cell_text("alp\n\n"), "alp");
    assert_eq!(single_cell_text("  data  \n\n"), "  data  ");
    assert_eq!(single_cell_text("first\nlast\n\n"), "first\nlast");
    assert_eq!(
        single_cell_text("selected newline\n\n\n"),
        "selected newline\n"
    );
    assert_eq!(single_cell_text("selected two\n\n\n\n"), "selected two\n\n");
    assert_eq!(
        single_cell_text("word"),
        "word",
        "multi-click has no envelope"
    );
    assert_eq!(single_cell_text("space "), "space ");
}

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
    assert_eq!(
        remove_envelope(" \nline\n \n \n\n", &rows, 1, 0, 1, 0),
        Some("line\n".into())
    );
}
