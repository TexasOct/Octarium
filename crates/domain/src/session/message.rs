use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtensionNotificationLevel {
    Info,
    Warning,
    Error,
    Unknown(String),
}

impl ExtensionNotificationLevel {
    pub fn from_notify_type(value: Option<String>) -> Self {
        let Some(value) = value else {
            return Self::Info;
        };
        if value.eq_ignore_ascii_case("info") {
            Self::Info
        } else if value.eq_ignore_ascii_case("warning") {
            Self::Warning
        } else if value.eq_ignore_ascii_case("error") {
            Self::Error
        } else {
            Self::Unknown(value)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtensionRequest {
    pub id: String,
    pub method: ExtensionMethod,
    pub title: Option<String>,
    pub message: Option<String>,
    pub options: Vec<String>,
    pub placeholder: Option<String>,
    pub prefill: Option<String>,
    pub timeout_ms: Option<u64>,
    pub raw: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtensionMethod {
    Select,
    Confirm,
    Input,
    Editor,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MessageDelta {
    Text {
        index: usize,
        delta: String,
    },
    Thinking {
        index: usize,
        delta: String,
    },
    TextEnd {
        index: usize,
        content: String,
    },
    ThinkingEnd {
        index: usize,
        content: String,
    },
    ToolStart {
        index: usize,
        id: String,
        name: String,
    },
    ToolArguments {
        index: usize,
        delta: String,
    },
    ToolEnd {
        index: usize,
        block: ContentBlock,
    },
    Unknown(Value),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageVisibility {
    Visible,
    Hidden,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageRole {
    System,
    User,
    Assistant,
    ToolResult,
    BashExecution,
    Custom(String),
    BranchSummary,
    CompactionSummary,
    Unknown(String),
}

impl MessageRole {
    pub fn label(&self) -> &str {
        match self {
            Self::System => "System",
            Self::User => "You",
            Self::Assistant => "Pi",
            Self::ToolResult => "Tool result",
            Self::BashExecution => "Bash",
            Self::Custom(name) => name,
            Self::BranchSummary => "Branch summary",
            Self::CompactionSummary => "Compaction summary",
            Self::Unknown(name) => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ContentBlock {
    Text(String),
    Thinking(String),
    ToolCall {
        id: String,
        name: String,
        arguments: Value,
        argument_buffer: String,
    },
    Image {
        mime_type: Option<String>,
        /// The base64 payload exactly as Pi sent it. Presentation decodes it
        /// once per source revision while preparing the row; the domain keeps
        /// the wire value so a malformed payload stays distinguishable from an
        /// absent one.
        data: Option<String>,
    },
    Unknown(Value),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NormalizedMessage {
    pub role: MessageRole,
    pub visibility: MessageVisibility,
    pub blocks: Vec<ContentBlock>,
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    pub is_error: bool,
    pub stop_reason: Option<String>,
    pub error_message: Option<String>,
    pub custom_type: Option<String>,
    pub details: Option<Value>,
    pub raw: Value,
    pub detached_tool: Option<super::activity::ToolActivityProjection>,
    pub detached_custom: Option<Vec<super::activity::DetachedActivitySnapshot>>,
}

impl NormalizedMessage {
    pub fn new(role: MessageRole, blocks: Vec<ContentBlock>, raw: Value) -> Self {
        Self {
            role,
            visibility: MessageVisibility::Visible,
            blocks,
            tool_call_id: None,
            tool_name: None,
            is_error: false,
            stop_reason: None,
            error_message: None,
            custom_type: None,
            details: None,
            raw,
            detached_tool: None,
            detached_custom: None,
        }
    }

    pub fn content_blocks(&self) -> &[ContentBlock] {
        &self.blocks
    }

    pub fn was_aborted(&self) -> bool {
        self.stop_reason.as_deref() == Some("aborted")
    }

    pub fn failure_message(&self) -> Option<&str> {
        self.error_message
            .as_deref()
            .filter(|message| !message.trim().is_empty())
    }

    pub fn was_failed(&self) -> bool {
        !self.was_aborted()
            && (self.is_error
                || self.stop_reason.as_deref() == Some("error")
                || self.failure_message().is_some())
    }

    pub fn plain_text(&self) -> String {
        let mut parts = Vec::new();
        for block in &self.blocks {
            match block {
                ContentBlock::Text(text) => parts.push(text.clone()),
                ContentBlock::Thinking(text) => parts.push(format!("Thinking: {text}")),
                ContentBlock::ToolCall { name, .. } => parts.push(format!("Tool: {name}")),
                ContentBlock::Image { .. } => parts.push("[image]".into()),
                ContentBlock::Unknown(_) => parts.push("[unknown content]".into()),
            }
        }
        parts.join("\n")
    }
}
