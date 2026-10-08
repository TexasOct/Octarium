use super::{
    Button, ComposerMode, Context, IconName, MaterialTokens, SessionResource, Textarea, Window,
    div, theme,
};
use super::{DraftSlot, SessionNotice, SessionPanel};
use crate::i18n::message::{MessageId, UiText};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _, TestSupportExt as _};

pub(super) fn composer_spacing() -> gpui_kit::Div {
    div()
        .flex_shrink_0()
        .min_w_0()
        .px(theme::spacing::LG)
        .py(theme::spacing::MD)
}

pub(super) fn composer_input_frame(tokens: &MaterialTokens) -> gpui_kit::Div {
    div()
        .w_full()
        .max_w(theme::sizing::SESSION_CONTENT_MAX_WIDTH)
        .mx_auto()
        .v_flex()
        .min_w_0()
        .overflow_hidden()
        .rounded(theme::shape::SURFACE)
        .border_1()
        .border_color(tokens.outline)
        .bg(tokens.surface_container)
}

impl SessionPanel {
    /// Draft slot the composer edits for this session.
    pub(super) fn draft_slot(resource: &SessionResource) -> DraftSlot {
        if !resource.uses_queue_drafts() {
            DraftSlot::Prompt
        } else {
            match resource.composer_mode() {
                ComposerMode::Steer => DraftSlot::Steer,
                ComposerMode::FollowUp => DraftSlot::FollowUp,
            }
        }
    }

    pub(super) fn draft_value(resource: &SessionResource, slot: DraftSlot) -> String {
        let drafts = resource.drafts();
        match slot {
            DraftSlot::Prompt => drafts.prompt.clone(),
            DraftSlot::Steer => drafts.steer.clone(),
            DraftSlot::FollowUp => drafts.follow_up.clone(),
        }
    }

    /// Flushes only input that changed since the last resource synchronization.
    /// The write deliberately does not notify other observers on every keystroke.
    pub(super) fn store_draft(&mut self, cx: &mut Context<Self>) -> bool {
        let value = self.composer.read(cx).value().to_string();
        if value == self.synchronized_composer_value {
            return false;
        }
        self.synchronized_composer_value = value.clone();
        let slot = self.bound_draft_slot;
        self.resource.update(cx, |resource, _| {
            let drafts = resource.drafts_mut();
            let target = match slot {
                DraftSlot::Prompt => &mut drafts.prompt,
                DraftSlot::Steer => &mut drafts.steer,
                DraftSlot::FollowUp => &mut drafts.follow_up,
            };
            if *target != value {
                *target = value;
            }
        });
        true
    }

    pub(super) fn set_composer_value(
        &mut self,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.synchronized_composer_value = value.clone();
        if self.composer.read(cx).value().as_ref() != value {
            self.composer
                .update(cx, |composer, cx| composer.set_value(value, window, cx));
        }
    }

    /// Save the old slot before binding the textarea to the runtime's new slot.
    /// A pending user edit wins over an asynchronous update to the same slot.
    pub(super) fn load_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changed_by_user = self.store_draft(cx);
        let slot = Self::draft_slot(self.resource.read(cx));
        if slot == self.bound_draft_slot && changed_by_user {
            return;
        }
        self.bound_draft_slot = slot;
        let value = Self::draft_value(self.resource.read(cx), slot);
        self.set_composer_value(value, window, cx);
    }

    pub(super) fn load_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let composer_focus = self.composer.read(cx).presentation().focus_handle().clone();
        if composer_focus.is_focused(window) || self.focus_handle.is_focused(window) {
            self.load_draft(window, cx);
        } else if Self::draft_slot(self.resource.read(cx)) != self.bound_draft_slot {
            // Runtime mode changes must still bind the composer before a later keystroke.
            self.load_draft(window, cx);
        }
    }

    /// Submits the composer prompt through the shell's command path.
    ///
    /// A refused prompt keeps the draft in both the composer and the resource,
    /// and surfaces the refusal instead of silently discarding the text.
    pub(in crate::ui) fn submit_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store_draft(cx);
        let submitted_slot = self.bound_draft_slot;
        let prompt = self.composer.read(cx).value().to_string();
        if prompt.trim().is_empty() {
            return;
        }
        let Some(sink) = self.submit_sink.clone() else {
            self.notice = Some(SessionNotice::warning(UiText::message(
                MessageId::SessionCommandDisconnected,
            )));
            cx.notify();
            return;
        };
        if sink(&self.session_id, prompt.clone(), cx) {
            self.notice = None;
            self.resource.update(cx, |resource, _| {
                let drafts = resource.drafts_mut();
                *match submitted_slot {
                    DraftSlot::Prompt => &mut drafts.prompt,
                    DraftSlot::Steer => &mut drafts.steer,
                    DraftSlot::FollowUp => &mut drafts.follow_up,
                } = String::new();
            });
            self.set_composer_value(String::new(), window, cx);
            self.load_draft(window, cx);
        } else {
            self.resource.update(cx, |resource, _| {
                let drafts = resource.drafts_mut();
                *match submitted_slot {
                    DraftSlot::Prompt => &mut drafts.prompt,
                    DraftSlot::Steer => &mut drafts.steer,
                    DraftSlot::FollowUp => &mut drafts.follow_up,
                } = prompt.clone();
            });
            self.bound_draft_slot = submitted_slot;
            self.preserve_composer_on_next_resource_change = true;
            self.set_composer_value(prompt, window, cx);
            self.notice = Some(SessionNotice::error(UiText::message(
                MessageId::SessionCommandRefused,
            )));
        }
        cx.notify();
    }

    pub(super) fn render_composer(
        &self,
        tokens: &MaterialTokens,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let resource = self.resource.read(cx);
        let mode = if !resource.uses_queue_drafts() {
            self.text(MessageId::SessionModePrompt)
        } else {
            match resource.composer_mode() {
                ComposerMode::Steer => self.text(MessageId::SessionModeSteer),
                ComposerMode::FollowUp => self.text(MessageId::SessionModeFollowUp),
            }
        };
        let conversation = resource.conversation();
        let queue_mode = resource.runtime_state().blocks_archive();
        let active_generation = matches!(
            &conversation.phase,
            super::ConversationPhase::Streaming
                | super::ConversationPhase::Retrying
                | super::ConversationPhase::Compacting
        );
        let send_enabled = !self.composer.read(cx).value().trim().is_empty();
        let steer_selected = resource.composer_mode() == ComposerMode::Steer;
        let follow_up_selected = resource.composer_mode() == ComposerMode::FollowUp;
        let queue_controls = div()
            .id("session-queue-mode")
            .h_flex()
            .gap(theme::spacing::SM)
            .child(
                Button::new("session-queue-steer")
                    .ghost()
                    .small()
                    .icon(IconName::Undo2)
                    .tooltip(self.text(MessageId::SessionSteer))
                    .accessibility_label(self.text(MessageId::SessionSteer))
                    .toggled(steer_selected)
                    .on_click(cx.listener(|panel, _, window, cx| {
                        panel.store_draft(cx);
                        panel.resource.update(cx, |resource, cx| {
                            resource.set_composer_mode(ComposerMode::Steer);
                            cx.notify();
                        });
                        panel.load_draft(window, cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("session-queue-follow-up")
                    .ghost()
                    .small()
                    .icon(IconName::Redo2)
                    .tooltip(self.text(MessageId::SessionFollowUp))
                    .accessibility_label(self.text(MessageId::SessionFollowUp))
                    .toggled(follow_up_selected)
                    .on_click(cx.listener(|panel, _, window, cx| {
                        panel.store_draft(cx);
                        panel.resource.update(cx, |resource, cx| {
                            resource.set_composer_mode(ComposerMode::FollowUp);
                            cx.notify();
                        });
                        panel.load_draft(window, cx);
                        cx.notify();
                    })),
            );
        composer_spacing().child(
            composer_input_frame(tokens)
                .id("session-composer-column")
                .test_support()
                .child(
                    Textarea::new(&self.composer)
                        .h(theme::sizing::TEXTAREA_HEIGHT)
                        .appearance(false)
                        .bordered(false)
                        .aria_label(self.text(MessageId::SessionMessagePi)),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap(theme::spacing::SM)
                        .px(theme::spacing::MD)
                        .pb(theme::spacing::SM)
                        .child(
                            div()
                                .h_flex()
                                .flex_1()
                                .min_w_0()
                                .flex_wrap()
                                .gap(theme::spacing::SM)
                                .child(self.render_model_control(cx))
                                .child(self.render_thinking_control(cx))
                                .child(
                                    div()
                                        .text_size(theme::typography::LABEL_SMALL.size)
                                        .line_height(theme::typography::LABEL_SMALL.line_height)
                                        .text_color(tokens.on_surface_variant)
                                        .child(mode),
                                )
                                .when(queue_mode, |this| this.child(queue_controls)),
                        )
                        .child(
                            div()
                                .h_flex()
                                .flex_shrink_0()
                                .gap(theme::spacing::SM)
                                .when(active_generation, |this| {
                                    this.child(
                                        Button::new("session-stop")
                                            .ghost()
                                            .small()
                                            .icon(IconName::Close)
                                            .tooltip(self.text(MessageId::SessionStop))
                                            .accessibility_label(
                                                self.text(MessageId::SessionStopAccessibility),
                                            )
                                            .on_click(cx.listener(|panel, _, _, cx| {
                                                panel.request_stop(cx)
                                            })),
                                    )
                                })
                                .child(
                                    Button::new("session-end")
                                        .ghost()
                                        .small()
                                        .icon(gpui_kit::component::Icon::new(
                                            gpui_kit::assets::IconName::CircleStop,
                                        ))
                                        .tooltip(self.text(MessageId::SessionEnd))
                                        .accessibility_label(
                                            self.text(MessageId::SessionEndAccessibility),
                                        )
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.request_end(cx);
                                        })),
                                )
                                .when(!active_generation, |actions| {
                                    actions.child(
                                        Button::new("session-composer-send")
                                            .ghost()
                                            .small()
                                            .icon(IconName::ArrowUp)
                                            .tooltip(self.text(MessageId::SessionSend))
                                            .accessibility_label(
                                                self.text(MessageId::SessionSendAccessibility),
                                            )
                                            .disabled(!send_enabled)
                                            .on_click(cx.listener(|panel, _, window, cx| {
                                                panel.submit_draft(window, cx)
                                            })),
                                    )
                                }),
                        ),
                )
                .child(self.render_settings_status(cx)),
        )
    }
}
