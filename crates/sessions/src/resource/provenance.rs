//! Transient presentation invalidation and verified stream completion locations.
use std::collections::BTreeMap;

pub use crate::domain::session::provenance::{BlockIdentity, CompletionHandoff, StreamEpoch};
use crate::domain::{
    TimelineItem,
    session::message::{ContentBlock, MessageRole},
};

#[cfg(test)]
mod tests;

#[derive(Debug, Default)]
pub struct TranscriptRevision {
    pub sources: u64,
    pub stream: u64,
    pub active: Option<StreamEpoch>,
    /// Presentation semantics for an unchanged partial draft after runtime exit.
    /// This closed epoch never authorizes a completion handoff.
    pub retained: Option<StreamEpoch>,
    pub completed: Vec<CompletionHandoff>,
    next_epoch: u64,
    /// Bounded identities only, never draft contents. A switched producer may
    /// return to the single stream slot without becoming a new message.
    suspended: Vec<StreamEpoch>,
    /// Once learned, a canonical receipt cannot move to another source record.
    completion_sources: BTreeMap<u64, String>,
}

impl TranscriptRevision {
    pub fn snapshot(&self) -> crate::domain::session::provenance::TranscriptSnapshot {
        crate::domain::session::provenance::TranscriptSnapshot {
            sources: self.sources,
            stream: self.stream,
            active: self.active.clone(),
            retained: self.retained.clone(),
            completed: self.completed.clone(),
        }
    }
    pub(super) fn invalidate(&mut self) {
        self.sources += 1;
        self.stream += 1;
        self.active = None;
        self.retained = None;
        self.completed.clear();
        self.completion_sources.clear();
        self.suspended.clear();
    }

    pub(super) fn retire(&mut self) {
        if let Some(stream) = self.active.take() {
            self.retained = Some(stream);
        }
        self.suspended.clear();
        self.stream += 1;
    }

    pub(super) fn start(&mut self, generation: Option<u64>, role: MessageRole) {
        self.next_epoch += 1;
        self.retained = None;
        self.active = Some(StreamEpoch {
            epoch: self.next_epoch,
            generation,
            producer_message_id: None,
            role,
            tool_call_id: None,
            tool_name: None,
            is_error: false,
        });
    }

    pub(super) fn start_message(
        &mut self,
        generation: Option<u64>,
        message: &crate::domain::session::message::NormalizedMessage,
    ) {
        let identity = message
            .producer_message_id
            .as_deref()
            .filter(|id| !id.trim().is_empty());
        let matches = |stream: &StreamEpoch| {
            identity.is_some()
                && stream.producer_message_id.as_deref() == identity
                && stream.generation == generation
                && stream.role == message.role
                && stream.tool_call_id == message.tool_call_id
                && stream.tool_name == message.tool_name
        };
        let resumed = if self.active.as_ref().is_some_and(matches) {
            self.active.take()
        } else {
            self.suspended
                .iter()
                .position(matches)
                .map(|index| self.suspended.remove(index))
        };
        if let Some(previous) = self.active.take()
            && previous.producer_message_id.is_some()
            && previous.generation == generation
            && previous
                .producer_message_id
                .as_ref()
                .is_some_and(|id| id.len() <= 4096)
            && previous
                .tool_call_id
                .as_ref()
                .is_none_or(|id| id.len() <= 4096)
            && previous
                .tool_name
                .as_ref()
                .is_none_or(|name| name.len() <= 4096)
        {
            if self.suspended.len() >= 128 {
                self.suspended.remove(0);
            }
            self.suspended.push(previous);
        }
        self.suspended
            .retain(|stream| stream.generation == generation);
        if let Some(stream) = resumed {
            self.retained = None;
            self.active = Some(stream);
        } else {
            self.start(generation, message.role.clone());
            if let Some(active) = &mut self.active {
                active.producer_message_id = identity.map(str::to_owned);
                active.tool_call_id = message.tool_call_id.clone();
                active.tool_name = message.tool_name.clone();
                active.is_error = message.is_error;
            }
        }
    }

    /// Canonical append reconciliation may move rows. Only an exact, unique
    /// typed producer identity can preserve a completion across that mutation.
    pub(super) fn rebind(&mut self, timeline: &[TimelineItem]) {
        self.completed.retain_mut(|handoff| {
            let Some(id) = &handoff.stream.producer_message_id else {
                return false;
            };
            let mut matches = timeline
                .iter()
                .enumerate()
                .filter_map(|(index, item)| match item {
                    TimelineItem::Message(message) | TimelineItem::HistoryMessage(message)
                        if message.producer_message_id.as_ref() == Some(id) =>
                    {
                        Some((index, message))
                    }
                    _ => None,
                });
            let Some((index, message)) = matches.next() else {
                return false;
            };
            if matches.next().is_some()
                || message.role != handoff.stream.role
                || (message.role == MessageRole::ToolResult
                    && (message.tool_call_id != handoff.stream.tool_call_id
                        || message.tool_name != handoff.stream.tool_name))
                || self
                    .completion_sources
                    .get(&handoff.stream.epoch)
                    .is_some_and(|known| message.source_entry_id.as_ref() != Some(known))
            {
                return false;
            }
            if let Some(source) = &message.source_entry_id {
                if source.len() > 4096 {
                    return false;
                }
                self.completion_sources
                    .insert(handoff.stream.epoch, source.clone());
            }
            handoff.blocks.retain(|position, identity| {
                message
                    .blocks
                    .get(*position)
                    .is_some_and(|block| BlockIdentity::of(block) == *identity)
            });
            handoff.timeline_index = index;
            !handoff.blocks.is_empty()
        });
        self.completion_sources.retain(|epoch, _| {
            self.completed
                .iter()
                .any(|handoff| handoff.stream.epoch == *epoch)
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
        let Some(stream) = self.active.as_ref() else {
            return;
        };
        // The reducer owns MessageEnd's message and moves it unchanged into a
        // visible message row. Other outcomes cannot establish correspondence.
        let [TimelineItem::Message(visible)] = appended else {
            self.active = None;
            return;
        };
        if stream.generation != generation
            || stream.role != visible.role
            || stream.producer_message_id != visible.producer_message_id
        {
            return;
        }
        if stream.role == MessageRole::ToolResult
            && (stream.tool_call_id != visible.tool_call_id
                || stream.tool_name != visible.tool_name)
        {
            return;
        }
        let stream = self.active.take().expect("matched active epoch");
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
        // Handoffs retain bounded identity metadata, never transcript bodies.
        if blocks.len() > 1024
            || blocks
                .values()
                .any(|identity| matches!(identity, BlockIdentity::Tool(id) if id.len() > 4096))
            || stream
                .producer_message_id
                .as_ref()
                .is_some_and(|id| id.len() > 4096)
            || stream
                .tool_call_id
                .as_ref()
                .is_some_and(|id| id.len() > 4096)
            || stream
                .tool_name
                .as_ref()
                .is_some_and(|name| name.len() > 4096)
        {
            return;
        }
        while self.completed.len() >= 128
            || self
                .completed
                .iter()
                .map(|handoff| handoff.blocks.len())
                .sum::<usize>()
                + blocks.len()
                > 1024
        {
            let oldest = self.completed.remove(0);
            self.completion_sources.remove(&oldest.stream.epoch);
        }
        if let Some(source) = &visible.source_entry_id {
            if source.len() > 4096 {
                return;
            }
            self.completion_sources.insert(stream.epoch, source.clone());
        }
        self.completed.push(CompletionHandoff {
            stream,
            timeline_index,
            blocks,
        });
    }
}
