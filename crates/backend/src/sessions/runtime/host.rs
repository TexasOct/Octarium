//! Headless coordination state for one open session. The GPUI adapter owns the
//! resource entity and panel; this host owns request receipts and reservations.

use std::{collections::HashMap, time::Instant};

use minipi_domain::session::{DraftMode, PromptImage};

use crate::sessions::resource::ComposerMode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptedPrompt {
    pub request_id: String,
    pub text: String,
    pub images: Vec<PromptImage>,
    pub slot: DraftMode,
    pub queued: bool,
}

/// Only accepted transport commands enter this table. A prompt response is an
/// acceptance acknowledgement; the agent-settled event ends the turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingCommand {
    pub kind: String,
    pub cursor: bool,
    pub context: u64,
    pub deadline: Instant,
}

pub enum DeferredIntent {
    Prompt {
        text: String,
        images: Vec<PromptImage>,
        queue: bool,
        mode: ComposerMode,
    },
}

pub struct PendingIntent {
    pub intent: DeferredIntent,
    pub attempts: u8,
    pub version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptReceipt {
    pub version: u64,
    pub text: String,
    pub images: Vec<PromptImage>,
    pub queue: bool,
    pub mode: ComposerMode,
    pub request_id: Option<String>,
}

/// The agent host supplies runtime generations. This owner only reserves and
/// checks them; it cannot spawn, poll, or stop a runtime.
pub struct SessionRuntimeHost<F> {
    pub settings_context: u64,
    pub pending_settings: Option<crate::sessions::resource::settings::SettingsIntent>,
    pub pending_settings_deadline: Option<Instant>,
    pub history_refresh: bool,
    pub pending: HashMap<String, PendingCommand>,
    /// Protects an admitted queue operation through its single absolute deadline.
    pub(crate) queue_control_deadline: Option<Instant>,
    pub abort_after_clear: Option<String>,
    pub recovering_history: bool,
    pub quarantined: Option<u64>,
    pub last_feedback: Option<F>,
    pub idle_since: Option<Instant>,
    pub idle_release_generation: Option<u64>,
    pub start_token: Option<u64>,
    pub start_deadline: Option<Instant>,
    pub start_retry: Option<u8>,
    pub next_prompt_version: u64,
    pub last_prompt_delivery: Option<PromptReceipt>,
    pub pending_prompt: Option<PendingIntent>,
    /// Retained until refusal, immediate acceptance, consumption, or correlated clear.
    pub accepted_prompts: Vec<AcceptedPrompt>,
    pub(crate) queue_ids: HashMap<String, std::num::NonZeroU64>,
    next_queue_id: u64,
}

impl<F> Default for SessionRuntimeHost<F> {
    fn default() -> Self {
        Self {
            settings_context: 0,
            pending_settings: None,
            pending_settings_deadline: None,
            history_refresh: false,
            pending: HashMap::new(),
            queue_control_deadline: None,
            abort_after_clear: None,
            recovering_history: false,
            quarantined: None,
            last_feedback: None,
            idle_since: None,
            idle_release_generation: None,
            start_token: None,
            start_deadline: None,
            start_retry: None,
            next_prompt_version: 0,
            last_prompt_delivery: None,
            pending_prompt: None,
            accepted_prompts: Vec::new(),
            queue_ids: HashMap::new(),
            next_queue_id: 0,
        }
    }
}

impl<F> SessionRuntimeHost<F> {
    pub fn retain_prompt(
        &mut self,
        request_id: String,
        text: String,
        images: Vec<PromptImage>,
        queue: bool,
        mode: ComposerMode,
    ) {
        if images.is_empty() && !queue {
            return;
        }
        self.next_queue_id = self
            .next_queue_id
            .checked_add(1)
            .expect("queue identity exhausted");
        self.queue_ids.insert(
            request_id.clone(),
            std::num::NonZeroU64::new(self.next_queue_id).expect("nonzero sequence"),
        );
        self.accepted_prompts.push(AcceptedPrompt {
            request_id,
            text,
            images,
            slot: match (queue, mode) {
                (false, _) => DraftMode::Prompt,
                (true, ComposerMode::Steer) => DraftMode::Steer,
                (true, ComposerMode::FollowUp) => DraftMode::FollowUp,
            },
            queued: false,
        });
    }

    pub(crate) fn rebind_queue_id(&mut self, request: &str, sequence: std::num::NonZeroU64) {
        *self
            .queue_ids
            .get_mut(request)
            .expect("retained replay receipt") = sequence;
    }

    /// Queue events contain only text, so they cannot retire attachment ownership.
    pub fn prompt_response(
        &mut self,
        request: &str,
        success: bool,
        queued: bool,
    ) -> Option<AcceptedPrompt> {
        let index = self
            .accepted_prompts
            .iter()
            .position(|p| p.request_id == request)?;
        if success && queued {
            self.accepted_prompts[index].queued = true;
            None
        } else {
            let payload = self.accepted_prompts.remove(index);
            self.queue_ids.remove(request);
            (!success).then_some(payload)
        }
    }

    pub fn matching_prompt_request(
        &self,
        message: &minipi_domain::session::message::NormalizedMessage,
    ) -> Option<String> {
        use minipi_domain::session::message::{ContentBlock, MessageRole};
        if message.role != MessageRole::User {
            return None;
        }
        let mut text = String::new();
        let mut images = Vec::new();
        for block in &message.blocks {
            match block {
                ContentBlock::Text(part) => text.push_str(part),
                ContentBlock::Image {
                    mime_type: Some(mime),
                    data: Some(data),
                } => {
                    images.push((mime.as_str(), data.as_str()));
                }
                // Incomplete images and unrecognized content cannot prove that
                // an exact accepted payload was consumed. Raw is evidence only.
                _ => return None,
            }
        }
        self.accepted_prompts
            .iter()
            .filter(|p| {
                p.text.trim() == text
                    && p.images.len() == images.len()
                    && p.images.iter().zip(&images).all(|(image, (mime, data))| {
                        &*image.data == *data && image.mime_type == *mime
                    })
                // Retain the established product ordering for equal queued
                // payloads; no native message schema participates in custody.
            })
            .min_by_key(|p| match p.slot {
                DraftMode::Prompt => 0,
                DraftMode::Steer => 1,
                DraftMode::FollowUp => 2,
            })
            .map(|p| p.request_id.clone())
    }

    pub fn consume_prompt_request(&mut self, request: &str) {
        self.accepted_prompts.retain(|p| p.request_id != request);
        self.queue_ids.remove(request);
    }

    pub fn cleared_images(
        &mut self,
        steering: &[String],
        follow_up: &[String],
    ) -> (Vec<PromptImage>, Vec<PromptImage>) {
        let mut steer = Vec::new();
        let mut follow = Vec::new();
        for (slot, texts, images) in [
            (DraftMode::Steer, steering, &mut steer),
            (DraftMode::FollowUp, follow_up, &mut follow),
        ] {
            for text in texts {
                if let Some(index) = self
                    .accepted_prompts
                    .iter()
                    .position(|p| p.queued && p.slot == slot && p.text.trim() == text)
                {
                    let p = self.accepted_prompts.remove(index);
                    self.queue_ids.remove(&p.request_id);
                    images.extend(p.images);
                }
            }
        }
        (steer, follow)
    }

    /// Exact sources are authoritative only after a complete ordered proof in
    /// both slots. Partial caption matches cannot identify duplicate payloads.
    pub fn cleared_payload(
        &mut self,
        steering: Vec<String>,
        follow_up: Vec<String>,
    ) -> minipi_api::QueuedText {
        let proven = [
            (DraftMode::Steer, &steering),
            (DraftMode::FollowUp, &follow_up),
        ]
        .iter()
        .all(|(slot, texts)| {
            let owned: Vec<_> = self
                .accepted_prompts
                .iter()
                .filter(|p| p.queued && p.slot == *slot)
                .collect();
            owned.len() == texts.len()
                && owned
                    .iter()
                    .zip(texts.iter())
                    .all(|(p, t)| p.text.trim() == t)
        });
        if !proven {
            let mut result = minipi_api::QueuedText::default();
            for (slot, returned, texts, images) in [
                (
                    DraftMode::Steer,
                    steering,
                    &mut result.steering,
                    &mut result.steering_images,
                ),
                (
                    DraftMode::FollowUp,
                    follow_up,
                    &mut result.follow_up,
                    &mut result.follow_up_images,
                ),
            ] {
                let mut recovered = HashMap::new();
                for text in returned {
                    if let Some(credit) = recovered.get_mut(&text)
                        && *credit > 0
                    {
                        *credit -= 1;
                        continue;
                    }
                    let mut matches = 0;
                    while let Some(index) = self
                        .accepted_prompts
                        .iter()
                        .position(|p| p.queued && p.slot == slot && p.text.trim() == text)
                    {
                        let p = self.accepted_prompts.remove(index);
                        self.queue_ids.remove(&p.request_id);
                        texts.push(p.text);
                        images.extend(p.images);
                        matches += 1;
                    }
                    if matches > 0 {
                        // Ambiguous originals may all be eligible, but each
                        // accounts for only one returned caption occurrence.
                        recovered.insert(text, matches - 1);
                    } else {
                        texts.push(text);
                    }
                }
            }
            return result;
        }
        let mut result = minipi_api::QueuedText::default();
        self.accepted_prompts.retain(|p| {
            if !p.queued {
                return true;
            }
            let (texts, images) = match p.slot {
                DraftMode::Steer => (&mut result.steering, &mut result.steering_images),
                DraftMode::FollowUp => (&mut result.follow_up, &mut result.follow_up_images),
                DraftMode::Prompt => return true,
            };
            texts.push(p.text.clone());
            images.extend(p.images.iter().cloned());
            false
        });
        self.queue_ids.retain(|request, _| {
            self.accepted_prompts
                .iter()
                .any(|p| &p.request_id == request)
        });
        result
    }

    /// Reserve a start once. Only its matching outcome may clear the slot.
    pub fn reserve_start(&mut self, token: u64, deadline: Instant) -> bool {
        if self.start_token.is_some() || self.quarantined.is_some() {
            return false;
        }
        self.start_retry = None;
        self.start_token = Some(token);
        self.start_deadline = Some(deadline);
        true
    }

    pub fn finish_start(&mut self, token: u64) -> bool {
        if self.start_token != Some(token) {
            return false;
        }
        self.start_token = None;
        self.start_deadline = None;
        true
    }

    /// A refusal never inserts a phantom request. Cursor metadata is captured
    /// from the exact accepted command, not inferred from the reply payload.
    pub fn accepted(&mut self, request_id: String, kind: String, cursor: bool) {
        if matches!(
            kind.as_str(),
            "prompt" | "bash" | "clear_queue" | "resume_queue" | "abort"
        ) {
            self.idle_since = None;
        }
        self.pending.insert(
            request_id,
            PendingCommand {
                kind,
                cursor,
                context: self.settings_context,
                deadline: Instant::now() + std::time::Duration::from_secs(30),
            },
        );
        self.last_feedback = None;
    }

    pub fn correlate(&mut self, request_id: &str) -> Option<PendingCommand> {
        self.pending.remove(request_id)
    }

    /// Only the captured generation can release quarantine; events from that
    /// generation remain blocked until its stop acknowledgement or exit.
    pub fn quarantine(&mut self, generation: u64) {
        self.quarantined = Some(generation);
        self.pending.clear();
    }

    pub fn clear_after_exit(&mut self) {
        self.accepted_prompts.clear();
        self.queue_ids.clear();
        self.pending_settings = None;
        self.pending_settings_deadline = None;
        self.history_refresh = false;
        self.pending.clear();
        self.queue_control_deadline = None;
        self.abort_after_clear = None;
        self.recovering_history = false;
        self.idle_since = None;
        self.idle_release_generation = None;
    }

    pub fn defer(&mut self, intent: DeferredIntent) {
        let slot = &mut self.pending_prompt;
        let same = match (slot.as_ref().map(|pending| &pending.intent), &intent) {
            (
                Some(DeferredIntent::Prompt {
                    text: old,
                    images: old_images,
                    queue: old_queue,
                    mode: old_mode,
                }),
                DeferredIntent::Prompt {
                    text,
                    images,
                    queue,
                    mode,
                },
            ) => old == text && old_images == images && old_queue == queue && old_mode == mode,
            _ => false,
        };
        if !same {
            self.next_prompt_version = self.next_prompt_version.wrapping_add(1).max(1);
            *slot = Some(PendingIntent {
                intent,
                attempts: 0,
                version: self.next_prompt_version,
            });
        }
        self.last_feedback = None;
    }
}

#[cfg(test)]
mod queue_items;

#[cfg(test)]
mod tests;
