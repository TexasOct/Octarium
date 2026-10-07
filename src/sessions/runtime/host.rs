//! Headless coordination state for one open session. The GPUI adapter owns the
//! resource entity and panel; this host owns request receipts and reservations.

use std::collections::HashMap;
use std::time::Instant;

use crate::sessions::resource::ComposerMode;

/// Only accepted transport commands enter this table. A prompt response is an
/// acceptance acknowledgement; the agent-settled event ends the turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingCommand {
    pub(crate) kind: String,
    pub(crate) cursor: bool,
    pub(crate) context: u64,
    pub(crate) deadline: Instant,
}

pub(crate) enum DeferredIntent {
    Prompt {
        text: String,
        queue: bool,
        mode: ComposerMode,
    },
    #[cfg_attr(not(test), allow(dead_code))]
    Rename(String),
}

pub(crate) struct PendingIntent {
    pub(crate) intent: DeferredIntent,
    pub(crate) attempts: u8,
    pub(crate) version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PromptReceipt {
    pub version: u64,
    pub text: String,
    pub queue: bool,
    pub mode: ComposerMode,
    pub request_id: Option<String>,
}

/// Pi's supervisor supplies process generations. This host only reserves and
/// checks them; it cannot spawn, poll, or stop a process.
pub(crate) struct SessionRuntimeHost<F> {
    pub(crate) settings_context: u64,
    pub(crate) pending_settings: Option<crate::sessions::resource::settings::SettingsIntent>,
    pub(crate) pending_settings_deadline: Option<Instant>,
    pub(crate) history_refresh: bool,
    pub(crate) pending: HashMap<String, PendingCommand>,
    pub(crate) abort_after_clear: Option<String>,
    pub(crate) recovering_history: bool,
    pub(crate) quarantined: Option<u64>,
    pub(crate) last_feedback: Option<F>,
    pub(crate) idle_since: Option<Instant>,
    pub(crate) idle_release_generation: Option<u64>,
    pub(crate) start_token: Option<u64>,
    pub(crate) start_deadline: Option<Instant>,
    pub(crate) start_retry: Option<u8>,
    pub(crate) next_prompt_version: u64,
    pub(crate) last_prompt_delivery: Option<PromptReceipt>,
    pub(crate) pending_prompt: Option<PendingIntent>,
    pub(crate) pending_rename: Option<PendingIntent>,
}

impl<F> Default for SessionRuntimeHost<F> {
    fn default() -> Self {
        Self {
            settings_context: 0,
            pending_settings: None,
            pending_settings_deadline: None,
            history_refresh: false,
            pending: HashMap::new(),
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
            pending_rename: None,
        }
    }
}

impl<F> SessionRuntimeHost<F> {
    /// Reserve a start once. Only its matching outcome may clear the slot.
    pub(crate) fn reserve_start(&mut self, token: u64, deadline: Instant) -> bool {
        if self.start_token.is_some() || self.quarantined.is_some() {
            return false;
        }
        self.start_retry = None;
        self.start_token = Some(token);
        self.start_deadline = Some(deadline);
        true
    }

    pub(crate) fn finish_start(&mut self, token: u64) -> bool {
        if self.start_token != Some(token) {
            return false;
        }
        self.start_token = None;
        self.start_deadline = None;
        true
    }

    /// A refusal never inserts a phantom request. Cursor metadata is captured
    /// from the exact accepted command, not inferred from the reply payload.
    pub(crate) fn accepted(&mut self, request_id: String, kind: String, cursor: bool) {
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

    pub(crate) fn correlate(&mut self, request_id: &str) -> Option<PendingCommand> {
        self.pending.remove(request_id)
    }

    /// Only the captured generation can release quarantine; events from that
    /// generation remain blocked until its stop acknowledgement or exit.
    pub(crate) fn quarantine(&mut self, generation: u64) {
        self.quarantined = Some(generation);
        self.pending.clear();
    }

    pub(crate) fn clear_after_exit(&mut self) {
        self.pending_settings = None;
        self.pending_settings_deadline = None;
        self.history_refresh = false;
        self.pending.clear();
        self.abort_after_clear = None;
        self.recovering_history = false;
        self.idle_since = None;
        self.idle_release_generation = None;
    }

    pub(crate) fn defer(&mut self, intent: DeferredIntent) {
        let slot = match intent {
            DeferredIntent::Prompt { .. } => &mut self.pending_prompt,
            DeferredIntent::Rename(_) => &mut self.pending_rename,
        };
        let same = match (slot.as_ref().map(|pending| &pending.intent), &intent) {
            (
                Some(DeferredIntent::Prompt {
                    text: old,
                    queue: old_queue,
                    mode: old_mode,
                }),
                DeferredIntent::Prompt { text, queue, mode },
            ) => old == text && old_queue == queue && old_mode == mode,
            (Some(DeferredIntent::Rename(old)), DeferredIntent::Rename(name)) => old == name,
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
