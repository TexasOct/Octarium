use std::sync::Arc;

mod target;
pub use target::{CommandTarget, CommandTargetError, TargetedCommand, targeted_command};
mod validation;
pub use validation::{PromptContentBudget, PromptInputError, PromptInputPolicy};

/// Encoded image bytes retained by a composer or an accepted prompt.
#[derive(Clone, PartialEq, Eq)]
pub struct PromptImage {
    pub mime_type: String,
    pub data: Arc<str>,
    pub display_name: Option<String>,
}

impl std::fmt::Debug for PromptImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PromptImage")
            .field("mime_type", &self.mime_type)
            .field("encoded_bytes", &self.data.len())
            .field("display_name", &self.display_name)
            .finish()
    }
}

/// Selects a retained draft independently of the runtime's current state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftMode {
    Prompt,
    Steer,
    FollowUp,
}

#[cfg(test)]
mod tests;
