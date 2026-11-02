use serde_json::json;

use super::{bounded, input};
#[test]
fn targets_are_explicit_and_not_repeated_in_preview() {
    let header = input(
        "read",
        &json!({"path":"/repo/src/main.rs", "offset":12}),
        "",
    );
    assert_eq!(header.target.as_deref(), Some("/repo/src/main.rs"));
    assert_eq!(header.preview, "12");
    assert_eq!(
        input("unknown", &json!({"text":"see /repo/file.txt"}), "").target,
        None
    );
}
#[test]
fn summaries_preserve_punctuation_and_unicode() {
    assert_eq!(
        bounded("  [done]  \"quoted\"\n\tvalue"),
        "[done] \"quoted\" value"
    );
    assert_eq!(bounded(&"界".repeat(61)), format!("{}…", "界".repeat(60)));
}

#[test]
fn ansi_summaries_clean_before_truncating_and_preserve_literal_brackets() {
    let source = format!("\x1b[2m\x1b[31m{}\x1b[0m", "界".repeat(61));
    assert_eq!(bounded(&source), format!("{}…", "界".repeat(60)));
    assert_eq!(
        bounded("\x1b]52;c;secret\x07\x1b[31mERROR\x1b[0m\n detail"),
        "ERROR detail"
    );
    assert_eq!(bounded(r"[31m literal \x1b[0m"), r"[31m literal \x1b[0m");
}
