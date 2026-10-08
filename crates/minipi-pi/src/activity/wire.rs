use serde::Deserialize;

use crate::protocol::codec::{optional_string, string_enum};

/// Structured background-task details. The adapter retains the original JSON.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundTaskWire {
    pub id: String,
    #[serde(deserialize_with = "string_enum")]
    pub status: BackgroundTaskStatusWire,
    #[serde(default, deserialize_with = "optional_string")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub command: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub output_path: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundTaskStatusWire {
    Queued,
    Running,
    Completed,
    Failed,
    #[serde(alias = "stopped", alias = "aborted")]
    Killed,
    Interrupted,
}

/// Only the detached launch shape is accepted at this entrance.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentLaunchWire {
    pub agent_id: String,
    #[serde(deserialize_with = "string_enum")]
    pub status: SubagentLaunchStatusWire,
    #[serde(default, deserialize_with = "optional_string")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub display_name: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub subagent_type: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub output_file: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SubagentLaunchStatusWire {
    Background,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentNotificationWire {
    pub id: String,
    #[serde(deserialize_with = "string_enum")]
    pub status: SubagentNotificationStatusWire,
    #[serde(default, deserialize_with = "optional_string")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub output_file: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SubagentNotificationStatusWire {
    #[serde(alias = "background")]
    Running,
    Queued,
    #[serde(alias = "steered")]
    Completed,
    #[serde(alias = "error")]
    Failed,
    #[serde(alias = "stopped")]
    Aborted,
    Interrupted,
}
