use serde_json::Value;

use super::StreamingMessage;
use crate::session::message::{ContentBlock, MessageDelta};

impl StreamingMessage {
    /// Apply one adapter-normalized delta to this sparse streaming draft.
    ///
    /// This is a pure in-memory block merge: it does not read events, clocks,
    /// facades or the filesystem, and it never commits a message. Batch
    /// children are applied recursively in source order. Unsequenced token
    /// chunks are not deduplicated and no sequence or envelope offset is
    /// inspected; the caller owns envelope scope and sequence.
    ///
    /// A missing [`MessageDelta::Unknown`] slot appends after the current
    /// highest slot, starting at 1. This returns the raw evidence for unknown
    /// deltas that have no representable sparse slot because the highest slot
    /// is `usize::MAX`; the caller retains that evidence outside the draft.
    pub fn apply_delta(&mut self, delta: MessageDelta) -> Vec<Value> {
        match delta {
            MessageDelta::Batch(deltas) => {
                let mut unplaced = Vec::new();
                for delta in deltas {
                    unplaced.extend(self.apply_delta(delta));
                }
                unplaced
            }
            MessageDelta::ToolPresentations(presentations) => {
                self.tool_presentations.extend(presentations);
                Vec::new()
            }
            MessageDelta::Text { index, delta } => {
                self.append_text(index, &delta, false);
                Vec::new()
            }
            MessageDelta::Thinking { index, delta } => {
                self.append_text(index, &delta, true);
                Vec::new()
            }
            MessageDelta::TextEnd { index, content } => {
                self.blocks.insert(index, ContentBlock::Text(content));
                Vec::new()
            }
            MessageDelta::ThinkingEnd { index, content } => {
                self.blocks.insert(index, ContentBlock::Thinking(content));
                Vec::new()
            }
            MessageDelta::ToolStart { index, id, name } => {
                self.blocks.insert(
                    index,
                    ContentBlock::ToolCall {
                        id,
                        name,
                        arguments: Value::Object(Default::default()),
                        argument_buffer: String::new(),
                    },
                );
                Vec::new()
            }
            MessageDelta::ToolArguments { index, delta } => {
                if let Some(ContentBlock::ToolCall {
                    argument_buffer, ..
                }) = self.blocks.get_mut(&index)
                {
                    argument_buffer.push_str(&delta);
                }
                Vec::new()
            }
            MessageDelta::ToolEnd { index, block } => {
                self.blocks.insert(index, block);
                Vec::new()
            }
            MessageDelta::Unknown { index, raw } => {
                let index = index.or_else(|| {
                    self.blocks
                        .keys()
                        .next_back()
                        .copied()
                        .unwrap_or_default()
                        .checked_add(1)
                });
                if let Some(index) = index {
                    self.blocks.insert(index, ContentBlock::Unknown(raw));
                    Vec::new()
                } else {
                    vec![raw]
                }
            }
        }
    }

    fn append_text(&mut self, index: usize, delta: &str, thinking: bool) {
        let block = self.blocks.entry(index).or_insert_with(|| {
            if thinking {
                ContentBlock::Thinking(String::new())
            } else {
                ContentBlock::Text(String::new())
            }
        });
        match block {
            ContentBlock::Text(text) | ContentBlock::Thinking(text) => text.push_str(delta),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
