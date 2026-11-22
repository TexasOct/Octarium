use serde::{Deserialize, Serialize};

macro_rules! command_kinds {
    ($($variant:ident => $name:literal),+ $(,)?) => {
        /// Pi command names, including names introduced by future protocol versions.
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(from = "String", into = "String")]
        pub enum CommandKind {
            $($variant,)+
            Unknown(String),
        }

        impl CommandKind {
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $name,)+
                    Self::Unknown(name) => name,
                }
            }
        }

        impl From<&str> for CommandKind {
            fn from(name: &str) -> Self {
                match name {
                    $($name => Self::$variant,)+
                    name => Self::Unknown(name.to_owned()),
                }
            }
        }

        impl From<String> for CommandKind {
            fn from(name: String) -> Self {
                match name.as_str() {
                    $($name => Self::$variant,)+
                    _ => Self::Unknown(name),
                }
            }
        }

        impl From<CommandKind> for String {
            fn from(kind: CommandKind) -> Self {
                match kind {
                    $(CommandKind::$variant => $name.to_owned(),)+
                    CommandKind::Unknown(name) => name,
                }
            }
        }
    };
}

command_kinds! {
    Prompt => "prompt",
    Bash => "bash",
    GetState => "get_state",
    GetCommands => "get_commands",
    GetEntries => "get_entries",
    GetAvailableModels => "get_available_models",
    SetModel => "set_model",
    GetAvailableThinkingLevels => "get_available_thinking_levels",
    SetThinkingLevel => "set_thinking_level",
    SetSessionName => "set_session_name",
    Compact => "compact",
    ClearQueue => "clear_queue",
    Abort => "abort",
    ExtensionUiResponse => "extension_ui_response",
}

#[cfg(test)]
mod tests;
