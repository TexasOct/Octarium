//! Fragment decoding and heading destinations behind anchor jumps.
use super::{decode_fragment, destinations};

mod rendered;

#[test]
fn fragments_decode_once_with_strict_utf8_and_percent_validation() {
    assert_eq!(
        decode_fragment("%E4%B8%AD%E6%96%87-%E6%A0%87%E9%A2%98").as_deref(),
        Some("中文-标题")
    );
    assert_eq!(decode_fragment("a+b").as_deref(), Some("a+b"));
    assert_eq!(decode_fragment("%2520").as_deref(), Some("%20"));
    for invalid in ["%", "%2", "%GG", "%FF", "%C0%AF", "%ED%A0%80", "%00", "%0A"] {
        assert_eq!(decode_fragment(invalid), None, "{invalid}");
    }
}

#[test]
fn list_heading_offsets_share_document_slug_order() {
    let source = "# 中文 标题\n\n- # 中文 标题\n  - ## Nested\n\n> # Quoted\n";
    let headings = destinations(source);
    assert_eq!(headings.len(), 3);
    assert_eq!(
        headings["中文-标题-1"],
        source.find("# 中文 标题\n  -").unwrap()
    );
    assert_eq!(headings["nested"], source.find("## Nested").unwrap());
    assert!(!headings.contains_key("quoted"));
}

#[test]
fn heading_destinations_use_ast_labels_and_unique_document_offsets() {
    let source = "# Hello *world*!\n\n```md\n# fake\n```\n\n## Hello world!\n\n# 中文 标题\n";
    let headings = destinations(source);
    assert_eq!(headings.len(), 3);
    assert_eq!(headings["hello-world"], 0);
    assert_eq!(headings["hello-world-1"], source.find("## Hello").unwrap());
    assert_eq!(headings["中文-标题"], source.find("# 中文").unwrap());
}
