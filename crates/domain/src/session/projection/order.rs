//! Local display chronology. Canonical history and execution authority stay separate.
use super::*;

fn same_preview_producer(left: &NormalizedMessage, right: &NormalizedMessage) -> bool {
    left.producer_message_id
        .as_deref()
        .is_some_and(|id| !id.trim().is_empty())
        && left.producer_message_id == right.producer_message_id
        && left.role == right.role
        && left.tool_call_id == right.tool_call_id
        && left.tool_name == right.tool_name
}

impl ConversationState {
    /// Close drafts without fabricating message ends or successful execution.
    /// The partial source remains inspectable but cannot be resumed by a new host.
    pub fn retire_previews(&mut self) {
        self.awaiting_preview_history.clear();
        self.settled_preview_ends.clear();
        for draft in self
            .suspended_streams
            .iter_mut()
            .chain(self.streaming.iter_mut())
        {
            draft.closed = true;
            if draft.state.is_none() || draft.state == Some(ActivityState::Running) {
                draft.state = Some(ActivityState::Interrupted);
            }
        }
    }

    pub(in crate::session) fn next_sequence(&mut self) -> Option<u64> {
        self.next_observation_sequence = self.next_observation_sequence.checked_add(1)?;
        Some(self.next_observation_sequence)
    }

    pub(super) fn preview_metadata(&self, message: &NormalizedMessage) -> NormalizedMessage {
        // The sparse draft owns content. Do not retain a second text/output body.
        let mut metadata = NormalizedMessage::new(message.role.clone(), vec![], Value::Null);
        metadata.producer_message_id = message.producer_message_id.clone();
        metadata.observation_sequence = message.observation_sequence;
        metadata.block_sequences = message.block_sequences.clone();
        metadata.visibility = message.visibility.clone();
        metadata.tool_call_id = message.tool_call_id.clone();
        metadata.tool_name = message.tool_name.clone();
        metadata.is_error = message.is_error;
        metadata.supervisor_notice = message.supervisor_notice.clone();
        metadata.notice = message.notice.clone();
        if message.supervisor_notice.is_some() || message.notice.is_some() {
            metadata.details = message.details.clone();
            metadata.coverage = message.coverage.clone();
            if message.coverage.owns_payload() {
                metadata.raw = message.raw.clone();
            }
        }
        metadata
    }

    pub(super) fn start_preview(
        &mut self,
        message: &mut NormalizedMessage,
        retain_all_previews: bool,
    ) -> Option<StreamingMessage> {
        // An explicit start may reuse a producer ID for a new occurrence.
        for item in &self.timeline {
            if let TimelineItem::HistoryMessage(saved) = item
                && same_preview_producer(saved, message)
                && let Some(sequence) = saved.observation_sequence
            {
                self.settled_preview_ends
                    .retain(|&settled| settled != sequence);
            }
        }
        let identity = (
            message.producer_message_id.clone(),
            message.role.clone(),
            message.tool_call_id.clone(),
            message.tool_name.clone(),
        );
        let same = |draft: &StreamingMessage| {
            !draft.closed
                && draft.message.as_ref().is_some_and(|old| {
                    identity.0.as_ref().is_some_and(|id| !id.trim().is_empty())
                        && old.producer_message_id == identity.0
                        && old.role == identity.1
                        && old.tool_call_id == identity.2
                        && old.tool_name == identity.3
                })
        };
        let resumed = self
            .streaming
            .as_ref()
            .filter(|draft| same(draft))
            .cloned()
            .or_else(|| {
                self.suspended_streams
                    .iter()
                    .find(|draft| same(draft))
                    .cloned()
            });
        if let Some(previous) = resumed.as_ref().and_then(|draft| draft.message.as_ref()) {
            message.observation_sequence = previous.observation_sequence;
            message.block_sequences = previous.block_sequences.clone();
        } else {
            message.observation_sequence = self.next_sequence();
            message.block_sequences.clear();
        }
        if let Some(mut old) = self.streaming.take().filter(|draft| !same(draft))
            && old
                .message
                .as_ref()
                .is_some_and(|metadata| metadata.visibility == MessageVisibility::Visible)
        {
            let anonymous = old.message.as_ref().is_some_and(|metadata| {
                metadata
                    .producer_message_id
                    .as_deref()
                    .is_none_or(|id| id.trim().is_empty())
            });
            if !anonymous || !old.blocks.is_empty() {
                if anonymous {
                    old.closed = true;
                    if old.state.is_none() || old.state == Some(ActivityState::Running) {
                        old.state = Some(ActivityState::Interrupted);
                    }
                }
                self.suspended_streams.push(old);
            }
        }
        self.suspended_streams.retain(|draft| !same(draft));
        // Source adapters bound their active native items. This additional bound
        // limits retained display drafts; eviction is not a completion receipt.
        // Opt-in admission preflights instead and keeps every preview.
        if !retain_all_previews {
            self.bound_suspended_previews();
        }
        self.stamp_message(message);
        resumed
    }

    fn bound_suspended_previews(&mut self) {
        // Independent of adapter capacities: retaining UI previews must not
        // multiply the memory budget of sparse, switched streams.
        let bytes = |draft: &StreamingMessage| {
            draft
                .blocks
                .values()
                .map(|block| match block {
                    StreamingBlock::Text(text) | StreamingBlock::Thinking(text) => text.len(),
                    StreamingBlock::Image { data, .. } => data.as_ref().map_or(0, String::len),
                    StreamingBlock::ToolCall {
                        arguments,
                        argument_buffer,
                        ..
                    } => arguments
                        .to_string()
                        .len()
                        .saturating_add(argument_buffer.len()),
                    StreamingBlock::Unknown(value) => value.to_string().len(),
                })
                .sum::<usize>()
        };
        let mut retained = self.suspended_streams.iter().map(bytes).sum::<usize>();
        while self.suspended_streams.len() > 128 || retained > 8 * 1024 * 1024 {
            let Some(index) = self.suspended_streams.iter().position(|draft| {
                !draft
                    .message
                    .as_ref()
                    .and_then(|m| m.observation_sequence)
                    .is_some_and(|seq| self.awaiting_preview_history.contains(&seq))
            }) else {
                break;
            };
            retained = retained.saturating_sub(bytes(&self.suspended_streams.remove(index)));
        }
    }

    pub(super) fn stamp_message(&mut self, message: &mut NormalizedMessage) {
        if message.observation_sequence.is_none() {
            message.observation_sequence = self.next_sequence();
        }
        for index in 0..message.blocks.len() {
            if !message.block_sequences.contains_key(&index)
                && let Some(sequence) = self.next_sequence()
            {
                message.block_sequences.insert(index, sequence);
            }
        }
    }

    pub(super) fn stamp_preview_blocks(&mut self) {
        let Some(mut draft) = self.streaming.take() else {
            return;
        };
        if draft.message.is_none() {
            let mut message = NormalizedMessage::new(MessageRole::Assistant, vec![], Value::Null);
            message.observation_sequence = self.next_sequence();
            draft.message = Some(message);
        }
        let metadata = draft.message.as_mut().unwrap();
        for index in draft.blocks.keys() {
            if !metadata.block_sequences.contains_key(index)
                && let Some(sequence) = self.next_sequence()
            {
                metadata.block_sequences.insert(*index, sequence);
            }
        }
        self.streaming = Some(draft);
    }

    /// Keep one exact, visibly truncated observation without publishing a
    /// second live row or making its sparse body resumable.
    pub(super) fn retain_short_end(&mut self, message: &NormalizedMessage) -> bool {
        let mut candidates = self
            .streaming
            .iter()
            .map(|draft| (None, draft))
            .chain(
                self.suspended_streams
                    .iter()
                    .enumerate()
                    .map(|(i, draft)| (Some(i), draft)),
            )
            .filter(|(_, draft)| {
                draft.message.as_ref().is_some_and(|old| {
                    same_preview_producer(old, message)
                        && old.visibility == MessageVisibility::Visible
                        && old.observation_sequence.is_some_and(|seq| {
                            !draft.closed || self.awaiting_preview_history.contains(&seq)
                        })
                })
            });
        let Some((index, draft)) = candidates.next() else {
            return false;
        };
        if candidates.next().is_some() || message.visibility != MessageVisibility::Visible {
            return false;
        }
        if draft.closed {
            // A second end is not durable evidence, even if it is longer.
            return true;
        }
        if message.terminal_body_unavailable && message.was_failed() {
            return false;
        }
        let end = message.content_blocks();
        let mut truncated = draft.blocks.keys().any(|slot| *slot >= end.len());
        for (slot, block) in end.iter().enumerate() {
            let Some(preview) = draft.blocks.get(&slot) else {
                return false;
            };
            if preview.matches_content(block) {
                continue;
            }
            if slot + 1 != end.len()
                || !matches!((preview, block),
                (StreamingBlock::Text(live), ContentBlock::Text(ended))
                    | (StreamingBlock::Thinking(live), ContentBlock::Thinking(ended))
                    if live.len() > ended.len() && live.starts_with(ended))
            {
                return false;
            }
            truncated = true;
        }
        if !truncated {
            return false;
        }
        let sequence = draft
            .message
            .as_ref()
            .and_then(|m| m.observation_sequence)
            .unwrap();
        let close = |draft: &mut StreamingMessage| {
            draft.closed = true;
            draft.state = message.state.or(Some(ActivityState::Interrupted));
        };
        if let Some(index) = index {
            close(&mut self.suspended_streams[index]);
        } else if let Some(mut draft) = self.streaming.take() {
            close(&mut draft);
            self.suspended_streams.push(draft);
            self.streaming_hidden = false;
        }
        self.awaiting_preview_history.insert(sequence);
        true
    }

    /// Read-only saved-history paging cannot reach this point. Even an ordered
    /// history receipt needs an unambiguous confirmed native branch and
    /// exact coverage of every retained sparse slot before releasing custody.
    pub(super) fn settle_ended_previews(&mut self, receipt: &[(EntryMeta, NormalizedMessage)]) {
        let Some(branch) = ConversationSnapshot::from(&*self).canonical_branch_messages() else {
            return;
        };
        let branch: HashSet<_> = branch.iter().map(String::as_str).collect();
        let mut releases = Vec::new();
        for draft in &self.suspended_streams {
            let Some(preview) = draft.message.as_ref() else {
                continue;
            };
            let Some(seq) = preview.observation_sequence else {
                continue;
            };
            if !self.awaiting_preview_history.contains(&seq) {
                continue;
            }
            let mut candidates = receipt
                .iter()
                .filter(|(_, msg)| same_preview_producer(preview, msg));
            let Some((meta, saved)) = candidates.next() else {
                continue;
            };
            let Some(id) = meta.id.as_deref().filter(|id| branch.contains(id)) else {
                continue;
            };
            if candidates.next().is_some()
                || !draft.blocks.iter().all(|(slot, block)| {
                    saved
                        .content_blocks()
                        .get(*slot)
                        .is_some_and(|b| block.matches_content(b))
                })
            {
                continue;
            }
            let mut installed = self
                .timeline
                .iter()
                .enumerate()
                .filter_map(|(index, item)| match item {
                    TimelineItem::HistoryMessage(msg) if same_preview_producer(preview, msg) => {
                        Some((index, msg))
                    }
                    _ => None,
                });
            let Some((index, installed_msg)) = installed.next() else {
                continue;
            };
            if installed.next().is_some()
                || installed_msg.source_entry_id.as_deref() != Some(id)
                || installed_msg.content_blocks() != saved.content_blocks()
                || installed_msg
                    .observation_sequence
                    .is_some_and(|old| old != seq)
                || self
                    .streaming
                    .iter()
                    .chain(&self.suspended_streams)
                    .any(|other| {
                        other.message.as_ref().is_some_and(|m| {
                            m.observation_sequence != Some(seq) && same_preview_producer(preview, m)
                        })
                    })
            {
                continue;
            }
            releases.push((index, seq, preview.block_sequences.clone()));
        }
        for (index, seq, blocks) in releases {
            if let TimelineItem::HistoryMessage(message) = &mut self.timeline[index] {
                message.observation_sequence = Some(seq);
                message.block_sequences = blocks;
                self.timeline_sequences[index] = Some(seq);
            }
            self.suspended_streams.retain(|draft| {
                draft.message.as_ref().and_then(|m| m.observation_sequence) != Some(seq)
            });
            self.awaiting_preview_history.remove(&seq);
            if self.settled_preview_ends.len() == 128 {
                self.settled_preview_ends.pop_front();
            }
            self.settled_preview_ends.push_back(seq);
        }
    }

    pub(super) fn is_settled_short_end(&self, end: &NormalizedMessage) -> bool {
        if self.settled_preview_ends.is_empty() {
            return false;
        }
        let mut matching = self.timeline.iter().filter_map(|item| match item {
            TimelineItem::HistoryMessage(saved) if same_preview_producer(saved, end) => Some(saved),
            _ => None,
        });
        let Some(saved) = matching.next() else {
            return false;
        };
        if matching.next().is_some()
            || !saved
                .observation_sequence
                .is_some_and(|seq| self.settled_preview_ends.contains(&seq))
        {
            return false;
        }
        let durable = saved.content_blocks();
        let ended = end.content_blocks();
        ended.len() <= durable.len()
            && ended
                .iter()
                .zip(durable)
                .enumerate()
                .all(|(slot, (end, saved))| {
                    end == saved
                        || (slot + 1 == ended.len()
                            && matches!((end, saved),
                (ContentBlock::Text(short), ContentBlock::Text(full))
                | (ContentBlock::Thinking(short), ContentBlock::Thinking(full))
                if full.starts_with(short)))
                })
    }

    pub(super) fn finish_preview(&mut self, message: &mut NormalizedMessage) {
        let identity = (
            message.producer_message_id.clone(),
            message.role.clone(),
            message.tool_call_id.clone(),
            message.tool_name.clone(),
        );
        let matches = |draft: &StreamingMessage| {
            !draft.closed
                && draft.message.as_ref().is_some_and(|old| {
                    old.producer_message_id == identity.0
                        && old.role == identity.1
                        && old.tool_call_id == identity.2
                        && old.tool_name == identity.3
                })
        };
        let identified = |draft: &StreamingMessage| {
            identity
                .0
                .as_deref()
                .is_some_and(|id| !id.trim().is_empty())
                && draft.message.as_ref().is_some_and(|old| {
                    old.producer_message_id
                        .as_deref()
                        .is_some_and(|id| !id.trim().is_empty())
                })
                && matches(draft)
        };
        if let Some(previous) = self
            .streaming
            .as_ref()
            .filter(|draft| matches(draft))
            .or_else(|| {
                self.suspended_streams
                    .iter()
                    .find(|draft| identified(draft))
            })
            .and_then(|draft| draft.message.as_ref())
        {
            message.observation_sequence = previous.observation_sequence;
            message.block_sequences = previous.block_sequences.clone();
        } else {
            message.observation_sequence = None;
            message.block_sequences.clear();
        }
        if self.streaming.as_ref().is_some_and(&matches) {
            self.streaming = None;
            self.streaming_hidden = false;
        }
        self.suspended_streams.retain(|draft| !identified(draft));
        self.stamp_message(message);
    }

    pub(super) fn inherit_message_order(item: &mut TimelineItem, previous: &TimelineItem) {
        let (
            TimelineItem::Message(next) | TimelineItem::HistoryMessage(next),
            TimelineItem::Message(old) | TimelineItem::HistoryMessage(old),
        ) = (item, previous)
        else {
            return;
        };
        let exact = (next.source_entry_id.is_some() && next.source_entry_id == old.source_entry_id)
            || (next.producer_message_id.is_some()
                && next.producer_message_id == old.producer_message_id);
        if exact
            && next.role == old.role
            && next.tool_call_id == old.tool_call_id
            && next.tool_name == old.tool_name
        {
            next.observation_sequence = old.observation_sequence;
            next.block_sequences = old.block_sequences.clone();
        }
    }

    pub(super) fn inherit_observed_message(&mut self, message: &mut NormalizedMessage) {
        let mut item = TimelineItem::HistoryMessage(message.clone());
        let candidates = self
            .timeline
            .iter()
            .filter(|old| match old {
                TimelineItem::Message(old) | TimelineItem::HistoryMessage(old) => {
                    ((message.source_entry_id.is_some()
                        && message.source_entry_id == old.source_entry_id)
                        || (message.producer_message_id.is_some()
                            && message.producer_message_id == old.producer_message_id))
                        && message.role == old.role
                        && message.tool_call_id == old.tool_call_id
                        && message.tool_name == old.tool_name
                }
                _ => false,
            })
            .collect::<Vec<_>>();
        if message.observation_sequence.is_none()
            && let [previous] = candidates.as_slice()
        {
            Self::inherit_message_order(&mut item, previous);
            if let TimelineItem::HistoryMessage(inherited) = item {
                *message = inherited;
            }
        }
        // Canonical invocations retain their actual ToolStart location, not the
        // time at which the call/result snapshot happened to arrive.
        for (index, block) in message.blocks.clone().iter().enumerate() {
            if !message.block_sequences.contains_key(&index)
                && let ContentBlock::ToolCall {
                    id,
                    name,
                    arguments,
                    ..
                } = block
                && let Some(activity) = self.activities.get(id).filter(|activity| {
                    activity.label == *name
                        && activity
                            .invocation_args
                            .as_ref()
                            .is_some_and(|args| args.as_ref() == arguments)
                })
                && let Some(sequence) = activity.start_sequence
            {
                message.block_sequences.insert(index, sequence);
            }
        }
    }

    /// A confirmed history message may adopt the local order of the one open
    /// preview that has the same exact producer identity. This is conservative
    /// chronology transfer only: it never copies content or invents a producer.
    pub(super) fn inherit_preview_order(&mut self, message: &mut NormalizedMessage) {
        if message.observation_sequence.is_some()
            || message.visibility != MessageVisibility::Visible
        {
            return;
        }
        let Some(source_id) = message
            .source_entry_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .map(str::to_owned)
        else {
            return;
        };
        let Some(producer) = message
            .producer_message_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .map(str::to_owned)
        else {
            return;
        };
        let conflicting_history = self.timeline.iter().any(|item| {
            let TimelineItem::HistoryMessage(previous) = item else {
                return false;
            };
            previous
                .producer_message_id
                .as_deref()
                .is_some_and(|id| !id.trim().is_empty())
                && previous.producer_message_id.as_deref() == Some(producer.as_str())
                && previous.role == message.role
                && previous.tool_call_id == message.tool_call_id
                && previous.tool_name == message.tool_name
                && previous
                    .source_entry_id
                    .as_deref()
                    .is_some_and(|id| !id.trim().is_empty())
                && previous.source_entry_id.as_deref() != Some(source_id.as_str())
        });
        if conflicting_history {
            return;
        }
        let candidates = self
            .streaming
            .iter()
            .chain(self.suspended_streams.iter())
            .filter(|draft| !draft.closed)
            .filter_map(|draft| draft.message.as_ref())
            .filter(|preview| {
                preview.visibility == MessageVisibility::Visible
                    && preview
                        .producer_message_id
                        .as_deref()
                        .is_some_and(|id| !id.trim().is_empty())
                    && preview.producer_message_id.as_deref() == Some(producer.as_str())
                    && preview.role == message.role
                    && preview.tool_call_id == message.tool_call_id
                    && preview.tool_name == message.tool_name
                    && preview.observation_sequence.is_some()
            })
            .collect::<Vec<_>>();
        let [preview] = candidates.as_slice() else {
            return;
        };
        message.observation_sequence = preview.observation_sequence;
        message.block_sequences = preview.block_sequences.clone();
    }

    pub(super) fn capture_timeline_order(&self) -> Vec<(TimelineItem, Option<u64>)> {
        self.timeline
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, item)| (item, self.timeline_sequences.get(index).copied().flatten()))
            .collect()
    }

    pub(super) fn restore_timeline_order(&mut self, previous: &[(TimelineItem, Option<u64>)]) {
        self.timeline_sequences.resize(self.timeline.len(), None);
        for (index, item) in self.timeline.iter_mut().enumerate() {
            let candidates = previous
                .iter()
                .filter(|(old, _)| match (&*item, old) {
                    (
                        TimelineItem::Message(next) | TimelineItem::HistoryMessage(next),
                        TimelineItem::Message(old) | TimelineItem::HistoryMessage(old),
                    ) => {
                        ((next.source_entry_id.is_some()
                            && next.source_entry_id == old.source_entry_id)
                            || (next.producer_message_id.is_some()
                                && next.producer_message_id == old.producer_message_id))
                            && next.role == old.role
                            && next.tool_call_id == old.tool_call_id
                            && next.tool_name == old.tool_name
                    }
                    (TimelineItem::Hook(next), TimelineItem::Hook(old)) => next.id == old.id,
                    (TimelineItem::Compaction(next), TimelineItem::Compaction(old)) => {
                        next.id == old.id
                    }
                    (TimelineItem::Marker(next), TimelineItem::Marker(old)) => next.id == old.id,
                    (TimelineItem::Unknown(next), TimelineItem::Unknown(old))
                        if next.source_entry_id.is_some() =>
                    {
                        next.source_entry_id == old.source_entry_id
                    }
                    _ => item == old,
                })
                .collect::<Vec<_>>();
            if let [previous] = candidates.as_slice() {
                Self::inherit_message_order(item, &previous.0);
                self.timeline_sequences[index] = previous.1.or(self.timeline_sequences[index]);
            }
        }
    }

    pub(in crate::session) fn retain_timeline(
        &mut self,
        mut keep: impl FnMut(&TimelineItem) -> bool,
    ) {
        self.timeline_sequences.resize(self.timeline.len(), None);
        let mut sequences = std::mem::take(&mut self.timeline_sequences).into_iter();
        self.timeline.retain(|item| {
            let sequence = sequences.next().unwrap_or(None);
            if keep(item) {
                self.timeline_sequences.push(sequence);
                true
            } else {
                false
            }
        });
    }

    pub(super) fn stamp_timeline_tail(&mut self, start: usize) {
        self.timeline_sequences.resize(self.timeline.len(), None);
        for index in start..self.timeline.len() {
            if self.timeline_sequences[index].is_some() {
                continue;
            }
            let sequence = match &self.timeline[index] {
                TimelineItem::HistoryMessage(message) => message.observation_sequence,
                item if item.is_history_derived() => None,
                TimelineItem::Message(message) => message
                    .observation_sequence
                    .or_else(|| self.next_sequence()),
                _ => self.next_sequence(),
            };
            self.timeline_sequences[index] = sequence;
        }
        self.stamp_preview_blocks();
    }
}
