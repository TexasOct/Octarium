//! Worker-local occurrence custody. IDs are allocated on hydration/append, never
//! inferred from image equality or a mutable display position. Not persisted.
use octarium_api::SessionKey;
use octarium_domain::{
    ConversationDrafts,
    session::{DraftMode, PromptImage},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AttachmentView {
    pub(crate) occurrence: u64,
    pub(crate) name: String,
    pub(crate) mime_type: String,
    pub(crate) encoded_bytes: usize,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct RemoveAttachment {
    pub(crate) key: SessionKey,
    pub(crate) slot: DraftMode,
    pub(crate) binding: u64,
    pub(crate) restoration: u64,
    pub(crate) occurrence: u64,
}

#[derive(Default)]
pub(super) struct Attachments {
    next: u64,
    prompt: Vec<u64>,
    steer: Vec<u64>,
    follow_up: Vec<u64>,
}
impl Attachments {
    pub(super) fn ids(&self, slot: DraftMode) -> &[u64] {
        match slot {
            DraftMode::Prompt => &self.prompt,
            DraftMode::Steer => &self.steer,
            DraftMode::FollowUp => &self.follow_up,
        }
    }
    fn ids_mut(&mut self, slot: DraftMode) -> &mut Vec<u64> {
        match slot {
            DraftMode::Prompt => &mut self.prompt,
            DraftMode::Steer => &mut self.steer,
            DraftMode::FollowUp => &mut self.follow_up,
        }
    }
    pub(super) fn hydrate(&mut self, drafts: &ConversationDrafts) {
        for slot in [DraftMode::Prompt, DraftMode::Steer, DraftMode::FollowUp] {
            self.ids_mut(slot).clear();
            self.append(slot, drafts.draft_images(slot).len());
        }
    }
    pub(super) fn append(&mut self, slot: DraftMode, count: usize) {
        for _ in 0..count {
            self.next = self
                .next
                .checked_add(1)
                .expect("attachment occurrence exhausted");
            let id = self.next;
            self.ids_mut(slot).push(id);
        }
    }
    pub(super) fn settle(&mut self, source: DraftMode) {
        let mut moved = std::mem::take(self.ids_mut(source));
        moved.append(&mut self.prompt);
        self.prompt = moved;
    }
    pub(super) fn remove(
        &mut self,
        drafts: &mut ConversationDrafts,
        slot: DraftMode,
        occurrence: u64,
    ) -> bool {
        let Some(index) = self.ids(slot).iter().position(|id| *id == occurrence) else {
            return false;
        };
        let mut images = drafts.draft_images(slot).to_vec();
        images.remove(index);
        self.ids_mut(slot).remove(index);
        drafts.set_draft_images(slot, images);
        true
    }
    pub(super) fn views(&self, slot: DraftMode, images: &[PromptImage]) -> Vec<AttachmentView> {
        assert_eq!(self.ids(slot).len(), images.len());
        self.ids(slot)
            .iter()
            .zip(images)
            .map(|(id, image)| AttachmentView {
                occurrence: *id,
                name: image.display_name.clone().unwrap_or_else(|| "Image".into()),
                mime_type: image.mime_type.clone(),
                encoded_bytes: image.data.len(),
            })
            .collect()
    }
}
