//! Retained queue cards dispatch exact targets through the controller sink.
use gpui_kit::{
    InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _,
    assets::IconName,
    component::{Disableable as _, Icon, Sizable as _, StyledExt as _},
    prelude::FluentBuilder as _,
};
use octarium_component::controls::icon_action;

use super::{Context, MaterialTokens, QueueSink, SessionPanel, div, layout, theme};
use crate::{
    controller::{QueueAction, QueueCard, QueueTarget},
    i18n::message::{MessageId, UiText},
};

impl SessionPanel {
    pub(crate) fn finish_queue_action(&mut self, cx: &mut Context<Self>) {
        self.queue_busy = false;
        cx.notify();
    }
    pub(crate) fn prepare_queue_restoration(&mut self, cx: &mut Context<Self>) {
        self.store_draft(cx);
    }

    pub(crate) fn set_queue_sink(&mut self, sink: QueueSink) {
        self.queue_sink = Some(sink);
    }

    pub(crate) fn set_queue_cards(
        &mut self,
        cards: Vec<QueueCard>,
        busy: bool,
        cx: &mut Context<Self>,
    ) {
        if self.queue_cards != cards || self.queue_busy != busy {
            self.queue_cards = cards;
            self.queue_busy = busy;
            cx.notify();
        }
    }

    fn request_queue_action(
        &mut self,
        target: QueueTarget,
        action: QueueAction,
        cx: &mut Context<Self>,
    ) {
        self.store_draft(cx);
        if self
            .queue_sink
            .clone()
            .is_some_and(|sink| sink(&self.session_id, target, action, cx))
        {
            self.queue_busy = true;
            cx.notify();
        } else {
            self.set_notice(
                Some(super::notices::SessionNotice::warning(UiText::message(
                    MessageId::SessionCommandRefused,
                ))),
                cx,
            );
        }
    }

    pub(super) fn render_queue_cards(
        &self,
        tokens: &MaterialTokens,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        let pane_height = self
            .transcript
            .pane_geometry
            .composed
            .get()
            .map(|size| size.height)
            .unwrap_or(gpui_kit::px(520.));
        let queued_compact = self.composer_state.queued_compact.clone();
        let queued_label = self.text(MessageId::SessionPhaseQueued);
        let delete_label = self.text(MessageId::SessionQueueDelete);
        let resource = self.resource.read(cx);
        let snapshot = resource.snapshot();
        let paused = snapshot
            .and_then(|s| s.queue_state)
            .and_then(|state| state.pause);
        let capabilities = snapshot
            .and_then(|s| s.input_capabilities)
            .unwrap_or_default();
        let resume = self.queue_cards.first().map(|card| card.target.clone());
        let resume_disabled = self.queue_busy
            || self.queue_sink.is_none()
            || !capabilities.queue_resume
            || self.queue_cards.first().is_none_or(|card| !card.mutable)
            || !matches!(
                resource.runtime_state(),
                octarium_domain::RuntimeState::Idle
            )
            || resource.transition_prepared()
            || resource.settings().is_none_or(|settings| {
                settings.operation.is_some()
                    || settings.pending
                    || settings.failure.is_some()
                    || settings.confirmed_lease.is_none()
            });
        let priority_label = self.text(if capabilities.queue_steering {
            MessageId::SessionQueuePriority
        } else {
            MessageId::SessionQueueFollowUpPriority
        });
        layout::column()
            .id("session-pending-queue")
            .test_support()
            .flex_shrink_0()
            .v_flex()
            .max_h((pane_height * 0.25).min(gpui_kit::px(160.)))
            .overflow_y_scroll()
            .gap(theme::spacing::SM)
            .when_some(paused, |column, reason| {
                column.child(
                    div()
                        .id("session-queue-paused")
                        .test_support()
                        .h_flex()
                        .flex_wrap()
                        .flex_shrink_0()
                        .items_center()
                        .min_w_0()
                        .gap(theme::spacing::SM)
                        .px(theme::spacing::MD)
                        .py(theme::spacing::XS)
                        .text_size(theme::typography::BODY_SMALL.size)
                        .text_color(tokens.on_surface_variant)
                        .child(div().flex_1().min_w_0().child(self.text(
                            if reason
                                == octarium_domain::session::queue::QueuePauseReason::SettingsChanged
                            {
                                MessageId::SessionQueueSettingsChanged
                            } else {
                                MessageId::SessionQueuePaused
                            },
                        )))
                        .when_some(resume, |row, target| {
                            row.child(
                                octarium_component::controls::action("session-queue-resume")
                                    .outline()
                                    .compact()
                                    .label(self.text(MessageId::SessionQueueResume))
                                    .disabled(resume_disabled)
                                    .on_click(cx.listener(move |panel, _, _, cx| {
                                        panel.request_queue_action(
                                            target.clone(),
                                            QueueAction::Resume,
                                            cx,
                                        );
                                    })),
                            )
                        }),
                )
            })
            .when_some(queued_compact, |column, compact| {
                column.child(
                    div()
                        .id("session-queued-compact")
                        .test_support()
                        .aria_label(compact.display.clone())
                        .h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .w_full()
                        .min_w_0()
                        .gap(theme::spacing::SM)
                        .px(theme::spacing::MD)
                        .py(theme::spacing::XS)
                        .text_size(theme::typography::BODY_SMALL.size)
                        .line_height(theme::typography::BODY_SMALL.line_height)
                        .text_color(tokens.on_surface)
                        .child(div().flex_1().min_w_0().truncate().child(compact.display))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(tokens.on_surface_variant)
                                .child(queued_label),
                        )
                        .child(
                            icon_action(
                                ("session-queued-compact-delete", 0usize),
                                IconName::Trash,
                                delete_label,
                            )
                            .small()
                            .on_click(cx.listener(
                                |panel, _, _, cx| {
                                    panel.composer_state.queued_compact = None;
                                    cx.notify();
                                },
                            )),
                        ),
                )
            })
            .children(self.queue_cards.iter().enumerate().map(|(index, card)| {
                let disabled = self.queue_busy || self.queue_sink.is_none() || !card.mutable;
                let priority = card.target.clone();
                let edit = card.target.clone();
                let delete = card.target.clone();
                div()
                    .id(("session-queued-card", index))
                    .test_support()
                    .h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .w_full()
                    .min_w_0()
                    .gap(theme::spacing::SM)
                    .px(theme::spacing::MD)
                    .py(theme::spacing::SM)
                    .rounded(theme::shape::ROW)
                    .border_1()
                    .border_color(tokens.outline_variant.alpha(0.55))
                    .bg(tokens.surface_container)
                    .hover(|style| {
                        style
                            .bg(tokens.surface_container_high)
                            .border_color(tokens.outline)
                    })
                    .text_size(theme::typography::BODY_SMALL.size)
                    .line_height(theme::typography::BODY_SMALL.line_height)
                    .text_color(tokens.on_surface)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .min_w(gpui_kit::px(20.))
                            .h(gpui_kit::px(24.))
                            .px(theme::spacing::XS)
                            .rounded(theme::shape::BADGE)
                            .bg(tokens.primary_container)
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .text_color(tokens.on_primary_container)
                            .child((index + 1).to_string()),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(card.text.clone()))
                    .when(card.images > 0, |row| {
                        row.child(
                            div()
                                .h_flex()
                                .items_center()
                                .flex_shrink_0()
                                .gap(theme::spacing::XS)
                                .px(theme::spacing::SM)
                                .py(theme::spacing::XS)
                                .rounded(theme::shape::BADGE)
                                .bg(tokens.surface_container_high)
                                .text_size(theme::typography::LABEL_SMALL.size)
                                .text_color(tokens.on_surface_variant)
                                .child(Icon::new(IconName::Paperclip).size(gpui_kit::px(12.)))
                                .child(card.images.to_string()),
                        )
                    })
                    .child(
                        div()
                            .h_flex()
                            .flex_shrink_0()
                            .gap(theme::spacing::XS)
                            .pl(theme::spacing::SM)
                            .border_l_1()
                            .border_color(tokens.outline_variant.alpha(0.55))
                            .text_color(tokens.on_surface_variant)
                            .child(
                                icon_action(
                                    ("session-queued-priority", index),
                                    IconName::ArrowUp,
                                    priority_label.clone(),
                                )
                                .small()
                                .disabled(disabled)
                                .on_click(cx.listener(
                                    move |panel, _, _, cx| {
                                        panel.request_queue_action(
                                            priority.clone(),
                                            QueueAction::Priority,
                                            cx,
                                        )
                                    },
                                )),
                            )
                            .child(
                                icon_action(
                                    ("session-queued-edit", index),
                                    IconName::Pencil,
                                    self.text(MessageId::SessionQueueEdit),
                                )
                                .small()
                                .disabled(disabled)
                                .on_click(cx.listener(
                                    move |panel, _, _, cx| {
                                        panel.request_queue_action(
                                            edit.clone(),
                                            QueueAction::Edit,
                                            cx,
                                        )
                                    },
                                )),
                            )
                            .child(
                                icon_action(
                                    ("session-queued-delete", index),
                                    IconName::Trash,
                                    self.text(MessageId::SessionQueueDelete),
                                )
                                .small()
                                .disabled(disabled)
                                .on_click(cx.listener(
                                    move |panel, _, _, cx| {
                                        panel.request_queue_action(
                                            delete.clone(),
                                            QueueAction::Delete,
                                            cx,
                                        )
                                    },
                                )),
                            ),
                    )
            }))
    }
}
