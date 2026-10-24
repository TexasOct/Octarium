use std::sync::Arc;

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

impl PromptImage {
    pub fn wire_value(&self) -> serde_json::Value {
        serde_json::json!({"type": "image", "data": &*self.data, "mimeType": self.mime_type})
    }
}

/// Selects a retained draft independently of the runtime's current state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftMode {
    Prompt,
    Steer,
    FollowUp,
}

pub fn prompt_command(text: &str, images: &[PromptImage]) -> serde_json::Value {
    let mut command = serde_json::json!({"type": "prompt", "message": text.trim()});
    if !images.is_empty() {
        command["images"] = images.iter().map(PromptImage::wire_value).collect();
    }
    command
}

#[cfg(test)]
mod tests;
