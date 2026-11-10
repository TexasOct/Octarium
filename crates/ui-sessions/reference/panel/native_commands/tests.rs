#[test]
fn native_commands_match_complete_tokens_only() {
    assert_eq!(
        super::parse("/compact keep APIs"),
        Some(("compact", "keep APIs"))
    );
    assert_eq!(super::parse(" /clear "), Some(("clear", "")));
    for text in [
        "/compactness",
        "/newspaper",
        "explain /clear",
        "/skill:compact",
    ] {
        assert!(super::parse(text).is_none());
    }
}
