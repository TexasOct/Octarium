//! Canonical child conversation reading over the shared presentation owner.
//!
//! [`crate::stream`] decides the canonical ancestry replay and the producer live
//! tail; `octarium_ui_message::presentation` decides rows, tool pairing and
//! disclosure identity, and `octarium_ui_message::rows` is the one row DTO.
//! There is no second matching algorithm and no fabricated parent
//! conversation. Bounded producer evidence stays the fallback whenever the
//! canonical reading is unavailable.

use std::sync::Arc;

use octarium_domain::{
    session::subagents::observation::{
        ObservationInspection, ObservationStreamMessage, ObservationStreamPhase, ObservationTarget,
    },
    settings::locale::SupportedLocale,
};
use octarium_ui_message::{
    groups::ActivityGroups,
    input::{LiveMessage, TranscriptRead, TranscriptRevision},
    locale::SessionLocale,
    presentation::Presentation,
    rows::{self, TranscriptRow},
};

use crate::stream::{ChildConversation, ChildReadingGap, ChildReadingKind};

/// What the visible reading actually is, so an empty ancestry is never shown as
/// a canonical conversation and a carried reading is never shown as fresh.
#[derive(Clone, Debug, PartialEq)]
pub enum ReadingStatus {
    /// Verified canonical ancestry; `tail` live projections may follow it.
    Canonical {
        ancestry: usize,
        tail: usize,
    },
    /// No canonical history; only the capture's typed live tail is readable.
    LiveOnly {
        tail: usize,
    },
    Unavailable(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChildReading {
    pub rows: Arc<Vec<TranscriptRow>>,
    pub status: ReadingStatus,
    /// The previous correlated reading carried across an explicit refresh; the
    /// current request has not adopted its own reply yet.
    pub last_good: bool,
}

/// Retained reading of one original inspection request. `Presentation` owns the
/// source/stream revision custody and `ActivityGroups` owns the current
/// secondary action chains, so an adopted revision neither replays unrelated
/// history nor re-implements grouping.
pub struct Reader {
    namespace: u64,
    locale: SessionLocale,
    conversation: ChildConversation,
    presentation: Presentation,
    groups: ActivityGroups,
    reading: Option<Arc<ChildReading>>,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            namespace: rows::next_namespace(),
            locale: SessionLocale::new(SupportedLocale::EnUs),
            conversation: ChildConversation::default(),
            presentation: Presentation::default(),
            groups: ActivityGroups::default(),
            reading: None,
        }
    }
}

impl Reader {
    pub fn reading(&self) -> Option<Arc<ChildReading>> {
        self.reading.clone()
    }

    /// Retained rows carry projected strings, so a locale switch reprojects the
    /// reading in place and keeps its status, refresh note and disclosure keys.
    pub fn set_locale(&mut self, locale: SupportedLocale) -> bool {
        if self.locale.locale() == locale {
            return false;
        }
        self.locale.set_locale(locale);
        if let Some(reading) = self.reading.clone() {
            let rows = rows::project(self.namespace, &self.groups, &self.locale, None);
            self.reading = Some(Arc::new(ChildReading {
                rows: Arc::new(rows),
                ..reading.as_ref().clone()
            }));
        }
        true
    }

    /// Mark the moved-in reading as carried across an explicit refresh. The same
    /// reader (namespace, presentation, conversation, grouping and coherent
    /// baseline) is reused, so disclosure keys and source correspondence are the
    /// real ones; only the "not yet adopted by this request" note is new.
    pub fn mark_refreshing(&mut self) -> bool {
        let Some(reading) = self.reading.clone() else {
            return false;
        };
        if reading.last_good {
            return false;
        }
        self.reading = Some(Arc::new(ChildReading {
            last_good: true,
            ..reading.as_ref().clone()
        }));
        true
    }

    /// This request received evidence identical to the adopted baseline, so the
    /// carried reading is now its own: clear the refresh note without replaying.
    pub fn settle(&mut self) -> bool {
        let Some(reading) = self.reading.clone() else {
            return false;
        };
        if !reading.last_good {
            return false;
        }
        self.reading = Some(Arc::new(ChildReading {
            last_good: false,
            ..reading.as_ref().clone()
        }));
        true
    }

    /// Adopt the correlated inspected reply for this original request. Returns
    /// whether the visible reading changed; an equal reading (including an equal
    /// `Unavailable`) is not republished, and a live-only revision never replays
    /// canonical history.
    pub fn adopt(&mut self, inspection: &ObservationInspection) -> bool {
        let child = child_identity(&inspection.reply.target);
        self.conversation.update(inspection);
        let canonical = self.conversation.canonical().to_owned();
        let live = self.conversation.live().to_owned();
        let reading = match self.conversation.gap() {
            Some(gap) => ChildReading {
                rows: Arc::new(Vec::new()),
                status: ReadingStatus::Unavailable(unavailable(gap)),
                last_good: false,
            },
            None => {
                let tail = live_messages(&child, self.conversation.tail());
                let state = self.conversation.state();
                let read = TranscriptRead::new(
                    &state.timeline,
                    None,
                    false,
                    &state.phase,
                    &state.activities,
                    TranscriptRevision::Child {
                        identity: &child,
                        evidence: &canonical,
                    },
                    TranscriptRevision::Child {
                        identity: &child,
                        evidence: &live,
                    },
                    None,
                    None,
                    &[],
                    None,
                )
                .with_live_messages(&tail)
                .with_history_entries(&state.history_entries);
                self.presentation.update_read(read, |_, _| true);
                // Shared grouping owns the secondary action chains; group and
                // payload disclosure stay separate rows.
                self.groups.rebuild(&self.presentation.rows, |_| false);
                let rows = rows::project(self.namespace, &self.groups, &self.locale, None);
                let status = match self.conversation.kind() {
                    Some(ChildReadingKind::Canonical) => ReadingStatus::Canonical {
                        ancestry: self.conversation.ancestry(),
                        tail: self.conversation.tail().len(),
                    },
                    Some(ChildReadingKind::LiveOnly) => ReadingStatus::LiveOnly {
                        tail: self.conversation.tail().len(),
                    },
                    None => ReadingStatus::Unavailable(
                        "Child conversation reading is unavailable.".into(),
                    ),
                };
                ChildReading {
                    rows: Arc::new(rows),
                    status,
                    last_good: false,
                }
            }
        };
        if self.reading.as_deref() == Some(&reading) {
            return false;
        }
        self.reading = Some(Arc::new(reading));
        true
    }
}

/// One child conversation, not one transport handle: a producer that reconnects
/// after a restart rotates `node_id` while the child stays the same conversation.
/// The adopted reply's epoch and inventory correspondence are already fenced by
/// the original request, so a replaced source cannot reach this reader.
fn child_identity(target: &ObservationTarget) -> String {
    format!(
        "{}:{}:{}",
        target.identity.owner_session_uuid, target.identity.provider_id, target.identity.run_id
    )
}

fn unavailable(gap: &ChildReadingGap) -> String {
    match gap {
        ChildReadingGap::Uncaptured => {
            "Canonical child conversation unavailable: the producer returned a plugin preview, which is status metadata, not captured conversation evidence.".into()
        }
        ChildReadingGap::HistoryAbsent => {
            "Canonical child conversation unavailable: no canonical history and no typed live stream were returned.".into()
        }
        ChildReadingGap::AncestryRejected(error) => format!(
            "Canonical child conversation unavailable: the hydrated history has no usable active ancestry ({error})."
        ),
    }
}

/// Live tail identities are stable inside one child reading, so an unchanged
/// projection keeps its disclosure while a replaced one takes a new key.
fn live_messages(child: &str, tail: &[ObservationStreamMessage]) -> Vec<LiveMessage> {
    tail.iter()
        .filter_map(|projection| {
            let message = projection.normalized.as_ref()?.message.clone();
            let key = serde_json::to_string(&(
                child,
                projection.message_key.as_ref().unwrap_or(&projection.key),
                projection.block_offset,
            ))
            .ok()?;
            Some(
                LiveMessage::new(key, message)
                    .with_canonical_id(projection.canonical_id.clone())
                    .with_block_offset(projection.block_offset)
                    .with_streaming(projection.phase == ObservationStreamPhase::Streaming),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests;
