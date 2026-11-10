//! Composer frame and toolbar composition for the session panel.
use gpui_kit::{
    InteractiveElement as _, IntoElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window,
    component::{Disableable as _, StyledExt as _},
    div,
    prelude::FluentBuilder as _,
};

use super::{
    super::{Context, IconName, MaterialTokens, SessionPanel, theme},
    COMPOSER_ACTION_ICON_SIZE, composer_spacing,
};
use crate::i18n::message::MessageId;

impl SessionPanel {
    pub(in crate::panel) fn render_composer(
        &self,
        tokens: &MaterialTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let resource = self.resource.read(cx);
        // Transcript presentation can stream a background notification while
        // the parent is idle. Only runtime ownership authorizes Stop.
        let active_generation = !resource.is_read_only_history()
            && resource.runtime_state().blocks_archive()
            && !matches!(
                resource.runtime_state(),
                crate::domain::RuntimeState::Starting
            );
        let delivery = resource.delivery();
        let queued_delivery = delivery.slot != crate::domain::session::DraftMode::Prompt;
        let attachments_loading = self.attachments_loading();
        let has_draft = attachments_loading
            || !self
                .composer_state
                .composer
                .read(cx)
                .value()
                .trim()
                .is_empty()
            || !resource
                .draft_images(self.composer_state.draft_binding.slot().image_mode())
                .is_empty();
        let text = self.composer_state.composer.read(cx).value();
        let images = resource.draft_images(self.composer_state.draft_binding.slot().image_mode());
        let native_available = self.native_send_available(text.as_ref(), images, cx);
        let input_error = resource.validate_input(text.as_ref(), images).err();
        let drafts_ready = resource.drafts_ready();
        let send_enabled = drafts_ready
            && self.pending_settings.is_none()
            && has_draft
            && !attachments_loading
            && native_available.unwrap_or(delivery.sendable)
            && input_error.is_none();
        let images_available = resource.images_available();
        let stop_enabled = !matches!(
            resource.runtime_state(),
            crate::domain::RuntimeState::Stopping
        );
        let controls = resource
            .settings()
            .map(|settings| settings.controls.clone())
            .unwrap_or_default();
        use super::super::settings::toolbar::Control;
        let mut children = Vec::new();
        if controls.agent.is_some() {
            children.push((
                Some(Control::Agent),
                div()
                    .flex_shrink_1()
                    .min_w(gpui_kit::rems(3.))
                    .max_w(gpui_kit::rems(18.))
                    .child(self.render_agent_control(window, cx))
                    .into_any_element(),
            ));
        }
        if controls.connect.is_some() {
            children.push((Some(Control::Connect), self.render_settings_connection(cx)));
        }
        if controls.model.is_some() {
            children.push((
                Some(Control::Model),
                div()
                    .flex_shrink_1()
                    .min_w(gpui_kit::rems(3.))
                    .max_w(gpui_kit::rems(11.25))
                    .child(self.render_model_control(window, cx))
                    .into_any_element(),
            ));
        }
        if controls.model.is_some() && controls.thinking.is_some() {
            children.push((
                None,
                div()
                    .id("session-thinking-divider")
                    .test_support()
                    .flex_shrink_0()
                    .w(gpui_kit::px(1.))
                    .h(theme::typography::INTERFACE_PRIMARY.line_height)
                    .bg(tokens.outline_variant)
                    .into_any_element(),
            ));
        }
        if controls.thinking.is_some() {
            children.push((
                Some(Control::Thinking),
                div()
                    .flex_shrink_1()
                    .min_w(gpui_kit::rems(3.))
                    .max_w(gpui_kit::rems(12.))
                    .child(self.render_thinking_control(window, cx))
                    .into_any_element(),
            ));
        }
        if controls.options.is_some() {
            children.push((
                Some(Control::Options),
                div()
                    .flex_shrink_1()
                    .min_w(gpui_kit::rems(3.))
                    .max_w(gpui_kit::rems(12.))
                    .child(self.render_options_control(window, cx))
                    .into_any_element(),
            ));
        }
        if controls.retry.is_some() && controls.connect.is_none() {
            children.push((Some(Control::Retry), self.render_settings_failure(cx)));
        }
        let settings = self.settings_toolbar.render(children, window);
        render_composer(
            ComposerRender {
                editor: &self.composer_state.composer,
                events: cx.weak_entity(),
                locale: &self.locale,
                active_generation,
                queued_delivery: queued_delivery && native_available.is_none(),
                application_command: native_available.is_some(),
                stop_enabled,
                has_draft,
                send_enabled,
                drafts_ready,
                images_available,
                input_error,
                queue_busy: self.queue_busy,
                completion: self
                    .render_completion(tokens, window, cx)
                    .into_any_element(),
                queue: self.render_queue_cards(tokens, cx).into_any_element(),
                attachments: self
                    .render_attachments(tokens, cx)
                    .map(|view| view.into_any_element()),
                settings,
                context: self.render_context_control(cx),
            },
            tokens,
            window,
            cx,
        )
    }
}

/// Borrowed editor input and already-composed auxiliary controls. Event listeners
/// target the retained panel; submission keeps its single semantic owner.
struct ComposerRender<'a> {
    events: gpui_kit::WeakEntity<SessionPanel>,
    editor: &'a gpui_kit::Entity<gpui_kit::component::input::TextareaState>,
    locale: &'a super::super::locale::SessionLocale,
    active_generation: bool,
    queued_delivery: bool,
    application_command: bool,
    stop_enabled: bool,
    has_draft: bool,
    send_enabled: bool,
    drafts_ready: bool,
    images_available: bool,
    input_error: Option<octarium_domain::session::prompt::PromptInputError>,
    queue_busy: bool,
    completion: gpui_kit::AnyElement,
    queue: gpui_kit::AnyElement,
    attachments: Option<gpui_kit::AnyElement>,
    settings: gpui_kit::AnyElement,
    context: gpui_kit::AnyElement,
}

fn render_composer(
    input: ComposerRender<'_>,
    tokens: &MaterialTokens,
    window: &Window,
    cx: &mut Context<SessionPanel>,
) -> gpui_kit::Div {
    let ComposerRender {
        events,
        editor,
        locale,
        active_generation,
        queued_delivery,
        application_command,
        stop_enabled,
        has_draft,
        send_enabled,
        drafts_ready,
        images_available,
        input_error,
        queue_busy,
        completion,
        queue,
        attachments,
        settings,
        context,
    } = input;
    let focus = tokens.focus;
    composer_spacing()
        .v_flex()
        .gap(theme::spacing::XS)
        .capture_key_down(
            cx.listener(|panel, event: &gpui_kit::KeyDownEvent, window, cx| {
                panel.completion_key(event, window, cx)
            }),
        )
        .capture_action(
            cx.listener(|panel, _: &gpui_kit::base::input::MoveUp, window, cx| {
                panel.completion_action("up", window, cx)
            }),
        )
        .capture_action(
            cx.listener(|panel, _: &gpui_kit::base::input::MoveDown, window, cx| {
                panel.completion_action("down", window, cx)
            }),
        )
        .capture_action(cx.listener(
            |panel, _: &gpui_kit::base::input::IndentInline, window, cx| {
                panel.completion_action("tab", window, cx)
            },
        ))
        .capture_action(
            cx.listener(|panel, _: &gpui_kit::base::input::Escape, window, cx| {
                panel.completion_action("escape", window, cx)
            }),
        )
        .capture_action(
            cx.listener(|panel, action: &gpui_kit::base::input::Enter, window, cx| {
                if !action.shift {
                    panel.completion_action("enter", window, cx);
                }
            }),
        )
        .child(completion)
        .child(queue)
        .when_some(input_error, |column, error| {
            let message = locale.text(crate::input_policy::input_error_message(error));
            column.child(
                div()
                    .id("session-input-validation")
                    .role(gpui_kit::Role::Status)
                    .aria_label(message.clone())
                    .test_support()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::XS)
                    .text_size(theme::typography::BODY_SMALL.size)
                    .text_color(tokens.error)
                    .child(message),
            )
        })
        .child(
            octarium_ui_composer::composer::InputArea::new(tokens)
                .toolbar_id("session-composer-toolbar")
                .attachments_opt(attachments)
                .leading(
                    octarium_ui_composer::composer::toolbar_action(
                        "session-attach-images",
                        gpui_kit::component::Icon::new(gpui_kit::assets::IconName::Paperclip)
                            .size(theme::typography::INTERFACE_ICON),
                        locale.text(MessageId::SessionAttachImages),
                    )
                    .disabled(!images_available)
                    .on_click(cx.listener(|panel, _, window, cx| {
                        panel.composer_event(ComposerEvent::Attach, window, cx)
                    })),
                )
                .leading(settings)
                .trailing(
                    div()
                        .id("session-composer-actions")
                        .test_support()
                        .h_flex()
                        .items_center()
                        .flex_shrink_0()
                        .gap(theme::spacing::XS)
                        .child(context)
                        .when(active_generation, |this| {
                            this.child(
                                octarium_ui_composer::composer::round_action(
                                    "session-stop",
                                    locale.text(MessageId::SessionStopAccessibility),
                                    locale.text(MessageId::SessionStop),
                                    octarium_ui_composer::composer::ActionTone::DangerOutline,
                                )
                                .disabled(!stop_enabled)
                                .child(
                                    div()
                                        .id("session-stop-icon")
                                        .test_support()
                                        .flex_none()
                                        .size(COMPOSER_ACTION_ICON_SIZE)
                                        .child(
                                            gpui_kit::component::Icon::new(
                                                gpui_kit::assets::IconName::Square,
                                            )
                                            .size(COMPOSER_ACTION_ICON_SIZE),
                                        ),
                                )
                                .on_click(cx.listener(
                                    |panel, _, window, cx| {
                                        panel.composer_event(ComposerEvent::Stop, window, cx)
                                    },
                                )),
                            )
                        })
                        .when(has_draft || !active_generation, |actions| {
                            actions.child(
                                octarium_ui_composer::composer::round_action(
                                    "session-composer-send",
                                    locale.text(if let Some(error) = input_error {
                                        crate::input_policy::input_error_message(error)
                                    } else if queued_delivery {
                                        MessageId::SessionQueueAdd
                                    } else {
                                        MessageId::SessionSendAccessibility
                                    }),
                                    locale.text(if let Some(error) = input_error {
                                        crate::input_policy::input_error_message(error)
                                    } else if queued_delivery {
                                        MessageId::SessionQueueAddHint
                                    } else if active_generation && !application_command {
                                        MessageId::SessionWaitForTurnHint
                                    } else {
                                        MessageId::SessionSendHint
                                    }),
                                    octarium_ui_composer::composer::ActionTone::Primary,
                                )
                                .disabled(!send_enabled || queue_busy)
                                .child(
                                    div()
                                        .id("session-composer-send-icon")
                                        .test_support()
                                        .flex_none()
                                        .size(COMPOSER_ACTION_ICON_SIZE)
                                        .child(
                                            gpui_kit::component::Icon::new(IconName::ArrowUp)
                                                .size(COMPOSER_ACTION_ICON_SIZE),
                                        ),
                                )
                                .on_click(cx.listener(
                                    |panel, _, window, cx| {
                                        panel.composer_event(ComposerEvent::Submit, window, cx)
                                    },
                                )),
                            )
                        }),
                )
                .build(
                    div()
                        .id("session-composer-input")
                        .test_support()
                        .capture_any_mouse_down(|_, window, cx| {
                            octarium_component::selector::dismiss_before_input(window, cx);
                        })
                        .on_mouse_down(
                            gpui_kit::MouseButton::Left,
                            cx.listener(|panel, _, window, cx| {
                                panel
                                    .composer_state
                                    .composer
                                    .read(cx)
                                    .presentation()
                                    .focus_handle()
                                    .focus(window, cx);
                            }),
                        )
                        .w_full()
                        .min_w_0()
                        .child(
                            octarium_ui_composer::composer::textarea(editor, cx)
                                .readonly(!drafts_ready)
                                .on_paste({
                                    let weak = events;
                                    move |item, _, cx| {
                                        weak.update(cx, |panel, cx| panel.paste_images(item, cx))
                                            .unwrap_or(false)
                                    }
                                })
                                .aria_label(locale.text(MessageId::SessionMessagePi)),
                        ),
                )
                .id("session-composer-column")
                .test_support()
                .on_drop::<gpui_kit::ExternalPaths>(
                    cx.listener(|panel, paths, _, cx| panel.drop_images(paths, cx)),
                )
                .drag_over::<gpui_kit::ExternalPaths>(move |style, _, _, _| {
                    style.border_color(focus)
                })
                .when(
                    editor
                        .read(cx)
                        .presentation()
                        .focus_handle()
                        .is_focused(window),
                    |frame| frame.border_color(tokens.focus),
                ),
        )
}

/// User intents from the composer surface. Admission and draft mutation remain
/// with the retained panel rather than the borrowed render input.
enum ComposerEvent {
    Submit,
    Stop,
    Attach,
}

impl SessionPanel {
    fn composer_event(
        &mut self,
        event: ComposerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ComposerEvent::Submit => self.submit_draft(window, cx),
            ComposerEvent::Stop => self.request_stop(cx),
            ComposerEvent::Attach => self.select_images(cx),
        }
    }
}
