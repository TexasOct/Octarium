//! Headless coordination state for one open session. The GPUI adapter owns the
//! resource entity and panel; this host owns request receipts and reservations.

use std::collections::HashMap;
use std::time::Instant;

use crate::sessions::resource::ComposerMode;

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
    pub queue: bool,
    pub mode: ComposerMode,
    pub request_id: Option<String>,
}

/// Pi's supervisor supplies process generations. This host only reserves and
/// checks them; it cannot spawn, poll, or stop a process.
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
        }
    }
}

impl<F> SessionRuntimeHost<F> {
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
        if matches!(kind.as_str(), "prompt" | "bash" | "clear_queue" | "abort") {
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
                    queue: old_queue,
                    mode: old_mode,
                }),
                DeferredIntent::Prompt { text, queue, mode },
            ) => old == text && old_queue == queue && old_mode == mode,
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
mod tests {
    use super::*;

    #[test]
    fn accepted_requests_and_start_reservations_are_exact() {
        let mut host = SessionRuntimeHost::<()>::default();
        let now = Instant::now();
        assert!(host.reserve_start(4, now));
        assert!(!host.reserve_start(5, now));
        assert!(!host.finish_start(5));
        assert!(host.finish_start(4));
        assert!(host.correlate("unaccepted").is_none());
        host.accepted("id".into(), "get_entries".into(), true);
        assert!(host.correlate("id").unwrap().cursor);
        assert!(host.correlate("id").is_none());
        host.quarantine(4);
        assert!(!host.reserve_start(6, now));
    }

    #[test]
    fn exact_deferred_prompt_survives_duplicate_then_changes_version() {
        let mut host = SessionRuntimeHost::<()>::default();
        let prompt = |text: &str| DeferredIntent::Prompt {
            text: text.into(),
            queue: false,
            mode: ComposerMode::Steer,
        };
        host.defer(prompt(" a "));
        let version = host.pending_prompt.as_ref().unwrap().version;
        host.defer(prompt(" a "));
        assert_eq!(host.pending_prompt.as_ref().unwrap().version, version);
        host.defer(prompt("a"));
        assert_ne!(host.pending_prompt.as_ref().unwrap().version, version);
    }
}
