use super::identity::SessionId;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeState {
    #[default]
    Dormant,
    Starting,
    Idle,
    Running,
    WaitingForInput,
    Retrying,
    Compacting,
    Stopping,
    Crashed {
        reason: String,
    },
}

impl RuntimeState {
    pub fn blocks_archive(&self) -> bool {
        matches!(
            self,
            Self::Starting
                | Self::Running
                | Self::WaitingForInput
                | Self::Retrying
                | Self::Compacting
                | Self::Stopping
        )
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Dormant => "idle",
            Self::Starting => "starting",
            Self::Idle => "ready",
            Self::Running => "running",
            Self::WaitingForInput => "waiting",
            Self::Retrying => "retrying",
            Self::Compacting => "compacting",
            Self::Stopping => "stopping",
            Self::Crashed { .. } => "crashed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: SessionId,
    pub session_file: Option<PathBuf>,
    pub workspace_root: PathBuf,
    pub name: Option<String>,
    pub name_display: Option<std::sync::Arc<str>>,
    pub first_message: Option<std::sync::Arc<str>>,
    pub last_activity: u64,
    pub runtime_state: RuntimeState,
    pub unread_activity: bool,
}

impl SessionSummary {
    #[cfg(test)]
    pub fn display_name(&self) -> &str {
        self.display_name_or("Untitled session")
    }

    pub fn display_name_or<'a>(&'a self, empty: &'a str) -> &'a str {
        self.name_display
            .as_deref()
            .or(self.name.as_deref())
            .or(self.first_message.as_deref())
            .unwrap_or(empty)
    }
}

/// JavaScript String.trim whitespace (NEL is deliberately excluded).
pub fn js_whitespace(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

pub fn display_title(text: &str) -> String {
    plain_title(&crate::display::user_text(text))
}

fn plain_title(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c <= '\u{001f}' || c == '\u{007f}' {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim_matches(js_whitespace)
        .to_owned()
}

pub fn explicit_name(name: Option<&str>) -> Option<String> {
    name.map(|s| s.trim_matches(js_whitespace))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub fn first_user_text(message: &super::message::NormalizedMessage) -> Option<String> {
    use super::message::{ContentBlock, MessageRole};
    if message.role != MessageRole::User {
        return None;
    }
    if !matches!(
        message.raw.get("content"),
        Some(serde_json::Value::String(_) | serde_json::Value::Array(_))
    ) {
        return None;
    }
    let text = message
        .blocks
        .iter()
        .filter_map(|b| match b {
            ContentBlock::Text(s) => Some(s.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then_some(text)
}

/// Display projection of the first user turn; never feeds provider/history content.
pub fn first_user_display_title(message: &super::message::NormalizedMessage) -> Option<String> {
    first_user_text(message)?;
    let text = message
        .blocks
        .iter()
        .filter_map(|block| match block {
            super::message::ContentBlock::Text(text) => Some(crate::display::user_text(text)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    Some(plain_title(&text))
}

#[derive(Clone, Debug, Default)]
pub struct SessionCatalog {
    pub sessions: HashMap<SessionId, SessionSummary>,
    pub active_order: Vec<SessionId>,
    pub archived: HashMap<SessionId, u64>,
    pub selected: Option<SessionId>,
}

impl SessionCatalog {
    pub fn merge_discovered(&mut self, discovered: impl IntoIterator<Item = SessionSummary>) {
        let mut new_ids = Vec::new();
        for session in discovered {
            let id = session.id.clone();
            let known = self.sessions.contains_key(&id)
                || self.active_order.contains(&id)
                || self.archived.contains_key(&id);
            if !known {
                new_ids.push((session.last_activity, id.clone()));
            }
            self.sessions.insert(id, session);
        }

        self.active_order
            .retain(|id| self.sessions.contains_key(id) && !self.archived.contains_key(id));
        new_ids.sort_by_key(|item| Reverse(item.0));
        for (_, id) in new_ids.into_iter().rev() {
            self.active_order.retain(|candidate| candidate != &id);
            self.active_order.insert(0, id);
        }

        if self
            .selected
            .as_ref()
            .is_none_or(|id| !self.sessions.contains_key(id))
        {
            self.selected = self.active_order.first().cloned();
        }
    }

    pub fn insert_new(&mut self, session: SessionSummary) {
        let id = session.id.clone();
        self.sessions.insert(id.clone(), session);
        self.archived.remove(&id);
        self.active_order.retain(|candidate| candidate != &id);
        self.active_order.insert(0, id.clone());
        self.selected = Some(id);
    }

    pub fn reorder(&mut self, from: usize, to: usize) -> bool {
        if from >= self.active_order.len() || to >= self.active_order.len() || from == to {
            return false;
        }
        let id = self.active_order.remove(from);
        self.active_order.insert(to, id);
        true
    }

    pub fn archive(&mut self, id: &SessionId, archived_at: u64) -> Result<(), &'static str> {
        let session = self.sessions.get(id).ok_or("session not found")?;
        if session.runtime_state.blocks_archive() {
            return Err("wait for the session to settle or abort it before archiving");
        }
        self.active_order.retain(|candidate| candidate != id);
        self.archived.insert(id.clone(), archived_at);
        if self.selected.as_ref() == Some(id) {
            self.selected = self.active_order.first().cloned();
        }
        Ok(())
    }

    pub fn restore(&mut self, id: &SessionId) -> bool {
        if self.archived.remove(id).is_none() || !self.sessions.contains_key(id) {
            return false;
        }
        self.active_order.retain(|candidate| candidate != id);
        self.active_order.insert(0, id.clone());
        self.selected = Some(id.clone());
        true
    }

    pub fn archived_order(&self) -> Vec<SessionId> {
        let mut archived: Vec<_> = self.archived.iter().collect();
        archived.sort_by(|left, right| right.1.cmp(left.1));
        archived.into_iter().map(|(id, _)| id.clone()).collect()
    }
}

#[cfg(test)]
mod tests;
