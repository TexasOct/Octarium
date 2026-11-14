//! Merge live observations at their reducer-owned positions, not at the tail.
use super::*;
use crate::input::LiveMessage;

// Aggregated results share one source key across several sparse blocks. Keep
// the earliest known observation; a later/unknown block is not a new row start.
fn earliest_sources(
    sources: impl IntoIterator<Item = (SourceKey, Option<u64>)>,
) -> HashMap<SourceKey, Option<u64>> {
    let mut order = HashMap::new();
    for (key, sequence) in sources {
        let earliest = order.entry(key).or_insert(sequence);
        if let Some(sequence) = sequence {
            *earliest = Some(earliest.map_or(sequence, |old: u64| old.min(sequence)));
        }
    }
    order
}

impl Presentation {
    pub(super) fn native_previews(read: TranscriptRead<'_>) -> Vec<LiveMessage> {
        if !read.live_messages.is_empty() {
            return vec![];
        }
        let drafts = read
            .suspended_streams
            .iter()
            .chain(read.streaming.filter(|_| !read.streaming_hidden));
        let mut messages = Vec::new();
        for draft in drafts {
            let Some(metadata) = draft.message.as_ref().filter(|message| {
                message
                    .producer_message_id
                    .as_ref()
                    .is_some_and(|id| !id.trim().is_empty())
            }) else {
                continue;
            };
            let producer = metadata.producer_message_id.as_ref().unwrap();
            let owner = serde_json::json!([
                producer,
                format!("{:?}", metadata.role),
                metadata.tool_call_id,
                metadata.tool_name,
                metadata.observation_sequence
            ])
            .to_string();
            // Canonical messages replace their preview, including when several
            // receipts are batched into one snapshot.
            if read.timeline.iter().filter_map(message).any(|message| {
                message.producer_message_id.as_ref() == Some(producer)
                    && message.role == metadata.role
                    && message.tool_call_id == metadata.tool_call_id
                    && message.tool_name == metadata.tool_name
                    && message.observation_sequence == metadata.observation_sequence
            }) {
                continue;
            }
            if matches!(
                metadata.role,
                MessageRole::ToolResult | MessageRole::BashExecution
            ) {
                let mut message = metadata.clone();
                message.blocks = draft.blocks.values().cloned().collect();
                message.state = draft.state;
                message.result_presentation = draft.result_presentation.clone();
                let mut live = LiveMessage::new(format!("native:{owner}:result"), message)
                    .with_streaming(!draft.closed);
                live.block_indices = Some(draft.blocks.keys().copied().collect());
                messages.push(live);
                continue;
            }
            for (index, block) in &draft.blocks {
                let mut message = metadata.clone();
                message.blocks = vec![block.clone()];
                message.state = draft.state;
                message.tool_presentations = draft.tool_presentations.clone();
                message.result_presentation = draft.result_presentation.clone();
                messages.push(
                    LiveMessage::new(format!("native:{owner}:{index}"), message)
                        .with_block_offset(Some(*index))
                        .with_streaming(!draft.closed),
                );
            }
        }
        messages
    }

    /// The anonymous single-slot path still has reducer-owned chronology. It
    /// must not lose that evidence just because it has no producer message ID.
    pub(super) fn native_stream_order(
        &self,
        read: TranscriptRead<'_>,
    ) -> HashMap<SourceKey, Option<u64>> {
        if !read.live_messages.is_empty() || read.streaming_hidden {
            return HashMap::new();
        }
        let Some(epoch) = read.active.or(read.retained) else {
            return HashMap::new();
        };
        let Some(metadata) = read.streaming.and_then(|draft| draft.message.as_ref()) else {
            return HashMap::new();
        };
        if self.stream_epoch != Some((epoch.epoch, epoch.generation))
            || metadata.producer_message_id != epoch.producer_message_id
            || metadata.role != epoch.role
            || metadata.tool_call_id != epoch.tool_call_id
            || metadata.tool_name != epoch.tool_name
        {
            return HashMap::new();
        }
        earliest_sources(
            self.stream
                .iter()
                .flat_map(|atom| &atom.row.sources)
                .filter(|source| {
                    source.timeline_index.is_none() && source.epoch == Some(epoch.epoch)
                })
                .map(|source| {
                    (
                        source.key,
                        metadata
                            .block_sequences
                            .get(&source.block_index)
                            .copied()
                            .or(metadata.observation_sequence),
                    )
                }),
        )
    }

    pub(super) fn place_observed_rows(
        &mut self,
        rows: &mut Vec<DisplayRow>,
        read: TranscriptRead<'_>,
    ) {
        let native = self.native_stream_order(read);
        let live = earliest_sources(self.live.iter().flat_map(|(live, atoms)| {
            atoms.iter().flat_map(move |atom| {
                atom.row.sources.iter().map(move |source| {
                    let sequence = live
                        .message
                        .block_sequences
                        .get(&source.block_index)
                        .copied()
                        .or(live.message.observation_sequence);
                    (source.key, sequence)
                })
            })
        }));
        let tool_positions = self.tool_rows.iter().filter_map(|(index, id, _, _)| {
            let row = rows.get(*index)?;
            let DisplayBody::Information(info) = &row.body else { return None };
            let activity = read.activities.get(id)?;
            if activity.kind != ActivityKind::Tool || activity.history_derived
                || info.label.as_deref() != Some(activity.label.as_str())
                || !info.sections.iter().any(|section| section.kind == SectionKind::Input)
            { return None }
            let exact = self.activity_calls.get(&(id.clone(), activity.label.clone())).is_some_and(|call| {
                call.atom.row.key == row.key && activity.invocation_args.as_ref().is_some_and(|args| Arc::ptr_eq(args, &call.arguments))
            }) || row.sources.iter().any(|source| source.timeline_index.and_then(|index| read.timeline.get(index)).and_then(message).is_some_and(|message| {
                message.blocks.iter().any(|block| matches!(block, ContentBlock::ToolCall { id: candidate, name, arguments, .. }
                    if candidate == id && name == &activity.label && activity.invocation_args.as_ref().is_some_and(|args| args.as_ref() == arguments)))
            }));
            exact.then_some((row.key, activity.start_sequence)).filter(|(_, sequence)| sequence.is_some())
        }).collect::<HashMap<_, _>>();
        let mut placed = rows
            .drain(..)
            .enumerate()
            .map(|(index, row)| {
                let sequence = tool_positions.get(&row.key).copied().flatten().or_else(|| {
                    row.sources
                        .iter()
                        .filter_map(|source| {
                            if let Some(index) = source.timeline_index {
                                let item = read.timeline.get(index)?;
                                message(item)
                                    .and_then(|message| {
                                        message
                                            .block_sequences
                                            .get(&source.block_index)
                                            .copied()
                                            .or(message.observation_sequence)
                                    })
                                    .or_else(|| {
                                        read.timeline_sequences.get(index).copied().flatten()
                                    })
                            } else {
                                live.get(&source.key)
                                    .or_else(|| native.get(&source.key))
                                    .copied()
                                    .flatten()
                            }
                        })
                        .min()
                });
                let user_boundary = sequence.is_none()
                    && row.sources.iter().any(|source| {
                        source
                            .timeline_index
                            .and_then(|index| read.timeline.get(index))
                            .and_then(message)
                            .is_some_and(|message| message.role == MessageRole::User)
                    });
                (index, sequence, row, user_boundary)
            })
            .collect::<Vec<_>>();
        // Saved user messages without local observations are canonical turn
        // boundaries. An earlier-observed reply must not cross its prompt just
        // because history delivered that prompt after streaming had started.
        // Within each region, unsequenced rows stay anchored to the preceding
        // observation; the unsequenced prefix keeps its canonical placement.
        let mut begin = 0;
        while begin < placed.len() {
            let end = (begin..placed.len())
                .find(|index| placed[*index].3)
                .unwrap_or(placed.len());
            let region = &mut placed[begin..end];
            if let Some(first) = region
                .iter()
                .position(|(_, sequence, _, _)| sequence.is_some())
            {
                let tail = &mut region[first..];
                let mut preceding = 0;
                let anchors = tail
                    .iter()
                    .map(|(index, sequence, _, _)| {
                        preceding = sequence.unwrap_or(preceding);
                        (*index, (preceding, usize::from(sequence.is_none()), *index))
                    })
                    .collect::<HashMap<_, _>>();
                tail.sort_by_key(|(index, _, _, _)| anchors[index]);
            }
            begin = end + 1;
        }
        let remap = placed
            .iter()
            .enumerate()
            .map(|(new, (old, _, _, _))| (*old, new))
            .collect::<HashMap<_, _>>();
        for (index, _, _, _) in &mut self.tool_rows {
            *index = remap[index];
        }
        rows.extend(placed.into_iter().map(|(_, _, row, _)| row));
    }
}
