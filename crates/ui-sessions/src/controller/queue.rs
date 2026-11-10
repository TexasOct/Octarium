//! Typed queue actions and restoration of genuinely returned client drafts.
use octarium_api::commands::{PromptMode, QueuePayload};
use octarium_domain::session::DraftMode;

use super::{CommandFeedback, SessionController, SessionId};
use crate::host::{QueueAction, QueueTarget, SessionHost, SessionPanelPort, SessionResourceHandle};

impl<H: SessionHost + 'static> SessionController<H> {
    /// Backend retains the original clear/abort operation and its receipts.
    pub(crate) fn stop_queue_work(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        self.stop_work(id)
    }

    pub(crate) fn queue_action(
        &mut self,
        id: &SessionId,
        target: QueueTarget,
        action: QueueAction,
    ) -> Result<(), CommandFeedback> {
        self.backend_queue_item(id, target, action)
    }

    pub(super) fn restore_returned_queue(
        &mut self,
        id: &SessionId,
        returned: &octarium_api::QueuedText,
    ) {
        let payloads = [
            (
                PromptMode::Steer,
                &returned.steering,
                &returned.steering_images,
            ),
            (
                PromptMode::FollowUp,
                &returned.follow_up,
                &returned.follow_up_images,
            ),
        ]
        .into_iter()
        .filter(|(_, texts, images)| !texts.is_empty() || !images.is_empty())
        .map(|(mode, texts, images)| QueuePayload {
            text: texts.join("\n\n"),
            images: images.clone(),
            mode,
        });
        self.restore_queue_payloads(id, payloads);
    }

    fn restore_queue_payloads(
        &mut self,
        id: &SessionId,
        payloads: impl IntoIterator<Item = QueuePayload>,
    ) {
        let Some(owned) = self.sessions.get(id) else {
            return;
        };
        owned.panel.prepare_queue_restoration();
        owned.resource.update(|r| {
            for p in payloads {
                // Distinct returned owners retain duplicate text and images.
                let slot = if !r.uses_queue_drafts() {
                    DraftMode::Prompt
                } else if p.mode == PromptMode::Steer {
                    DraftMode::Steer
                } else {
                    DraftMode::FollowUp
                };
                let drafts = r.drafts_mut();
                let current = drafts.draft(slot).to_owned();
                let current_images = drafts.draft_images(slot).to_vec();
                let text = match (current.is_empty(), p.text.is_empty()) {
                    (true, _) => p.text,
                    (_, true) => current.clone(),
                    _ => format!("{current}\n\n{}", p.text),
                };
                let mut images = current_images.clone();
                images.extend(p.images);
                drafts.replace_if_matches(slot, &current, &current_images, text, images);
            }
        });
        self.host.notify();
    }
}
