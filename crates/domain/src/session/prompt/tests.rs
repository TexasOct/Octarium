use super::{DraftMode, PromptImage};
use crate::ConversationDrafts;

#[test]
fn delivery_framing_preserves_raw_caption_escaped_files_and_duplicate_order() {
    use super::{PromptFile, prompt_delivery_text};
    let file = PromptFile {
        name: "quoted\"name".into(),
        text: std::sync::Arc::from("line\n\u{0000}"),
    };
    let caption = "  caption\n";
    assert_eq!(prompt_delivery_text(caption, &[]), caption);
    let files = vec![file.clone(), file.clone()];
    let text = prompt_delivery_text(caption, &files);
    let suffix = text
        .strip_prefix(&format!("{caption}\n\nAttached UTF-8 files (JSON):\n"))
        .unwrap();
    let values: Vec<serde_json::Value> = serde_json::from_str(suffix).unwrap();
    assert_eq!(values.len(), 2);
    for value in values {
        assert_eq!(value["name"], file.name);
        assert_eq!(value["text"], file.text.as_ref());
    }
}

#[test]
fn returning_the_same_caption_merges_images_without_duplicate_text() {
    let first = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: None,
    };
    let second = PromptImage {
        data: "ZGVm".into(),
        ..first.clone()
    };
    let mut drafts = ConversationDrafts::default();
    drafts.set_draft(DraftMode::Prompt, "  caption\n".into());
    drafts.set_draft_images(DraftMode::Prompt, vec![second.clone()]);
    drafts.restore_payload(DraftMode::Prompt, "caption".into(), vec![first.clone()]);
    assert_eq!(drafts.prompt, "  caption\n");
    assert_eq!(drafts.prompt_images, vec![second.clone(), first.clone()]);
    assert!(!drafts.replace_if_matches(
        DraftMode::Prompt,
        "caption",
        std::slice::from_ref(&first),
        String::new(),
        Vec::new()
    ));
    assert!(!drafts.replace_if_matches(
        DraftMode::Prompt,
        "caption",
        &[second.clone(), first.clone()],
        String::new(),
        Vec::new()
    ));
    assert!(drafts.replace_if_matches(
        DraftMode::Prompt,
        "  caption\n",
        &[second, first],
        String::new(),
        Vec::new()
    ));
    assert!(drafts.prompt.is_empty());
    assert!(drafts.prompt_images.is_empty());
}

#[test]
fn image_only_draft_identity_preserves_bytes() {
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("photo.png".into()),
    };
    let mut drafts = ConversationDrafts::default();
    drafts.set_draft_images(DraftMode::Prompt, vec![image.clone()]);
    drafts.set_draft(DraftMode::Prompt, "edited".into());
    assert_eq!(
        drafts.draft_images(DraftMode::Prompt),
        std::slice::from_ref(&image)
    );
    assert!(!drafts.replace_if_matches(
        DraftMode::Prompt,
        "edited",
        &[],
        String::new(),
        Vec::new()
    ));
    assert_eq!(drafts.draft(DraftMode::Prompt), "edited");
    assert!(drafts.replace_if_matches(
        DraftMode::Prompt,
        "edited",
        &[image],
        String::new(),
        Vec::new()
    ));
    assert!(drafts.prompt_images.is_empty());
}

#[test]
fn returning_images_preserves_new_edits_and_other_slots() {
    let image = PromptImage {
        mime_type: "image/jpeg".into(),
        data: "YWJj".into(),
        display_name: None,
    };
    let mut drafts = ConversationDrafts::default();
    drafts.set_draft(DraftMode::Steer, "new work".into());
    drafts.set_draft_images(DraftMode::Steer, vec![image.clone()]);
    drafts.set_draft_images(DraftMode::FollowUp, vec![image.clone()]);
    drafts.restore_payload(
        DraftMode::Steer,
        "returned work".into(),
        vec![image.clone()],
    );
    assert_eq!(drafts.steer, "new work\n\nreturned work");
    assert_eq!(drafts.steer_images, vec![image.clone()]);
    assert_eq!(drafts.follow_up_images, vec![image]);
}
