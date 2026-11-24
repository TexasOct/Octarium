//! Wire-compatible serde adapters for message fields whose domain types
//! carry richer shapes (`Duration`, `Range<usize>`, tuple variants).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{MessageDuration, MessageNoticeFact, MessageNoticeOutcome};
use crate::clock::BoundedElapsedMs;

pub(super) mod execution_ranges {
    use std::{collections::BTreeMap, ops::Range};

    use serde::{
        Deserialize, Deserializer, Serialize, Serializer,
        ser::{SerializeMap, SerializeSeq},
    };

    #[derive(Serialize, Deserialize)]
    struct TextRange {
        start: usize,
        end: usize,
    }

    struct RangesRef<'a>(&'a [Range<usize>]);

    impl Serialize for RangesRef<'_> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
            for range in self.0 {
                seq.serialize_element(&TextRange {
                    start: range.start,
                    end: range.end,
                })?;
            }
            seq.end()
        }
    }

    pub(in super::super) fn serialize<S: Serializer>(
        value: &BTreeMap<usize, Vec<Range<usize>>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(value.len()))?;
        for (index, ranges) in value {
            map.serialize_entry(index, &RangesRef(ranges))?;
        }
        map.end()
    }

    pub(in super::super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<usize, Vec<Range<usize>>>, D::Error> {
        let raw: BTreeMap<usize, Vec<TextRange>> = crate::numeric_map::deserialize(deserializer)?;
        Ok(raw
            .into_iter()
            .map(|(index, ranges)| {
                (
                    index,
                    ranges
                        .into_iter()
                        .map(|range| range.start..range.end)
                        .collect(),
                )
            })
            .collect())
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MessageDurationKind {
    ToolExecution,
    Response,
}

#[derive(Serialize, Deserialize)]
struct MessageDurationRepr {
    elapsed_ms: BoundedElapsedMs,
    kind: MessageDurationKind,
}

impl Serialize for MessageDuration {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let repr = match self {
            Self::ToolExecution(elapsed) => MessageDurationRepr {
                elapsed_ms: BoundedElapsedMs::saturating(*elapsed),
                kind: MessageDurationKind::ToolExecution,
            },
            Self::Response(elapsed) => MessageDurationRepr {
                elapsed_ms: BoundedElapsedMs::saturating(*elapsed),
                kind: MessageDurationKind::Response,
            },
        };
        repr.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for MessageDuration {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = MessageDurationRepr::deserialize(deserializer)?;
        Ok(match repr.kind {
            MessageDurationKind::ToolExecution => Self::ToolExecution(repr.elapsed_ms.duration()),
            MessageDurationKind::Response => Self::Response(repr.elapsed_ms.duration()),
        })
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum MessageNoticeFactRef<'a> {
    Text {
        text: &'a str,
    },
    Duration {
        elapsed_ms: BoundedElapsedMs,
    },
    Outcome {
        subject: &'a str,
        outcome: MessageNoticeOutcome,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum MessageNoticeFactOwned {
    Text {
        text: String,
    },
    Duration {
        elapsed_ms: BoundedElapsedMs,
    },
    Outcome {
        subject: String,
        outcome: MessageNoticeOutcome,
    },
}

impl Serialize for MessageNoticeFact {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Text(text) => MessageNoticeFactRef::Text { text }.serialize(serializer),
            Self::Duration(duration) => MessageNoticeFactRef::Duration {
                elapsed_ms: BoundedElapsedMs::saturating(*duration),
            }
            .serialize(serializer),
            Self::Outcome { subject, outcome } => MessageNoticeFactRef::Outcome {
                subject,
                outcome: *outcome,
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for MessageNoticeFact {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match MessageNoticeFactOwned::deserialize(deserializer)? {
            MessageNoticeFactOwned::Text { text } => Self::Text(text),
            MessageNoticeFactOwned::Duration { elapsed_ms } => {
                Self::Duration(elapsed_ms.duration())
            }
            MessageNoticeFactOwned::Outcome { subject, outcome } => {
                Self::Outcome { subject, outcome }
            }
        })
    }
}
