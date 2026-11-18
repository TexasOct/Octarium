//! S1 fixed-text input only: no provider, store, filesystem, clock or configuration reads.
use octarium_api::{
    BackendId, ServiceId, SessionKey, WorkspaceKey,
    snapshots::{OpeningSnapshot, SessionSnapshot, SettingsSnapshot},
};
use octarium_domain::{
    ConversationSnapshot, ConversationState, RuntimeState, SessionId, SessionSummary, TimelineItem,
    session::{
        message::{ContentBlock, MessageRole, NormalizedMessage},
        provenance::TranscriptSnapshot,
    },
    workspace::WorkspaceId,
};
use serde::Serialize;

const USER_TEXT: &str = "Synthetic user message. This fixed paragraph exercises transcript scrolling without reading user data.";
const ASSISTANT_TEXT: &str = "Synthetic assistant reply. This fixed paragraph keeps the S1 text-only workload deterministic and repeatable.";
const REVISION: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct FixtureStats {
    pub message_count: usize,
    /// UTF-8 payload bytes only, not allocated/live memory.
    pub source_text_bytes: usize,
    pub source_entry_id_bytes: usize,
    pub source_raw_json_bytes: usize,
    /// FNV-1a 64 over a versioned, length-prefixed canonical source description.
    /// Not a cryptographic digest; excludes generated native/projector identities.
    pub checksum_fnv1a64: u64,
}

pub(super) struct Fixture {
    pub service: ServiceId,
    pub snapshot: SessionSnapshot,
    pub stats: FixtureStats,
}

/// Build a fresh immutable S1 snapshot. Rebuilding gives the same source identities
/// and revisions. Use a fresh Transcripts owner for a different fixture size: the
/// projector keys by service/session/incarnation and transcript.sources/stream,
/// not SessionSnapshot.revision. Mutating content under this revision is invalid.
pub(super) fn build(message_count: usize) -> Result<Fixture, &'static str> {
    if !(1..=5000).contains(&message_count) {
        return Err("S1 message count must be in 1..=5000");
    }
    let backend = BackendId::parse("scroll-memory-s1").expect("fixed backend identity");
    let service = ServiceId {
        backend: backend.clone(),
        epoch: 1,
    };
    let session = SessionId("scroll-memory-s1-session".into());
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend,
            workspace: WorkspaceId::parse("scroll-memory-s1-workspace")
                .expect("fixed workspace identity"),
        },
        session: session.clone(),
    };
    let mut state = ConversationState::default();
    let mut stats = FixtureStats {
        message_count,
        source_text_bytes: 0,
        source_entry_id_bytes: 0,
        source_raw_json_bytes: 0,
        checksum_fnv1a64: 0xcbf29ce484222325,
    };
    checksum_field(&mut stats.checksum_fnv1a64, b"scroll-memory-s1-v1");
    checksum_field(
        &mut stats.checksum_fnv1a64,
        &(message_count as u64).to_le_bytes(),
    );
    for index in 0..message_count {
        let (role, role_name, text) = if index % 2 == 0 {
            (MessageRole::User, "user", USER_TEXT)
        } else {
            (MessageRole::Assistant, "assistant", ASSISTANT_TEXT)
        };
        let entry_id = format!("scroll-memory-s1-entry-{index:04}");
        let sequence = index as u64 + 1;
        let raw = serde_json::json!({"role": role_name, "content": text});
        let raw_bytes = serde_json::to_vec(&raw).expect("synthetic JSON serializes");
        for field in [
            role_name.as_bytes(),
            entry_id.as_bytes(),
            &sequence.to_le_bytes(),
            text.as_bytes(),
            &raw_bytes,
        ] {
            checksum_field(&mut stats.checksum_fnv1a64, field);
        }
        stats.source_text_bytes += text.len();
        stats.source_entry_id_bytes += entry_id.len();
        stats.source_raw_json_bytes += raw_bytes.len();
        let mut message = NormalizedMessage::new(role, vec![ContentBlock::Text(text.into())], raw);
        message.source_entry_id = Some(entry_id);
        message.observation_sequence = Some(sequence);
        state.timeline.push(TimelineItem::HistoryMessage(message));
        state.timeline_sequences.push(Some(sequence));
    }
    let conversation = ConversationSnapshot::from(&state);
    let snapshot = SessionSnapshot {
        reading_window: None,
        read_state: Default::default(),
        key,
        summary: SessionSummary {
            id: session,
            session_file: None,
            workspace_root: Default::default(),
            name: Some("Synthetic S1 scroll memory".into()),
            name_display: None,
            first_message: None,
            last_activity: 0,
            runtime_state: RuntimeState::Dormant,
            unread_activity: false,
        },
        opening: Some(OpeningSnapshot {
            incarnation: 1,
            history_loading: false,
            history_error: None,
            source_revision: REVISION,
        }),
        generation: None,
        input_capabilities: None,
        permissions: Vec::new(),
        permission_timeout: None,
        commands: None,
        transition_prepared: false,
        extension_request_version: None,
        editor_text: None,
        revision: REVISION,
        transcript: TranscriptSnapshot {
            sources: REVISION,
            ..Default::default()
        },
        conversation,
        settings: SettingsSnapshot::default(),
        runtime: RuntimeState::Dormant,
        queue: Vec::new(),
        queue_state: None,
    };
    Ok(Fixture {
        service,
        snapshot,
        stats,
    })
}

fn checksum_field(checksum: &mut u64, bytes: &[u8]) {
    for byte in (bytes.len() as u64)
        .to_le_bytes()
        .iter()
        .chain(bytes.iter())
    {
        *checksum ^= u64::from(*byte);
        *checksum = checksum.wrapping_mul(0x100000001b3);
    }
}

#[cfg(test)]
mod tests;
