//! Existing draft-image metadata only; the original draft owner removes occurrences.
use nsh_base::button;
use nsh_core::prelude::*;

use super::binding::Proposal;
use crate::nsh::{
    controller::draft::attachment_draft::{AttachmentView, RemoveAttachment},
    ui::{
        shell::style::{self, ColorRole, ModernStyled, dimension, space, typography},
        state::ViewState,
    },
};

#[derive(Clone, PartialEq)]
struct Capture {
    source: Option<Proposal>,
    connection_request: u64,
    intent: RemoveAttachment,
    attachment: AttachmentView,
}

fn capture_key(capture: &Capture) -> impl std::hash::Hash + Eq + Clone + use<> {
    (
        capture.intent.key.clone(),
        match capture.intent.slot {
            octarium_domain::session::DraftMode::Prompt => 0_u8,
            octarium_domain::session::DraftMode::Steer => 1,
            octarium_domain::session::DraftMode::FollowUp => 2,
        },
        capture.intent.binding,
        capture.intent.restoration,
        capture.intent.occurrence,
        capture.connection_request,
        capture
            .source
            .as_ref()
            .map(|source| source.request.request_id),
    )
}

pub(super) fn tray(state: ViewState) -> impl IntoElement {
    // One local immediate-error owner; never interpret Model.error as our receipt.
    let failure = signal(None::<(Capture, String)>);
    let rows_state = state.clone();
    let rows = computed(move || {
        let source = rows_state.editor_proposal();
        let connection_request = rows_state.model.with(|model| model.request);
        rows_state
            .current
            .get()
            .map(|row| {
                row.composer
                    .attachments
                    .into_iter()
                    .map(|attachment| Capture {
                        source: source.clone(),
                        connection_request,
                        intent: RemoveAttachment {
                            key: row.key.clone(),
                            slot: row.composer.slot,
                            binding: row.composer.binding,
                            restoration: row.composer.restoration,
                            occurrence: attachment.occurrence,
                        },
                        attachment,
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    when(
        move || !rows.with(Vec::is_empty),
        move || {
            let state = state.clone();
            virtual_list(
            move || rows.with(Vec::len),
            move |position| {
                // The virtual position locates presentation only. A keyed child
                // captures immutable source/occurrence, never an index for removal.
                let cell = computed(move || {
                    rows.with(|rows| rows.get(position.index()).cloned())
                        .into_iter()
                        .collect::<Vec<_>>()
                });
                let state = state.clone();
                view().min_w(px(0.0)).child(each(
                    move || cell.get(),
                    capture_key,
                    move |capture, _| {
                        let captured = capture.get_untracked();
                        let gate = state.clone();
                        let remove = state.clone();
                        let feedback = state.clone();
                        let enabled_capture = captured.clone();
                        let remove_capture = captured.clone();
                        let feedback_capture = captured.clone();
                        view()
                            .flex_col()
                            .min_w(px(0.0))
                            .gap(px(space::XS))
                            .child(
                                view()
                                    .flex_row()
                                    .min_h(px(dimension::CONTROL))
                                    .min_w(px(0.0))
                                    .items_center()
                                    .gap(px(space::XS))
                                    .px(px(space::XS))
                                    .rounded(px(style::shape::CONTROL))
                                    .bg(style::color(ColorRole::Inset))
                                    .child(
                                        text(move || {
                                            let attachment = capture.get().attachment;
                                            format!(
                                                "{} · {} · {} encoded bytes",
                                                attachment.name,
                                                attachment.mime_type,
                                                attachment.encoded_bytes
                                            )
                                        })
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .modern_type(typography::SECONDARY)
                                        .text_color(style::color(ColorRole::Muted)),
                                    )
                                    .child(
                                        button()
                                            .accessibility_label(Some(
                                                format!("Remove attachment {}", captured.attachment.name).into(),
                                            ))
                                            .disabled(move || {
                                                gate.attachment_remove_disabled()
                                                    || gate.permission_source() != enabled_capture.source
                                                    || gate.model.with(|model| model.request) != enabled_capture.connection_request
                                            })
                                            .on_press(move || {
                                                let result = remove_capture.source.as_ref()
                                                    .ok_or_else(|| "Attachment source is unavailable.".to_owned())
                                                    .and_then(|source| remove.remove_attachment(source, remove_capture.intent.clone()));
                                                failure.set(result.err().map(|error| (remove_capture.clone(), error)));
                                            })
                                            .flex_none()
                                            .min_h(px(dimension::CONTROL))
                                            .px(px(space::XS))
                                            .rounded(px(style::shape::CONTROL))
                                            .text_color(style::color(ColorRole::Muted))
                                            .hover(|s| s.bg(style::color(ColorRole::Hover)))
                                            .active(|s| s.opacity(0.8))
                                            .focus(|s| s.bg(style::color(ColorRole::Hover)).text_color(style::color(ColorRole::Focus)))
                                            .disabled_style(|s| s.opacity(0.45))
                                            .child(text("Remove").modern_type(typography::SECONDARY)),
                                    ),
                            )
                            .child(
                                text(move || {
                                    if let Some((source, error)) = failure.get()
                                        && source == feedback_capture
                                    {
                                        return error;
                                    }
                                    if feedback.attachment_remove_disabled() {
                                        "Removal unavailable until this draft is editable and adopted.".into()
                                    } else {
                                        String::new()
                                    }
                                })
                                .modern_type(typography::SECONDARY)
                                .text_color(style::color(ColorRole::Muted)),
                            )
                    },
                ))
            },
        )
        .keys(move || {
            rows.with(|rows| {
                rows.iter()
                    .map(capture_key)
                    .collect::<Vec<_>>()
            })
        })
        .estimated_item_size(px(dimension::CONTROL))
        .w_full()
        .min_w(px(0.0))
        .flex_none()
        // This is a viewport budget, not an ingestion count or byte-size policy.
        .h(px(dimension::CONTROL))
        },
    )
}
