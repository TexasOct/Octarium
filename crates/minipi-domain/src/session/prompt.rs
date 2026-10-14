use std::sync::Arc;

/// Encoded image bytes retained by a composer or an accepted prompt.
#[derive(Clone, PartialEq, Eq)]
pub struct PromptImage {
    pub mime_type: String,
    pub data: Arc<str>,
    pub display_name: Option<String>,
}

impl std::fmt::Debug for PromptImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PromptImage")
            .field("mime_type", &self.mime_type)
            .field("encoded_bytes", &self.data.len())
            .field("display_name", &self.display_name)
            .finish()
    }
}

impl PromptImage {
    pub fn wire_value(&self) -> serde_json::Value {
        serde_json::json!({"type": "image", "data": &*self.data, "mimeType": self.mime_type})
    }
}

/// Selects a retained draft independently of the runtime's current state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftMode {
    Prompt,
    Steer,
    FollowUp,
}

pub fn prompt_command(text: &str, images: &[PromptImage]) -> serde_json::Value {
    let mut command = serde_json::json!({"type": "prompt", "message": text.trim()});
    if !images.is_empty() {
        command["images"] = images.iter().map(PromptImage::wire_value).collect();
    }
    command
}

#[cfg(test)]
mod tests {
    use super::{DraftMode, PromptImage, prompt_command};
    use crate::ConversationDrafts;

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
    fn image_only_wire_payload_and_draft_identity_preserve_bytes() {
        let image = PromptImage {
            mime_type: "image/png".into(),
            data: "YWJj".into(),
            display_name: Some("photo.png".into()),
        };
        let value = prompt_command("", std::slice::from_ref(&image));
        assert_eq!(
            value,
            serde_json::json!({"type":"prompt", "message":"", "images":[{"type":"image", "data":"YWJj", "mimeType":"image/png"}]})
        );
        assert!(prompt_command(" text ", &[]).get("images").is_none());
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
}
