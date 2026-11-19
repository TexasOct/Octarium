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

/// Client-local text-file attachment. Adapters receive its frozen, JSON-framed
/// text at Send, never a local filesystem path or image-disguised bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct PromptFile {
    pub name: String,
    pub text: Arc<str>,
}
impl std::fmt::Debug for PromptFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PromptFile")
            .field("name", &self.name)
            .field("bytes", &self.text.len())
            .finish()
    }
}

/// Exact, ordered text-file framing shared by normal Send and reservation preflight.
/// No paths are read and duplicate occurrences are not deduplicated.
pub fn prompt_delivery_text(caption: &str, files: &[PromptFile]) -> String {
    if files.is_empty() {
        return caption.to_owned();
    }
    let files: Vec<_> = files
        .iter()
        .map(|file| serde_json::json!({"name": file.name, "text": file.text.as_ref()}))
        .collect();
    format!(
        "{caption}\n\nAttached UTF-8 files (JSON):\n{}",
        serde_json::to_string(&files).expect("string serialization")
    )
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
