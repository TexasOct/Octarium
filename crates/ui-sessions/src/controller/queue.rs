//! Typed queue actions and restoration of genuinely returned client drafts.
use octarium_api::commands::{PromptMode, QueuePayload};
use octarium_domain::session::DraftMode;

use super::{AppContext, CommandFeedback, SessionController, SessionId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QueueTarget {
    pub generation: u64,
    pub request: String,
    pub item: Option<octarium_api::identity::QueueItemId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueueAction {
    Edit,
    Delete,
    Priority,
    Resume,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QueueCard {
    pub target: QueueTarget,
    pub mutable: bool,
    pub text: String,
    pub images: usize,
}

impl SessionController {
    /// Backend retains the original clear/abort operation and its receipts.
    pub(crate) fn stop_queue_work<C: AppContext>(
        &mut self,
        id: &SessionId,
        _cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        self.stop_work(id)
    }

    pub(crate) fn queue_action<C: AppContext>(
        &mut self,
        id: &SessionId,
        target: QueueTarget,
        action: QueueAction,
        _cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        self.backend_queue_item(id, target, action)
    }

    pub(super) fn restore_returned_queue<C: AppContext>(
        &mut self,
        id: &SessionId,
        returned: &octarium_api::QueuedText,
        cx: &mut C,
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
        self.restore_queue_payloads(id, payloads, cx);
    }

    fn restore_queue_payloads<C: AppContext>(
        &mut self,
        id: &SessionId,
        payloads: impl IntoIterator<Item = QueuePayload>,
        cx: &mut C,
    ) {
        let Some(owned) = self.sessions.get(id) else {
            return;
        };
        owned
            .panel
            .update(cx, |panel, cx| panel.prepare_queue_restoration(cx));
        owned.resource.update(cx, |r, cx| {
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
            cx.notify();
        });
    }
}
