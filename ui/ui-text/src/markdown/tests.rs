//! Source-level semantic assertions, including native document preparation.
use super::*;

#[test]
fn native_alert_first_paragraph_keeps_canonical_reference_compensation() {
    use nsh_base::text_view::{Alert, Block, Inline};

    let definitions = "\n\n[ab]: https://compact.example\n[a b]: https://spaced.example\n[a b]: https://later.example";
    for marker in ["[!NOTE]", "[!NOTE]  ", "[!NOTE]\\", "[!note]"] {
        for body in [
            "See [guide][a b].",
            "See [guide][a b]. <b>raw</b> [plain]",
            "[guide][a b]",
        ] {
            for newline in ["\n", "\r\n"] {
                let source =
                    format!("> {marker}\n> {body}{definitions}\n[plain]: https://plain.example")
                        .replace('\n', newline);
                let prepared = prepare(source.clone().into());
                assert_eq!(prepared.source().as_ref(), source.as_str());
                let Block::Blockquote { children, alert } = &prepared.document().blocks[0] else {
                    panic!("expected native alert for {source:?}");
                };
                assert_eq!(*alert, Some(Alert::Note));
                let Block::Paragraph { content } = &children[0] else {
                    panic!("expected compensated alert body");
                };
                assert!(
                    content.iter().any(|inline| matches!(inline,
                        Inline::Link { url, content, .. }
                        if url == "https://spaced.example"
                            && content.iter().map(Inline::plain_text).collect::<String>() == "guide"
                    )),
                    "{source:?}: {content:?}"
                );
                let control = prepare(
                    format!("> {body}{definitions}\n[plain]: https://plain.example")
                        .replace('\n', newline)
                        .into(),
                );
                let Block::Blockquote {
                    children: expected,
                    alert: None,
                } = &control.document().blocks[0]
                else {
                    panic!("expected ordinary quote control");
                };
                assert_eq!(children, expected, "marker-free body differs: {source:?}");
                assert!(!prepared.document().plain_text().contains("[!"));
                let expected_display = body
                    .replace("[guide][a b]", "guide")
                    .replace("[plain]", "plain");
                assert_eq!(prepared.document().plain_text(), expected_display);
                if body.contains("[plain]") {
                    assert!(content.iter().any(|inline| matches!(inline,
                        Inline::Link { url, .. } if url == "https://plain.example"
                    )));
                }
                let range = prepared
                    .mapped_source_range(2, if body.starts_with("See ") { 4..9 } else { 0..5 })
                    .unwrap();
                if body == "[guide][a b]" {
                    // A complete display block intentionally preserves its
                    // entire source envelope, including the alert marker.
                    assert_eq!(
                        &source[range],
                        &source[2..2 + marker.len() + newline.len() + 2 + body.len()]
                    );
                } else {
                    assert_eq!(&source[range], "[guide][a b]");
                }
            }
        }
    }
}

#[test]
fn native_normalized_literal_display_maps_to_original_bytes() {
    for (source, display, tail, newline) in [
        (
            "x <b\r\n id=x>z</b> tail",
            "x <b\n id=x>z</b> tail",
            18..22,
            4..6,
        ),
        (
            "x <b\n id=x>z</b> tail",
            "x <b\n id=x>z</b> tail",
            17..21,
            4..5,
        ),
        (
            "x <b\r id=x>z</b> tail",
            "x <b\n id=x>z</b> tail",
            17..21,
            4..5,
        ),
        (
            "é <b\r\n id=x>z</b> tail",
            "é <b\n id=x>z</b> tail",
            19..23,
            5..7,
        ),
    ] {
        let prepared = prepare(source.to_owned().into());
        assert_eq!(prepared.source().as_ref(), source);
        assert_eq!(prepared.document().plain_text(), display);
        let offset = if source.starts_with('é') { 1 } else { 0 };
        assert_eq!(
            prepared.mapped_source_range(0, 17 + offset..21 + offset),
            Some(tail.clone())
        );
        assert_eq!(&source[tail], "tail");
        assert_eq!(
            prepared.mapped_source_range(0, 4 + offset..5 + offset),
            Some(newline.clone())
        );
        assert_eq!(
            prepared.mapped_source_range(0, 3 + offset..6 + offset),
            Some(3 + offset..newline.end + 1)
        );
        assert_eq!(
            prepared.mapped_source_range(0, 0..display.len()),
            Some(0..source.len())
        );
        if offset == 1 {
            assert_eq!(prepared.mapped_source_range(0, 0..2), Some(0..2));
            assert_eq!(prepared.mapped_source_range(0, 1..2), None);
        }
    }
}

#[test]
fn native_crlf_reference_block_keeps_original_block_start() {
    let source = "intro\r\n\r\n[r]\r\n\r\n[r]: https://example.com\r\n";
    let prepared = prepare(source.to_owned().into());
    assert_eq!(prepared.source().as_ref(), source);
    assert_eq!(prepared.document().plain_text(), "intro\n\nr");
    assert_eq!(prepared.mapped_source_range(9, 0..1), Some(9..12));
    assert_eq!(prepared.mapped_source_range(7, 0..1), None);
}

#[test]
fn inline_and_block_markdown_route_to_rich_output() {
    for source in [
        "plain `inline` code",
        "**bold**",
        "_emphasis_",
        "~~strike~~",
        "[file](docs/README.md)",
        "<https://example.com>",
        "# Heading",
        "12) ordered",
        "> quote",
        "~~~rs\ncode\n~~~",
        "|a|b|\n|-|-|",
        "a | b\n--- | ---\nx | y",
        "Title\n-----",
        "[guide]\n\n[guide]: /tmp/guide.md",
        "<person@example.com>",
        "www.example.com",
        "---",
    ] {
        assert!(has_markdown_structure(source), "{source}");
    }
    assert!(!has_markdown_structure("ordinary 中文 prose"));
}

#[test]
fn link_policy_allows_only_web_and_mail() {
    for target in [
        "https://example.com/a",
        "HTTP://example.com",
        "mailto:person@example.com",
    ] {
        assert_eq!(link_policy(target), LinkPolicy::External, "{target}");
    }
    for target in [
        "docs/README.md",
        "/tmp/a.md",
        "../a",
        "#anchor",
        "file:///tmp/a",
        "javascript:alert(1)",
        "data:text/html,hello",
        "vscode:foo",
        "https:///missing-host",
        "https://example.com\\evil",
        "https://user@example.com",
        " https://example.com",
        "https://example.com\n",
        "mailto:",
    ] {
        assert_eq!(link_policy(target), LinkPolicy::CopyTarget, "{target}");
    }
}
