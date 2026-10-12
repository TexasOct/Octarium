//! Exact text synchronization; payload admission and image ownership stay with callers.

use minipi_domain::ConversationDrafts;

use super::DraftSlot;

/// Retained editor binding, staged until the approved consumer migration.
#[allow(dead_code)]
pub(super) struct DraftBinding {
    slot: DraftSlot,
    synchronized: String,
    preserve_next_resource_change: bool,
}

// Registered before consumers; remove this allowance when the panel adopts the binding.
#[allow(dead_code)]
impl DraftBinding {
    pub(super) fn new(slot: DraftSlot, text: String) -> Self {
        Self {
            slot,
            synchronized: text,
            preserve_next_resource_change: false,
        }
    }

    pub(super) fn slot(&self) -> DraftSlot {
        self.slot
    }

    /// Save pending input to its bound slot without touching images or notifying observers.
    pub(super) fn save(&mut self, editor: &str, drafts: &mut ConversationDrafts) -> bool {
        if editor == self.synchronized {
            return false;
        }
        self.synchronized = editor.to_owned();
        drafts.set_draft(self.slot.image_mode(), editor.to_owned());
        true
    }

    /// Save before rebinding. `Some` is the exact replacement to apply to the editor.
    /// The caller resolves the runtime slot and retains focus/notification policy.
    pub(super) fn rebind(
        &mut self,
        slot: DraftSlot,
        editor: &str,
        drafts: &mut ConversationDrafts,
    ) -> Option<String> {
        let edited = self.save(editor, drafts);
        if slot == self.slot && edited {
            return None;
        }
        self.slot = slot;
        let text = drafts.draft(slot.image_mode());
        self.synchronized = text.to_owned();
        (text != editor).then(|| text.to_owned())
    }

    /// Consume the refusal guard only for a resource notification, not explicit rebinding.
    pub(super) fn resource_changed(
        &mut self,
        slot: DraftSlot,
        editor: &str,
        drafts: &mut ConversationDrafts,
    ) -> Option<String> {
        if std::mem::take(&mut self.preserve_next_resource_change) {
            return None;
        }
        self.rebind(slot, editor, drafts)
    }

    /// Call after the authoritative caller restores a refused payload to the drafts.
    /// The returned text restores the submitted editor and pins its slot for one notification.
    pub(super) fn refused(&mut self, slot: DraftSlot, text: String) -> String {
        self.slot = slot;
        self.synchronized = text.clone();
        self.preserve_next_resource_change = true;
        text
    }

    /// Clear only the editor still showing the exact submitted text in its submitted slot.
    /// Call after acceptance; this never authorizes clearing the domain payload. The caller
    /// must independently use `ConversationDrafts::replace_if_matches` for text and images.
    pub(super) fn accepted(
        &mut self,
        submitted_slot: DraftSlot,
        submitted_text: &str,
        editor: &str,
    ) -> Option<String> {
        if self.slot != submitted_slot || editor != submitted_text {
            return None;
        }
        self.synchronized.clear();
        (!editor.is_empty()).then(String::new)
    }
}

#[cfg(test)]
mod tests;
