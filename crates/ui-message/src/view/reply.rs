//! UI-only readable reply copy. A footer owns only its bounded user segment.
//! No available row evidence proves steering belongs to the same work interval;
//! user boundaries conservatively fence Copy rather than fabricate a TurnId.
use nsh_core::prelude::*;
use octarium_i18n::message::MessageId;
use octarium_ui_text::TextDocument;
use octarium_ui_theme::style::{self, dimension};

use super::ViewCopy;
use crate::rows::{RowId, RowPresentation, SectionKey, TranscriptRow};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Reply {
    pub owner: RowId,
    pub sections: Vec<(SectionKey, std::sync::Arc<str>)>,
}

pub(super) fn for_owner(rows: &[TranscriptRow], owner: RowId) -> Option<Reply> {
    let index = rows.iter().position(|row| row.id == owner)?;
    let boundary =
        |row: &TranscriptRow| row.work_footer || row.presentation == RowPresentation::User;
    let start = rows[..index]
        .iter()
        .rposition(boundary)
        .map_or(0, |i| i + 1);
    let end = if rows[index].work_footer {
        index
    } else {
        // Only the next boundary can own this prose, not any future footer in
        // the transcript. An intervening user keeps the earlier fallback stable.
        let end = rows[index + 1..]
            .iter()
            .position(boundary)
            .map_or(rows.len(), |i| index + 1 + i);
        if rows.get(end).is_some_and(|row| row.work_footer) {
            return None;
        }
        if rows[start..end]
            .iter()
            .rposition(|row| row.presentation == RowPresentation::Assistant)
            .map(|i| i + start)
            != Some(index)
        {
            return None;
        }
        end
    };
    let sections = rows[start..end]
        .iter()
        .filter(|row| row.presentation == RowPresentation::Assistant)
        .flat_map(|row| row.sections.iter())
        .filter(|section| !section.text.is_empty())
        .map(|section| (section.key, section.text.clone()))
        .collect::<Vec<_>>();
    (!sections.is_empty()).then_some(Reply { owner, sections })
}

#[cfg(test)]
mod tests;

pub(super) fn copy_action(
    row: ReadSignal<TranscriptRow>,
    current: Memo<Vec<TranscriptRow>>,
    copy: ViewCopy,
    footer: bool,
    enabled: bool,
) -> impl IntoElement {
    each(
        move || {
            let row = row.get();
            if !enabled || row.work_footer != footer {
                return Vec::new();
            }
            current
                .with(|rows| for_owner(rows, row.id))
                .into_iter()
                .collect::<Vec<_>>()
        },
        |reply| reply.owner,
        move |reply, _| {
            let owner = reply.get_untracked().owner;
            style::compact_icon_action("copy")
                .w(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                .h(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                .accessibility_label(move || {
                    Some(
                        copy.with(|i18n| i18n.borrow_mut().tr(MessageId::SessionCopyReply, &[]))
                            .into(),
                    )
                })
                .on_press(move || {
                    let captured = reply.get_untracked();
                    if current
                        .with_untracked(|rows| for_owner(rows, owner))
                        .as_ref()
                        == Some(&captured)
                    {
                        // Preserve section order and raw readable prose, separated
                        // by the existing paragraph convention; no tool/Thinking.
                        let text = captured
                            .sections
                            .iter()
                            .map(|(_, text)| text.as_ref())
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        TextDocument::new(format!("reply-{owner:?}"), text.into()).copy_source();
                    }
                })
        },
    )
}
