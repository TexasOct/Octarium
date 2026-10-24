use minipi_domain::ConversationDrafts;
use minipi_domain::session::{DraftMode, PromptImage};

use super::{DraftBinding, DraftSlot};

#[test]
fn settlement_rebases_dirty_editor_over_late_restored_queue_without_old_prefix() {
    for slot in [DraftSlot::Steer, DraftSlot::FollowUp] {
        for synchronized in ["old \n\t", " \n\t", ""] {
            let mode = slot.image_mode();
            let image = PromptImage {
                mime_type: "image/png".into(),
                data: "late".into(),
                display_name: None,
            };
            let mut drafts = ConversationDrafts {
                prompt: "saved prompt \n\t".into(),
                ..ConversationDrafts::default()
            };
            drafts.set_draft(mode, synchronized.into());
            let mut binding = DraftBinding::new(slot, synchronized.into());
            drafts.restore_payload(
                mode,
                "returned \n\t".into(),
                vec![image.clone(), image.clone()],
            );
            let change =
                binding.resource_changed(DraftSlot::Prompt, "new visible \n\t", &mut drafts, true);
            assert_eq!(
                change.replacement.as_deref(),
                Some("new visible \n\t\n\nreturned \n\t\n\nsaved prompt \n\t")
            );
            assert_eq!(
                drafts.prompt,
                "new visible \n\t\n\nreturned \n\t\n\nsaved prompt \n\t"
            );
            assert_eq!(drafts.prompt_images, vec![image.clone(), image]);
            assert_eq!(binding.slot(), DraftSlot::Prompt);
            assert!(drafts.draft(mode).is_empty());
            assert!(drafts.draft_images(mode).is_empty());
        }
    }
}

#[test]
fn ineligible_notification_consumes_refusal_without_rebinding_or_saving() {
    let mut drafts = ConversationDrafts {
        prompt: "refused".into(),
        steer: "queued".into(),
        ..ConversationDrafts::default()
    };
    let mut binding = DraftBinding::new(DraftSlot::Prompt, "refused".into());
    binding.refused(DraftSlot::Prompt, "refused".into());
    let change = binding.resource_changed(DraftSlot::Steer, "new edit", &mut drafts, false);
    assert!(change.preserved);
    assert_eq!(change.replacement, None);
    assert_eq!(binding.slot(), DraftSlot::Prompt);
    assert_eq!(drafts.prompt, "refused");
    let change = binding.resource_changed(DraftSlot::Steer, "new edit", &mut drafts, false);
    assert!(!change.preserved);
    assert_eq!(change.replacement, None);
    assert_eq!(binding.slot(), DraftSlot::Prompt);
    assert_eq!(drafts.prompt, "refused");
    let change = binding.resource_changed(DraftSlot::Steer, "new edit", &mut drafts, true);
    assert!(!change.preserved);
    assert_eq!(change.replacement, Some("queued".into()));
    assert_eq!(binding.slot(), DraftSlot::Steer);
    assert_eq!(drafts.prompt, "new edit");
}

#[test]
fn same_slot_new_input_wins_over_late_resource_update() {
    let mut drafts = ConversationDrafts::default();
    let mut binding = DraftBinding::new(DraftSlot::Prompt, "old".into());
    drafts.prompt = "late update".into();
    assert_eq!(
        binding
            .resource_changed(DraftSlot::Prompt, "new input", &mut drafts, true)
            .replacement,
        None
    );
    assert_eq!(drafts.prompt, "new input");
    drafts.prompt = "restored".into();
    assert_eq!(
        binding
            .resource_changed(DraftSlot::Prompt, "new input", &mut drafts, true)
            .replacement,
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
        binding
            .resource_changed(DraftSlot::Prompt, "steering", &mut drafts, true)
            .replacement,
        Some("steering\n\nsaved prompt".into())
    );
    assert_eq!(binding.slot(), DraftSlot::Prompt);
    assert!(binding.save("steering\n\nsaved prompt!", &mut drafts));
    assert_eq!(drafts.prompt, "steering\n\nsaved prompt!");
    assert_eq!(drafts.steer, "");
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
        binding
            .resource_changed(DraftSlot::Steer, &editor, &mut drafts, true)
            .replacement,
        None
    );
    assert_eq!(binding.slot(), DraftSlot::Prompt);
    assert_eq!(drafts.prompt, "refused");
    assert_eq!(
        binding
            .resource_changed(DraftSlot::Steer, "refused!", &mut drafts, true)
            .replacement,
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
