//! Session facts for tabs, derived from the same admitted snapshot as the row.
use octarium_api::{snapshots::SessionSnapshot, terminal_agents::TerminalAgentKind};
use octarium_domain::{
    RuntimeState,
    session::{
        conversation::{ConversationPhase, TimelineItem},
        message::MessageRole,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NativeTab {
    pub(crate) agent: Option<TerminalAgentKind>,
    /// Exact advertised agent; the icon intentionally groups native and ACP Codex.
    pub(crate) settings_agent: Option<String>,
    pub(crate) completion: Option<(String, Outcome)>,
    pub(crate) unread: bool,
    /// Producer-reported epoch seconds. `None` is unknown; it is never rendered
    /// as an elapsed/relative time or as an invented current time.
    pub(crate) last_activity: Option<u64>,
    /// Reserved for the paused Sessions list; no preview is projected while
    /// that surface is disconnected.
    pub(crate) preview: Option<String>,
}

impl NativeTab {
    pub(crate) fn from_snapshot(snapshot: &SessionSnapshot) -> Self {
        let agent = match snapshot.settings.agent.as_deref() {
            Some("pi") => Some(TerminalAgentKind::Pi),
            Some("codex" | "codex-acp") => Some(TerminalAgentKind::Codex),
            _ => None,
        };
        // Retained work boundaries do not depend on optional producer message
        // IDs (live Pi has none). Use the exact measured value: history replay
        // preserves it but clears the boundary's observation sequence.
        // A boundary alone is not completion: waits/stops also close work.
        let answer = snapshot
            .conversation
            .timeline
            .iter()
            .rev()
            .find_map(|item| match item {
                TimelineItem::Message(message) | TimelineItem::HistoryMessage(message)
                    if matches!(message.role, MessageRole::User | MessageRole::Assistant) =>
                {
                    Some(message)
                }
                _ => None,
            });
        let failed = snapshot.conversation.phase == ConversationPhase::Failed
            || answer.is_some_and(|message| message.was_failed());
        let completion = if snapshot.conversation.phase.is_finished()
            && matches!(snapshot.runtime, RuntimeState::Idle | RuntimeState::Dormant)
            && !answer.is_some_and(|message| message.was_aborted())
            && (failed || answer.is_some_and(|message| message.role == MessageRole::Assistant))
        {
            snapshot
                .conversation
                .timeline
                .iter()
                .rev()
                .find_map(|item| {
                    if let TimelineItem::WorkDuration(duration) = item {
                        Some((
                            format!("work:{}", duration.as_nanos()),
                            if failed {
                                Outcome::Error
                            } else {
                                Outcome::Success
                            },
                        ))
                    } else {
                        None
                    }
                })
        } else {
            None
        };
        Self {
            settings_agent: snapshot.settings.agent.clone(),
            agent,
            completion,
            unread: snapshot.summary.unread_activity,
            last_activity: (snapshot.summary.last_activity != 0)
                .then_some(snapshot.summary.last_activity),
            // Sessions-list data wiring is paused, not merely hidden.
            preview: None,
        }
    }
}

// Retain the bounded preview implementation for a future explicit list task.
// fn message_preview(
// message: &octarium_domain::session::message::NormalizedMessage,
// ) -> Option<String> {
// use octarium_domain::session::message::ContentBlock;
//
// Normalize incrementally and stop after one non-whitespace look-ahead.
// split_whitespace() would first scan an entire unbroken streaming word.
// let chars = message
// .blocks
// .iter()
// .filter_map(|block| match block {
// ContentBlock::Text(text) => Some(text.as_str()),
// _ => None,
// })
// .flat_map(|text| std::iter::once(' ').chain(text.chars()));
// let mut bounded = String::new();
// let mut count = 0;
// let mut pending_space = false;
// for ch in chars {
// if ch.is_whitespace() {
// pending_space = !bounded.is_empty();
// continue;
// }
// for next in pending_space
// .then_some(' ')
// .into_iter()
// .chain(std::iter::once(ch))
// {
// if count == 160 {
// bounded.pop();
// bounded.push('…');
// return Some(bounded);
// }
// bounded.push(next);
// count += 1;
// }
// pending_space = false;
// }
// (!bounded.is_empty()).then_some(bounded)
// }
