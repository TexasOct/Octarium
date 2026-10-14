//! Exact text synchronization; payload admission and image ownership stay with callers.

use minipi_domain::ConversationDrafts;
use minipi_domain::session::{DraftMode, PromptImage};

use super::DraftSlot;

/// Retained editor binding for the panel-owned textarea.
pub(super) struct DraftBinding {
    slot: DraftSlot,
    synchronized: String,
    preserve_next_resource_change: bool,
}

pub(super) struct ResourceChange {
    pub(super) preserved: bool,
    pub(super) replacement: Option<String>,
}

/// Reuse payload restoration while retaining blank captions authored in the editor.
fn restore_visible_prompt(drafts: &mut ConversationDrafts, text: String, images: Vec<PromptImage>) {
    let current = drafts.prompt.clone();
    drafts.restore_payload(DraftMode::Prompt, text.clone(), images);
    if current != text && (current.trim().is_empty() || text.trim().is_empty()) {
        drafts.prompt = match (current.is_empty(), text.is_empty()) {
            (true, _) => text,
            (_, true) => current,
            _ => format!("{current}\n\n{text}"),
        };
    }
}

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

    /// Runtime settlement carries the visible queue payload into ordinary Prompt.
    /// Explicit queue-mode selection continues to use `rebind`'s independent slots.
    pub(super) fn reconcile(
        &mut self,
        slot: DraftSlot,
        editor: &str,
        drafts: &mut ConversationDrafts,
    ) -> Option<String> {
        if self.slot != DraftSlot::Prompt && slot == DraftSlot::Prompt {
            let source = self.slot.image_mode();
            let text = drafts.draft(source).to_owned();
            let images = drafts.draft_images(source).to_vec();
            let prompt = drafts.prompt.clone();
            let prompt_images = drafts.prompt_images.clone();
            let edited = editor != self.synchronized;
            drafts.prompt = if edited {
                editor.to_owned()
            } else {
                text.clone()
            };
            drafts.prompt_images = images.clone();
            if edited && text != self.synchronized {
                // restore_payload appends returned work after the synchronized
                // caption with two newlines. Rebase that suffix onto the visible
                // edit instead of duplicating the old synchronized caption.
                let returned = if self.synchronized.trim().is_empty() {
                    text.as_str()
                } else {
                    text.strip_prefix(&self.synchronized)
                        .and_then(|suffix| suffix.strip_prefix("\n\n"))
                        .unwrap_or(&text)
                };
                restore_visible_prompt(drafts, returned.to_owned(), Vec::new());
            }
            restore_visible_prompt(drafts, prompt, prompt_images);
            drafts.replace_if_matches(source, &text, &images, String::new(), Vec::new());
            // Rebinding must not write the dirty editor over the consumed source.
            self.synchronized = editor.to_owned();
        }
        self.rebind(slot, editor, drafts)
    }

    /// Consume the refusal guard only for a resource notification, not explicit rebinding.
    pub(super) fn resource_changed(
        &mut self,
        slot: DraftSlot,
        editor: &str,
        drafts: &mut ConversationDrafts,
        synchronize: bool,
    ) -> ResourceChange {
        let settling = self.slot != DraftSlot::Prompt && slot == DraftSlot::Prompt;
        if std::mem::take(&mut self.preserve_next_resource_change) && !settling {
            return ResourceChange {
                preserved: true,
                replacement: None,
            };
        }
        ResourceChange {
            preserved: false,
            replacement: synchronize
                .then(|| self.reconcile(slot, editor, drafts))
                .flatten(),
        }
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
