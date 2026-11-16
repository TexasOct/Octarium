//! Compact authoritative queue stack. Keys/receipts and commands stay worker-owned.
use nsh_core::prelude::*;
use octarium_api::commands::QueueItemAction;
use octarium_i18n::message::{MessageId, UiText};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};

use super::{Translations, tr};
use crate::{
    composer::state::{Composer, ComposerModel},
    controller::{QueueCard, StopTarget},
};

#[derive(Clone, PartialEq)]
struct Capture {
    target: Option<StopTarget>,
    card: QueueCard,
    steering: bool,
    ordinal: usize,
}

fn viewport_height(available: f32) -> f32 {
    if !available.is_finite() || available <= 0.0 {
        return 0.0;
    }
    // Three natural bars on a roomy pane, internal scroll beyond that. Short
    // panes spend at most 18% on queue previews, not a fourth large card.
    (available * 0.18)
        .min(dimension::QUEUE_MAX)
        .min((dimension::CONTROL_HEIGHT + space::XS) * 3.0)
}
fn status_icon(status: &UiText) -> Option<&'static str> {
    match status {
        UiText::Message {
            id: MessageId::SessionQueuePending,
            ..
        } => Some("loader-circle"),
        UiText::Message {
            id: MessageId::SessionQueueUnknown | MessageId::SessionQueueMalformed,
            ..
        } => Some("info"),
        UiText::Message {
            id: MessageId::SessionQueueRefused | MessageId::SessionQueueLegacyProof,
            ..
        } => Some("triangle-alert"),
        _ => None,
    }
}
fn level(notice: &UiText) -> octarium_ui_theme::design::FeedbackLevel {
    use octarium_ui_theme::design::FeedbackLevel;
    match notice {
        UiText::Message {
            id: MessageId::SessionQueueRefused,
            ..
        } => FeedbackLevel::Error,
        UiText::Message {
            id:
                MessageId::SessionQueueUnknown
                | MessageId::SessionQueueMalformed
                | MessageId::SessionQueueLegacyProof
                | MessageId::SessionQueuePaused,
            ..
        } => FeedbackLevel::Warning,
        _ => FeedbackLevel::Info,
    }
}
fn diagnostics(row: &crate::row::SessionRow) -> Vec<(u8, &'static str, UiText)> {
    let mut result = Vec::new();
    if let Some(icon) = status_icon(&row.queue.status) {
        result.push((0, icon, row.queue.status.clone()));
    }
    if row.queue.paused {
        result.push((1, "pause", UiText::message(MessageId::SessionQueuePaused)));
    }
    // Legacy Stop/recovery facts remain inspectable, never silently disappear
    // when the queue switches to compact presentation. Their producers retain
    // verbatim diagnostics; do not guess success/error from English text.
    for (key, text) in [
        (2, row.recovery_status.as_str()),
        (3, row.stop.status.as_str()),
        (4, row.permission_timeout.as_deref().unwrap_or_default()),
    ] {
        if !text.is_empty() {
            result.push((key, "info", UiText::verbatim(text)));
        }
    }
    result
}
pub(super) fn status<M: ComposerModel>(
    state: Composer<M>,
    available_height: Signal<f32>,
    copy: Translations,
) -> impl IntoElement {
    let current = state.current();
    let rows = computed(move || {
        current
            .get()
            .map(|row| {
                row.queue
                    .cards
                    .into_iter()
                    .enumerate()
                    .map(|(i, card)| Capture {
                        target: row.queue.target.clone(),
                        card,
                        steering: row.queue.steering,
                        ordinal: i + 1,
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    let notify = use_context::<super::ComposerFeedback>();
    let last: std::cell::RefCell<Option<(octarium_api::SessionKey, Vec<UiText>)>> =
        std::cell::RefCell::new(None);
    effect(move || {
        let next = current.get().map(|row| {
            let notices = diagnostics(&row)
                .into_iter()
                // Pending/applied receipts are ordinary delivery progress, not
                // feedback: they keep their docked icon but never interrupt.
                .filter(|(_, icon, _)| *icon != "loader-circle")
                .map(|(_, _, notice)| notice)
                .collect::<Vec<_>>();
            (row.key, notices)
        });
        if *last.borrow() == next {
            return;
        }
        if let (Some((key, notices)), Some(notify)) = (&next, &notify) {
            for notice in notices {
                if notice.is_empty() {
                    continue;
                }
                let known = last
                    .borrow()
                    .as_ref()
                    .is_some_and(|(previous, old)| previous == key && old.contains(notice));
                if !known {
                    (notify.0)(notice.clone(), level(notice));
                }
            }
        }
        *last.borrow_mut() = next;
    });
    let render = state;
    let inspecting = signal(None::<u8>);
    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .flex_none()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(space::XS))
                .child(each(
                    move || {
                        current
                            .get()
                            .map(|row| diagnostics(&row))
                            .unwrap_or_default()
                    },
                    // Icon kind is immutable inside each native leaf. A pending
                    // loader must be replaced when it becomes a blocking warning.
                    |(key, icon, _)| (*key, *icon),
                    move |status, _| {
                        view()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .min_w(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                            .min_h(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                            .accessible(true)
                            .focusable(true)
                            .focus_visible(|style| style.bg(style::color(ColorRole::Hover)))
                            .on_focus(move || inspecting.set(Some(status.get_untracked().0)))
                            .on_blur(move || inspecting.set(None))
                            .child(
                                style::icon(status.get_untracked().1)
                                    .w(px(dimension::COMPOSER_PICKER_ICON))
                                    .h(px(dimension::COMPOSER_PICKER_ICON)),
                            )
                            .optional_label(move || {
                                Some(
                                    copy.with(|i18n| i18n.borrow_mut().render(&status.get().2))
                                        .into(),
                                )
                            })
                            .tooltip(octarium_ui_theme::occlusion::TooltipContent(
                                text(move || {
                                    copy.with(|i18n| i18n.borrow_mut().render(&status.get().2))
                                })
                                .into_element(),
                            ))
                    },
                )),
        )
        // NSH 0.5 tooltips are pointer-only. Keyboard focus exposes the same
        // read-only diagnostic without inventing a command or dismissing custody.
        .child(each(
            move || {
                current
                    .get()
                    .map(|row| {
                        diagnostics(&row)
                            .into_iter()
                            .filter(|(key, _, _)| Some(*key) == inspecting.get())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            },
            |(key, _, _)| *key,
            move |status, _| {
                text(move || copy.with(|i18n| i18n.borrow_mut().render(&status.get().2)))
                    .test_id("session-queue-diagnostic-text")
                    .modern_type(typography::SECONDARY)
                    .w_full()
                    .min_w(px(0.0))
            },
        ))
        .child(
            scroll()
                // Keep the bounded native viewport and scrolling; only its
                // indicator is omitted from the compact draft/queue shelf.
                .scrollbar(false)
                .test_id("session-queue-viewport")
                .flex_none()
                .w_full()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .max_h(move || px(viewport_height(available_height.get())))
                .child(
                    view()
                        .flex_col()
                        .w_full()
                        .min_w(px(0.0))
                        .gap(px(space::XS))
                        .child(each(
                            move || rows.get(),
                            |capture| {
                                let item = &capture.card.item;
                                (
                                    item.lease().service.clone(),
                                    item.lease().session.clone(),
                                    item.lease().generation,
                                    item.sequence(),
                                    capture.target.as_ref().map(|t| t.incarnation),
                                )
                            },
                            move |capture, _| {
                                let initial = capture.get_untracked();
                                view()
                                    .flex_row()
                                    .items_center()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .min_h(px(dimension::CONTROL_HEIGHT))
                                    .gap(px(space::XXS))
                                    .px(px(space::XS))
                                    .rounded(px(style::shape::CONTROL))
                                    .bg(style::color(ColorRole::Inset))
                                    .child(
                                        text(move || capture.get().ordinal.to_string())
                                            .modern_type(typography::SECONDARY)
                                            .text_color(style::color(ColorRole::Quiet))
                                            .w(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                                            .flex_none(),
                                    )
                                    .child(
                                        text(move || capture.get().card.text)
                                            .modern_type(typography::SECONDARY)
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .truncate(),
                                    )
                                    .child(when(
                                        move || capture.get().card.image_count > 0,
                                        move || {
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .flex_none()
                                                .gap(px(space::XXS))
                                                .child(
                                                    style::icon("image")
                                                        .w(px(dimension::COMPOSER_PICKER_ICON))
                                                        .h(px(dimension::COMPOSER_PICKER_ICON)),
                                                )
                                                .child(
                                                    text(move || {
                                                        capture.get().card.image_count.to_string()
                                                    })
                                                    .modern_type(typography::SECONDARY),
                                                )
                                        },
                                    ))
                                    .child(
                                        action(
                                            render.clone(),
                                            initial.clone(),
                                            QueueItemAction::Edit,
                                            MessageId::SessionQueueEdit,
                                            copy,
                                        )
                                        .style_when(
                                            move || !capture.get().card.mutable,
                                            |s| s.hidden(),
                                        ),
                                    )
                                    .child(
                                        action(
                                            render.clone(),
                                            initial.clone(),
                                            QueueItemAction::Delete,
                                            MessageId::SessionQueueDelete,
                                            copy,
                                        )
                                        .style_when(
                                            move || !capture.get().card.mutable,
                                            |s| s.hidden(),
                                        ),
                                    )
                                    .child(
                                        action(
                                            render.clone(),
                                            initial.clone(),
                                            QueueItemAction::Priority,
                                            if initial.steering {
                                                MessageId::SessionQueuePriority
                                            } else {
                                                MessageId::SessionQueueFollowUpPriority
                                            },
                                            copy,
                                        )
                                        .style_when(
                                            move || !capture.get().card.priority,
                                            |s| s.hidden(),
                                        ),
                                    )
                                    .child(
                                        action(
                                            render.clone(),
                                            initial,
                                            QueueItemAction::Resume,
                                            MessageId::SessionQueueResume,
                                            copy,
                                        )
                                        .style_when(
                                            move || !capture.get().card.resume,
                                            |s| s.hidden(),
                                        ),
                                    )
                                    .child(when(
                                        move || !capture.get().card.mutable,
                                        move || {
                                            style::icon("pause")
                                                .w(px(dimension::COMPOSER_PICKER_ICON))
                                                .h(px(dimension::COMPOSER_PICKER_ICON))
                                        },
                                    ))
                            },
                        )),
                ),
        )
        .style_when(
            move || {
                rows.with(Vec::is_empty)
                    && current.get().is_none_or(|row| diagnostics(&row).is_empty())
            },
            |s| s.hidden(),
        )
}
fn action<M: ComposerModel>(
    state: Composer<M>,
    capture: Capture,
    action: QueueItemAction,
    label: MessageId,
    copy: Translations,
) -> nsh_core::element::View {
    let gate = state.clone();
    let enabled = capture.clone();
    view()
        .flex_none()
        .tooltip(octarium_ui_theme::occlusion::TooltipContent(
            text(move || tr(copy, label, &[]))
                .modern_type(typography::SECONDARY)
                .into_element(),
        ))
        .child(
            style::compact_icon_action(match action {
                QueueItemAction::Edit => "pencil",
                QueueItemAction::Delete => "trash",
                QueueItemAction::Priority => "arrow-up",
                QueueItemAction::Resume => "arrow-right",
            })
            .w(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
            .h(px(dimension::CONTROL_HEIGHT))
            .accessibility_label(move || Some(tr(copy, label, &[]).into()))
            .disabled(move || {
                enabled
                    .target
                    .as_ref()
                    .is_none_or(|target| gate.queue_disabled(target, &enabled.card.item, action))
            })
            .on_press(move || {
                if let Some(target) = &capture.target {
                    state.change_queue_item(target.clone(), capture.card.item.clone(), action);
                }
            }),
        )
}
#[cfg(test)]
mod tests;
