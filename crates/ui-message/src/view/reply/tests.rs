//! Exercise the actual canonical projector, not fabricated turn identities.
use std::{collections::BTreeMap, time::Instant};

use octarium_domain::settings::locale::SupportedLocale;

use super::*;
use crate::{
    domain::{
        ConversationPhase, TimelineItem,
        session::message::{ContentBlock, MessageRole, NormalizedMessage},
    },
    groups::ActivityGroups,
    input::{TranscriptRead, TranscriptRevision},
    locale::SessionLocale,
    presentation::Presentation,
    rows,
};

fn message(role: MessageRole, text: &str, history: bool) -> TimelineItem {
    let message = NormalizedMessage::new(
        role,
        vec![ContentBlock::Text(text.into())],
        serde_json::json!({}),
    );
    if history {
        TimelineItem::HistoryMessage(message)
    } else {
        TimelineItem::Message(message)
    }
}
fn duration() -> TimelineItem {
    TimelineItem::WorkDuration(std::time::Duration::from_secs(2))
}
fn project(timeline: &[TimelineItem], live: bool, locale: SupportedLocale) -> Vec<TranscriptRow> {
    let activities = BTreeMap::new();
    let mut presentation = Presentation::default();
    presentation.update_read(
        TranscriptRead::new(
            timeline,
            None,
            false,
            &ConversationPhase::Settled,
            &activities,
            TranscriptRevision::Canonical(1),
            TranscriptRevision::NoStream,
            None,
            None,
            &[],
            live.then(Instant::now),
        ),
        |_, _| true,
    );
    let mut groups = ActivityGroups::default();
    groups.rebuild(&presentation.rows, |_| false);
    rows::project(
        rows::next_namespace(),
        &groups,
        &SessionLocale::new(locale),
        live.then(Instant::now),
    )
}
fn replies(rows: &[TranscriptRow]) -> Vec<Reply> {
    let indexed = super::project(rows);
    // Keep the original per-owner implementation as the activation-time oracle:
    // the shared projection must agree for every boundary and fallback.
    for row in rows {
        assert_eq!(indexed.get(&row.id).cloned(), for_owner(rows, row.id));
    }
    rows.iter()
        .filter_map(|row| indexed.get(&row.id).cloned())
        .collect()
}
fn text(reply: &Reply) -> String {
    reply
        .sections
        .iter()
        .map(|(_, text)| text.as_ref())
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[test]
fn mixed_history_fallback_stays_owned_when_later_settled_or_live_footer_arrives() {
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        for live in [false, true] {
            let mut timeline = vec![
                message(MessageRole::User, "User A", true),
                message(MessageRole::Assistant, "A exact 中文", true),
            ];
            let before = project(&timeline, false, locale);
            assert_eq!(
                replies(&before).iter().map(text).collect::<Vec<_>>(),
                ["A exact 中文"]
            );
            timeline.extend([
                message(MessageRole::User, "User B", false),
                message(MessageRole::Assistant, "B raw\nsecond line", false),
            ]);
            if !live {
                timeline.push(duration());
            }
            let rows = project(&timeline, live, locale);
            let copies = replies(&rows);
            assert_eq!(
                copies.iter().map(text).collect::<Vec<_>>(),
                ["A exact 中文", "B raw\nsecond line"]
            );
            assert!(
                !rows
                    .iter()
                    .find(|r| r.id == copies[0].owner)
                    .unwrap()
                    .work_footer
            );
            assert!(
                rows.iter()
                    .find(|r| r.id == copies[1].owner)
                    .unwrap()
                    .work_footer
            );
            let captured = copies[1].clone();
            let mut updated = rows.clone();
            let changed = updated
                .iter_mut()
                .find(|r| {
                    r.presentation == RowPresentation::Assistant
                        && r.sections[0].text.as_ref().starts_with('B')
                })
                .unwrap();
            changed.sections[0].text = "B replacement".into();
            assert_ne!(
                for_owner(&updated, captured.owner).unwrap(),
                captured,
                "old callback must reject changed raw source"
            );
            assert_eq!(text(&replies(&updated)[0]), "A exact 中文");
        }
    }
}

#[test]
fn footer_then_fallback_then_footer_never_crosses_the_middle_user_segment() {
    for live in [false, true] {
        let mut timeline = vec![
            message(MessageRole::User, "User A", true),
            message(MessageRole::Assistant, "A", true),
            duration(),
            message(MessageRole::User, "User B", true),
            message(MessageRole::Assistant, "B", true),
            message(MessageRole::User, "User C", false),
            message(MessageRole::Assistant, "C commentary", false),
            message(MessageRole::Assistant, "C final", false),
        ];
        if !live {
            timeline.push(duration());
        }
        let rows = project(&timeline, live, SupportedLocale::EnUs);
        let copies = replies(&rows);
        assert_eq!(
            copies.iter().map(text).collect::<Vec<_>>(),
            ["A", "B", "C commentary\n\nC final"]
        );
        assert_eq!(
            copies
                .iter()
                .map(|reply| rows
                    .iter()
                    .find(|row| row.id == reply.owner)
                    .unwrap()
                    .work_footer)
                .collect::<Vec<_>>(),
            [true, false, true]
        );
    }
}

#[test]
fn unproven_steering_is_a_conservative_user_fence_even_for_live_adjacent_sequences() {
    for live in [false, true] {
        let mut timeline = vec![
            message(MessageRole::User, "initial prompt", false),
            message(MessageRole::Assistant, "commentary", false),
            message(MessageRole::User, "possible steering", false),
            message(MessageRole::Assistant, "final answer", false),
        ];
        // Being non-history or observed consecutively is not same-work proof.
        for (i, item) in timeline.iter_mut().enumerate() {
            if let TimelineItem::Message(message) = item {
                message.observation_sequence = Some(i as u64 + 1);
            }
        }
        if !live {
            timeline.push(duration());
        }
        let rows = project(&timeline, live, SupportedLocale::EnUs);
        assert_eq!(
            replies(&rows).iter().map(text).collect::<Vec<_>>(),
            ["commentary", "final answer"]
        );
    }
}

#[test]
fn shared_index_matches_activation_oracle_for_boundary_combinations() {
    let seed = project(
        &[
            message(MessageRole::User, "user", true),
            message(MessageRole::Assistant, "assistant", true),
            duration(),
            message(MessageRole::Assistant, "", true),
            message(MessageRole::Assistant, "tail", true),
        ],
        false,
        SupportedLocale::EnUs,
    );
    for combination in 0..625 {
        let mut remaining = combination;
        let mut rows = seed[..4].to_vec();
        for row in &mut rows {
            row.work_footer = false;
            match remaining % 5 {
                0 => row.presentation = RowPresentation::User,
                1 => row.presentation = RowPresentation::Assistant,
                2 => {
                    row.presentation = RowPresentation::Notice;
                    row.work_footer = true;
                }
                3 => {
                    row.presentation = RowPresentation::Assistant;
                    row.sections.clear();
                }
                _ => row.presentation = RowPresentation::Inset,
            }
            remaining /= 5;
        }
        replies(&rows);
    }
}

#[test]
fn unchanged_reply_selector_does_not_notify_action_region() {
    use std::{cell::Cell, rc::Rc};

    use nsh_core::element::reactive::{Runtime, create_root};
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, ()) = create_root(|| {
        let rows = project(
            &[
                message(MessageRole::User, "User A", true),
                message(MessageRole::Assistant, "A", true),
                message(MessageRole::User, "User B", true),
                message(MessageRole::Assistant, "B", true),
            ],
            false,
            SupportedLocale::EnUs,
        );
        let first = signal(rows[1].clone());
        let second = rows[3].id;
        let live = signal(rows);
        let projections = Rc::new(Cell::new(0));
        let observed = projections.clone();
        let index = computed(move || {
            observed.set(observed.get() + 1);
            live.with(|rows| super::project(rows))
        });
        let selected = selected_reply(first.read_only(), index, false, true);
        let notifications = Rc::new(Cell::new(0));
        let observed = notifications.clone();
        let dependent = computed(move || {
            selected.with(|_| observed.set(observed.get() + 1));
        });
        dependent.get_untracked();
        let before = notifications.get();
        for seq in 0..10 {
            live.update(|rows| {
                rows.iter_mut()
                    .find(|row| row.id == second)
                    .unwrap()
                    .sections[0]
                    .text = format!("B-{seq}").into()
            });
            dependent.get_untracked();
        }
        assert_eq!(
            projections.get(),
            11,
            "one projection per observed revision"
        );
        assert_eq!(
            notifications.get(),
            before,
            "unrelated tail reconciled action"
        );
        live.update(|rows| rows[1].sections[0].text = "A updated".into());
        dependent.get_untracked();
        assert_eq!(notifications.get(), before + 1);
        assert_eq!(text(&selected.get_untracked().unwrap()), "A updated");
        live.set(Vec::new());
        dependent.get_untracked();
        assert!(
            selected.get_untracked().is_none(),
            "retirement removes Copy"
        );
    });
    owner.dispose();
}

#[test]
fn standalone_commentary_is_copied_exactly_once_before_final() {
    let commentary = TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text("original commentary\n中文".into())],
        serde_json::json!({}),
    ));
    let rows = project(
        &[
            commentary,
            message(MessageRole::Assistant, "final original", false),
            duration(),
        ],
        false,
        SupportedLocale::EnUs,
    );
    assert!(!rows[0].group);
    let copies = replies(&rows);
    assert_eq!(copies.len(), 1);
    assert_eq!(
        text(&copies[0]),
        "original commentary\n中文\n\nfinal original"
    );
}
