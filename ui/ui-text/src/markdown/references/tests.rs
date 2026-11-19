//! Toolkit-free semantic assertions retained from the original renderer tests.
use crate::markdown;

#[test]
fn definitions_keep_maintained_identifiers_first_targets_titles_and_nested_definitions() {
    let source = "[link][ MIX\n ED ]\n\n[mix\ted]: <https://first.example/a?x=1&amp;y=2> \"Title &amp; 中文\"\n[MIX ED]: https://second.example\n\n> [nested]: mailto:person@example.com\n\n```text\n[ignored]: https://ignored.example\n```";
    let definitions = markdown::definitions(source);
    let definitions = definitions.lock().unwrap();
    // markdown-rs supplies "mixed" for both definition identifiers in this
    // fixture. Match its typed identifiers; do not invent a second normalizer.
    let first = definitions.target("mixed").expect("maintained identifier");
    assert_eq!(first.url, "https://first.example/a?x=1&y=2");
    assert_eq!(first.title.as_deref(), Some("Title & 中文"));
    assert_eq!(
        definitions.target("nested").unwrap().url,
        "mailto:person@example.com"
    );
    assert!(definitions.target("ignored").is_none());
    assert_eq!(definitions.values().count(), 3);
}

#[test]
fn definition_revisions_track_complete_url_title_removal_and_offset_changes() {
    let before = markdown::definitions("[r]: https://first.example \"one\"");
    let revision = markdown::definitions_revision(&before);
    let equal = markdown::definitions("[r]: https://first.example \"one\"");
    assert!(*before.lock().unwrap() == *equal.lock().unwrap());
    assert_eq!(
        revision,
        markdown::definitions_revision(&markdown::definitions(
            "[r]: https://first.example \"one\""
        ))
    );
    for source in [
        "[r]: https://second.example \"one\"",
        "[r]: https://first.example \"two\"",
        "before\n\n[r]: https://first.example \"one\"",
        "before",
    ] {
        let changed = markdown::definitions(source);
        assert!(
            *before.lock().unwrap() != *changed.lock().unwrap(),
            "{source}"
        );
        assert_ne!(
            revision,
            markdown::definitions_revision(&markdown::definitions(source)),
            "{source}"
        );
    }
}
