//! Transient presentation invalidation and verified stream completion locations.
use std::collections::BTreeMap;

use crate::domain::TimelineItem;
use crate::domain::session::message::{ContentBlock, MessageRole};

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BlockIdentity {
    Text,
    Thinking,
    Tool(String),
    Image,
    Unknown,
}

impl BlockIdentity {
    pub(crate) fn of(block: &ContentBlock) -> Self {
        match block {
            ContentBlock::Text(_) => Self::Text,
            ContentBlock::Thinking(_) => Self::Thinking,
            ContentBlock::ToolCall { id, .. } => Self::Tool(id.clone()),
            ContentBlock::Image { .. } => Self::Image,
            ContentBlock::Unknown(_) => Self::Unknown,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct StreamEpoch {
    pub(crate) epoch: u64,
    pub(crate) generation: Option<u64>,
    pub(crate) role: MessageRole,
    pub(crate) tool_call_id: Option<String>,
    pub(crate) tool_name: Option<String>,
    pub(crate) is_error: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct CompletionHandoff {
    pub(crate) stream: StreamEpoch,
    pub(crate) timeline_index: usize,
    /// Actual streaming indexes that also exist at that final Vec position.
    pub(crate) blocks: BTreeMap<usize, BlockIdentity>,
}

#[derive(Debug, Default)]
pub(crate) struct TranscriptRevision {
    pub(crate) sources: u64,
    pub(crate) stream: u64,
    pub(crate) active: Option<StreamEpoch>,
    /// Presentation semantics for an unchanged partial draft after runtime exit.
    /// This closed epoch never authorizes a completion handoff.
    pub(crate) retained: Option<StreamEpoch>,
    pub(crate) completed: Vec<CompletionHandoff>,
    next_epoch: u64,
}

impl TranscriptRevision {
    pub(super) fn invalidate(&mut self) {
        self.sources += 1;
        self.stream += 1;
        self.active = None;
        self.retained = None;
        self.completed.clear();
    }

    pub(super) fn retire(&mut self) {
        if let Some(stream) = self.active.take() {
            self.retained = Some(stream);
        }
        self.stream += 1;
    }

    pub(super) fn start(&mut self, generation: Option<u64>, role: MessageRole) {
        self.next_epoch += 1;
        self.retained = None;
        self.active = Some(StreamEpoch {
            epoch: self.next_epoch,
            generation,
            role,
            tool_call_id: None,
            tool_name: None,
            is_error: false,
        });
    }

    pub(super) fn complete(
        &mut self,
        old_blocks: Option<&BTreeMap<usize, BlockIdentity>>,
        appended: &[TimelineItem],
        timeline_index: usize,
        generation: Option<u64>,
    ) {
        self.retained = None;
        let Some(stream) = self.active.take() else {
            return;
        };
        // The reducer owns MessageEnd's message and moves it unchanged into a
        // visible message row. Other outcomes cannot establish correspondence.
        let [TimelineItem::Message(visible)] = appended else {
            return;
        };
        if stream.generation != generation || stream.role != visible.role {
            return;
        }
        if stream.role == MessageRole::ToolResult && stream.tool_call_id != visible.tool_call_id {
            return;
        }
        let Some(old_blocks) = old_blocks else { return };
        let mut blocks = BTreeMap::new();
        for (index, identity) in old_blocks {
            let Some(final_block) = visible.blocks.get(*index) else {
                continue;
            };
            if *identity != BlockIdentity::of(final_block) {
                continue;
            }
            if let BlockIdentity::Tool(id) = identity
                && (id.trim().is_empty()
                    || old_blocks.values().filter(|b| matches!(b, BlockIdentity::Tool(candidate) if candidate == id)).count() != 1
                    || visible.blocks.iter().filter(|b| matches!(b, ContentBlock::ToolCall { id: candidate, .. } if candidate == id)).count() != 1)
                { continue; }
            blocks.insert(*index, identity.clone());
        }
        if blocks.is_empty() {
            return;
        }
        self.completed.push(CompletionHandoff {
            stream,
            timeline_index,
            blocks,
        });
    }
}
