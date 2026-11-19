use super::*;

#[test]
fn workspace_user_text_candidate_preserves_existing_reduction_and_is_idempotent() {
    for text in [
        "\n alpha\t beta  ".to_owned(),
        "👩‍👩‍👧‍👧".repeat(40),
        format!("{}\u{600} ", "a".repeat(31)),
        format!("{} x", "a".repeat(31)),
    ] {
        let old = bounded_graphemes(&normalized_text(&text), 32, MAX_NAME_BYTES);
        let expected = trim_end_whole_graphemes(&old);
        let WorkspaceUserTextCandidate::Name(candidate) = workspace_user_text_candidate(&text)
        else {
            panic!("representable");
        };
        assert_eq!(candidate, expected);
        assert!(candidate.len() <= MAX_NAME_BYTES);
        assert_eq!(
            workspace_user_text_candidate(&candidate),
            WorkspaceUserTextCandidate::Name(candidate.clone())
        );
        for suffix_bytes in 0..12 {
            let old_collision = bounded_graphemes(&old, usize::MAX, MAX_NAME_BYTES - suffix_bytes);
            let candidate_collision =
                bounded_graphemes(&candidate, usize::MAX, MAX_NAME_BYTES - suffix_bytes);
            assert_eq!(
                trim_end_whole_graphemes(&old_collision),
                trim_end_whole_graphemes(&candidate_collision)
            );
        }
    }
    assert_eq!(
        workspace_user_text_candidate("\n \t"),
        WorkspaceUserTextCandidate::Empty
    );
    assert_eq!(
        workspace_user_text_candidate(&format!("a{}", "\u{301}".repeat(300))),
        WorkspaceUserTextCandidate::Unrepresentable
    );
}
