use minipi_domain::ConversationDrafts;
use minipi_domain::session::{DraftMode, PromptImage};

use super::{DraftBinding, DraftSlot};

#[test]
fn same_slot_new_input_wins_over_late_resource_update() {
    let mut drafts = ConversationDrafts::default();
    let mut binding = DraftBinding::new(DraftSlot::Prompt, "old".into());
    drafts.prompt = "late update".into();
    assert_eq!(
        binding.resource_changed(DraftSlot::Prompt, "new input", &mut drafts),
        None
    );
    assert_eq!(drafts.prompt, "new input");
    drafts.prompt = "restored".into();
    assert_eq!(
        binding.resource_changed(DraftSlot::Prompt, "new input", &mut drafts),
        Some("restored".into())
    );
}

#[test]
fn independent_slots_round_trip_without_copying_images() {
    let mut drafts = ConversationDrafts::default();
    drafts.prompt_images.push(PromptImage {
        mime_type: "image/png".into(),
        data: "payload".into(),
        display_name: None,
    });
    let image_address = drafts.prompt_images.as_ptr();
    let mut binding = DraftBinding::new(DraftSlot::Prompt, String::new());
    assert_eq!(
        binding.rebind(DraftSlot::Steer, "prompt", &mut drafts),
        Some(String::new())
    );
    assert_eq!(
        binding.rebind(DraftSlot::FollowUp, "steer", &mut drafts),
        Some(String::new())
    );
    assert_eq!(
        binding.rebind(DraftSlot::Prompt, "later", &mut drafts),
        Some("prompt".into())
    );
    assert_eq!(
        binding.rebind(DraftSlot::Steer, "prompt", &mut drafts),
        Some("steer".into())
    );
    assert_eq!(
        binding.rebind(DraftSlot::FollowUp, "steer", &mut drafts),
        Some("later".into())
    );
    assert_eq!(drafts.prompt_images.as_ptr(), image_address);
    assert_eq!(drafts.prompt_images[0].data.as_ref(), "payload");
    assert!(drafts.steer_images.is_empty());
    assert!(drafts.follow_up_images.is_empty());
}

#[test]
fn running_to_settled_rebinds_before_next_keystroke() {
    let mut drafts = ConversationDrafts {
        prompt: "saved prompt".into(),
        ..ConversationDrafts::default()
    };
    let mut binding = DraftBinding::new(DraftSlot::Steer, String::new());
    assert_eq!(
        binding.resource_changed(DraftSlot::Prompt, "steering", &mut drafts),
        Some("saved prompt".into())
    );
    assert_eq!(binding.slot(), DraftSlot::Prompt);
    assert!(binding.save("saved prompt!", &mut drafts));
    assert_eq!(drafts.prompt, "saved prompt!");
    assert_eq!(drafts.steer, "steering");
}

#[test]
fn refusal_preserves_submitted_slot_for_one_resource_notification() {
    let mut drafts = ConversationDrafts {
        prompt: "refused".into(),
        steer: "queued".into(),
        ..ConversationDrafts::default()
    };
    let mut binding = DraftBinding::new(DraftSlot::Prompt, "refused".into());
    let editor = binding.refused(DraftSlot::Prompt, "refused".into());
    assert_eq!(
        binding.resource_changed(DraftSlot::Steer, &editor, &mut drafts),
        None
    );
    assert_eq!(binding.slot(), DraftSlot::Prompt);
    assert_eq!(drafts.prompt, "refused");
    assert_eq!(
        binding.resource_changed(DraftSlot::Steer, "refused!", &mut drafts),
        Some("queued".into())
    );
    assert_eq!(drafts.prompt, "refused!");
    assert_eq!(binding.slot(), DraftSlot::Steer);
}

#[test]
fn exact_whitespace_is_saved_and_acceptance_requires_slot_and_text() {
    let mut drafts = ConversationDrafts::default();
    let mut binding = DraftBinding::new(DraftSlot::Prompt, "text".into());
    assert!(binding.save("text \n\t", &mut drafts));
    assert_eq!(drafts.prompt, "text \n\t");
    assert!(!binding.save("text \n\t", &mut drafts));
    assert_eq!(
        binding.accepted(DraftSlot::Prompt, "text", "text \n\t"),
        None
    );
    assert_eq!(
        binding.accepted(DraftSlot::Steer, "text \n\t", "text \n\t"),
        None
    );
    assert!(drafts.replace_if_matches(DraftMode::Prompt, "text \n\t", &[], String::new(), vec![]));
    assert_eq!(
        binding.accepted(DraftSlot::Prompt, "text \n\t", "text \n\t"),
        Some(String::new())
    );
    assert_eq!(binding.rebind(DraftSlot::Prompt, "", &mut drafts), None);
    assert_eq!(drafts.prompt, "");
}
