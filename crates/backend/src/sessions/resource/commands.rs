//! Client-recorded slash commands for user-message display.
//!
//! Pi expands a prompt-template command before it persists the user message, so
//! the command itself never enters session data. A prompt this client submits
//! therefore records its `/name` display form and pairs it with the first user
//! message Pi publishes afterwards. The label becomes ordinary message text in
//! the transcript; provider content, `raw` and source Copy stay untouched.
//!
//! Only names Pi reported with source `prompt` are labelled. Extension commands
//! execute without a user message and unknown commands pass through literally,
//! so neither can borrow a stale label.
use minipi_domain::session::{
    conversation::{HistoryApplyMode, HistoryEffect},
    history::{HistoryBatch, SessionEntryKind},
    message::{ContentBlock, MessageRole, MessageVisibility, NormalizedMessage},
};

use super::SessionResource;

/// Bounded submissions a stalled producer may owe a message for.
const MAX_PENDING_COMMANDS: usize = 32;

impl SessionResource {
    /// Retain Pi's prompt-template names for display labelling.
    pub fn cache_prompt_commands(&mut self, names: impl IntoIterator<Item = String>) {
        self.prompt_commands = names.into_iter().collect();
    }

    /// Remember the display form of the prompt this submission will expand.
    /// `version` identifies the exact unsent slot so a refusal can withdraw it.
    pub fn note_command_submission(&mut self, version: u64, name: &str) {
        if !self.prompt_commands.contains(name) {
            return;
        }
        self.pending_commands
            .push_back((version, format!("/{name}")));
        if self.pending_commands.len() > MAX_PENDING_COMMANDS {
            self.pending_commands.pop_front();
        }
    }

    /// This exact submission produced no user message; withdraw its label
    /// without disturbing commands that still await their own message.
    pub fn withdraw_command_submission(&mut self, version: u64) {
        self.pending_commands
            .retain(|(pending, _)| *pending != version);
    }

    /// Attach the display command to the user message Pi just published. Only a
    /// visible user prompt consumes an owed submission, and a literal command Pi
    /// passed through already shows itself as ordinary text.
    pub(super) fn label_live_user_message(&mut self, message: &mut NormalizedMessage) {
        let Some(key) = user_text_key(message) else {
            return;
        };
        if let Some(label) = self.command_labels.get(&key) {
            message.command = Some(label.clone());
            return;
        }
        let Some((_, label)) = self.pending_commands.pop_front() else {
            return;
        };
        if key.starts_with(&label) {
            return;
        }
        message.command = Some(label.clone());
        self.command_labels.insert(key, label);
    }

    /// Project a history batch with the labels this client already paired.
    pub fn apply_labeled_history_batch(
        &mut self,
        mut batch: HistoryBatch,
        mode: HistoryApplyMode,
    ) -> Vec<HistoryEffect> {
        self.label_known_user_messages(&mut batch);
        // Keep the existing history-source invalidation fence: a prompt prepared
        // against older history must not be delivered after this projection.
        self.conversation_mut().apply_history_batch(batch, mode)
    }

    /// Replayed history only restores labels this client already paired. A
    /// replay must never consume a submission that still awaits its message.
    fn label_known_user_messages(&mut self, batch: &mut HistoryBatch) {
        for entry in &mut batch.entries {
            if let SessionEntryKind::Message(message) = &mut entry.kind
                && let Some(key) = user_text_key(message)
                && let Some(label) = self.command_labels.get(&key)
            {
                message.command = Some(label.clone());
            }
        }
    }
}

/// The command name a submitted prompt starts with, e.g. `trellis-start`.
/// Paths and other first tokens containing `/` are not commands.
pub(crate) fn command_name(text: &str) -> Option<&str> {
    let token = text.split_whitespace().next()?;
    let name = token.strip_prefix('/')?;
    (!name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b':') || c >= 0x80))
    .then_some(name)
}

/// The persisted user text Pi produced for this message. Assistant, tool and
/// hidden messages have no command display.
fn user_text_key(message: &NormalizedMessage) -> Option<String> {
    if message.role != MessageRole::User || message.visibility != MessageVisibility::Visible {
        return None;
    }
    let mut text = String::new();
    for block in message.content_blocks() {
        if let ContentBlock::Text(part) = block {
            text.push_str(part);
        }
    }
    (!text.trim().is_empty()).then_some(text)
}
