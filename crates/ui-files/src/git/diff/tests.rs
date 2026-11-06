use octarium_api::git::*;
mod switching;

#[test]
fn syntax_spans_follow_original_utf8_lines_crlf_tabs_and_placeholders() {
    use gpui_kit::{HighlightStyle, rgba};
    let source = "head\r\n\t雪\tvalue\r\n";
    let colors = vec![
        (
            0..10,
            HighlightStyle {
                color: Some(rgba(0xff0000ff).into()),
                ..Default::default()
            },
        ),
        (
            10..source.len(),
            HighlightStyle {
                color: Some(rgba(0x00ff00ff).into()),
                ..Default::default()
            },
        ),
    ];
    let cell = super::alignment::Cell {
        line: 2,
        range: 6..source.len(),
        kind: super::alignment::Kind::Added,
    };
    let (text, spans) = super::sides::line_text(source, Some(&cell), &colors);
    assert_eq!(text.as_ref(), "    雪    value");
    assert_eq!(spans, vec![(0..7, colors[0].1), (7..16, colors[1].1)]);
    for (range, style) in &spans {
        assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
        assert_eq!(
            *style,
            HighlightStyle {
                color: style.color,
                ..Default::default()
            }
        );
    }
    let (plain, spans) = super::sides::line_text(source, Some(&cell), &[]);
    assert_eq!(plain, text);
    assert!(spans.is_empty());
    let (placeholder, spans) = super::sides::line_text(source, None, &colors);
    assert!(placeholder.is_empty() && spans.is_empty());
    assert_eq!(source, "head\r\n\t雪\tvalue\r\n");
}

#[test]
fn paired_alignment_keeps_line_numbers_placeholders_and_source_bytes() {
    use super::alignment::{Kind, align};
    let result = align(
        "a\r\nold\r\nz\r\n".into(),
        "a\r\nnew\r\nextra\r\nz\r\n".into(),
        "@@ -1,3 +1,4 @@\n a\n-old\n+new\n+extra\n z\n",
    )
    .unwrap();
    assert_eq!(result.rows.len(), 4);
    assert_eq!(result.rows[1].before.as_ref().unwrap().kind, Kind::Removed);
    assert_eq!(result.rows[1].after.as_ref().unwrap().kind, Kind::Added);
    assert!(result.rows[2].before.is_none());
    assert_eq!(result.rows[2].after.as_ref().unwrap().line, 3);
    assert_eq!(result.before.as_ref(), "a\r\nold\r\nz\r\n");
    assert_eq!(result.after.as_ref(), "a\r\nnew\r\nextra\r\nz\r\n");
    let added = align(String::new(), "雪\n".into(), "@@ -0,0 +1 @@\n+雪\n").unwrap();
    assert!(added.rows[0].before.is_none());
    let inserted = align(
        "one\ntwo\n".into(),
        "one\ninsert\ntwo\n".into(),
        "@@ -1,0 +2 @@\n+insert\n",
    )
    .unwrap();
    assert_eq!(inserted.rows.len(), 3);
    assert!(inserted.rows[1].before.is_none());
    let unchanged = align("same".into(), "same".into(), "").unwrap();
    assert_eq!(unchanged.rows.len(), 1);
}
#[test]
fn alignment_handles_deletion_separated_hunks_and_type_changes() {
    use super::alignment::{Kind, align};
    let deleted = align(
        "雪\nlast".into(),
        String::new(),
        "@@ -1,2 +0,0 @@\n-雪\n-last\n\\ No newline at end of file\n",
    )
    .unwrap();
    assert_eq!(deleted.rows.len(), 2);
    assert!(deleted.rows.iter().all(|row| row.after.is_none()));
    assert_eq!(deleted.rows[1].before.as_ref().unwrap().line, 2);
    let separated = align(
        "one\nold\nthree\nfour\nfive\nold\nend".into(),
        "one\nnew\nthree\nfour\nfive\nnew\nend".into(),
        "@@ -2 +2 @@\n-old\n+new\n@@ -6 +6 @@\n-old\n+new\n",
    )
    .unwrap();
    assert_eq!(separated.rows.len(), 7);
    assert_eq!(
        separated.rows[4].before.as_ref().unwrap().kind,
        Kind::Context
    );
    assert_eq!(separated.rows[5].after.as_ref().unwrap().line, 6);
    let changed = align("file\n".into(), "target".into(), "diff --git a/x b/x\n@@ -1 +0,0 @@\n-file\ndiff --git a/x b/x\n@@ -0,0 +1 @@\n+target\n\\ No newline at end of file\n").unwrap();
    assert_eq!(changed.rows.len(), 1);
    assert_eq!(changed.rows[0].before.as_ref().unwrap().kind, Kind::Removed);
    assert_eq!(changed.rows[0].after.as_ref().unwrap().kind, Kind::Added);
    assert_eq!(changed.after.as_ref(), "target");
    assert!(
        align(String::new(), String::new(), "")
            .unwrap()
            .rows
            .is_empty()
    );
}
fn file(path: &[u8]) -> GitCommitFile {
    GitCommitFile {
        path: GitPath::new(path.to_vec()).unwrap(),
        original_path: None,
        change: GitChange::Added,
        old_mode: "000000".into(),
        new_mode: "100644".into(),
        old_oid: "0".repeat(40),
        new_oid: "a".repeat(40),
    }
}
#[test]
fn commit_tree_builds_real_folder_hierarchy_and_keeps_original_byte_identity() {
    let files = vec![
        file(b"src/deep/a.rs"),
        file(b"src/b.rs"),
        file(b"readme"),
        file(b"raw-\xff"),
    ];
    let tree = super::tree::items(&files);
    assert_eq!(tree.len(), 3);
    assert_ne!(
        super::tree::file_id(0, &files[0]),
        super::tree::file_id(1, &files[1])
    );
    assert!(super::tree::file_id(3, &files[3]).contains("255"));
    let files = vec![file(b"foo"), file(b"foo/bar")];
    let tree = super::tree::items(&files);
    assert_eq!(tree.len(), 1);
    assert_eq!(
        tree[0].children.len(),
        2,
        "file-to-directory comparison preserves both changes"
    );
}
