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
