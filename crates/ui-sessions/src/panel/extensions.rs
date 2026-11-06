use gpui_kit::{
    InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _,
    component::{StyledExt as _, button::ButtonVariants as _},
};

use super::{
    AnyElement, Context, ExtensionAnswer, ExtensionMethod, IconName, Instant, IntoElement,
    MaterialTokens, SessionPanel, Window, div, notices::SessionNotice, theme,
};
use crate::i18n::message::{MessageId, UiText, UiValue};

impl SessionPanel {
    /// Rebinds the dialog entities to this session's current extension request.
    /// The per-request maps are the model of unsubmitted answers, so changing
    /// request id can never reuse the prior request's text accidentally.
    pub(super) fn sync_extension_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let request = self
            .resource
            .read(cx)
            .conversation()
            .and_then(|conversation| conversation.pending_extension_request.clone());
        let input = self.extension_input.read(cx).value().to_string();
        let editor = self.extension_editor.read(cx).value().to_string();
        let Some(values) = self
            .extension_binding
            .sync(request.as_ref(), &input, &editor)
        else {
            return;
        };
        self.extension_input.update(cx, |input, cx| {
            input.set_value(values.input, window, cx);
            if let Some(request) = &request {
                input.set_placeholder(
                    request.placeholder.clone().unwrap_or_else(|| {
                        self.text(MessageId::SessionExtensionResponsePlaceholder)
                    }),
                    window,
                    cx,
                );
            }
        });
        self.extension_editor.update(cx, |editor, cx| {
            editor.set_value(values.editor, window, cx);
        });
    }

    pub(super) fn answer_extension(
        &mut self,
        request_id: &str,
        answer: ExtensionAnswer,
        cx: &mut Context<Self>,
    ) {
        if !self.extension_binding.answer_eligible(
            request_id,
            self.resource
                .read(cx)
                .conversation()
                .and_then(|conversation| conversation.pending_extension_request.as_ref()),
        ) {
            self.set_notice(
                Some(SessionNotice::warning(UiText::message(
                    MessageId::SessionExtensionStale,
                ))),
                cx,
            );
            return;
        }
        let Some(sink) = self.extension_sink.clone() else {
            self.set_notice(
                Some(SessionNotice::warning(UiText::message(
                    MessageId::SessionExtensionDisconnected,
                ))),
                cx,
            );
            return;
        };
        let accepted = sink(&self.session_id, answer, cx);
        self.extension_binding.answer_result(request_id, accepted);
        if accepted {
            self.set_notice(None, cx);
        } else {
            self.set_notice(
                Some(SessionNotice::error(UiText::message(
                    MessageId::SessionExtensionRefused,
                ))),
                cx,
            );
        }
    }

    /// Fire-and-forget `setWidget` payloads, shown as read-only cards.
    pub(super) fn render_extension_widgets(
        &self,
        tokens: &MaterialTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let widgets: Vec<(String, String)> = self
            .resource
            .read(cx)
            .conversation()?
            .extension_widgets
            .iter()
            .map(|(key, widget)| (key.clone(), widget.lines.join("\n")))
            .collect();
        if widgets.is_empty() {
            return None;
        }
        let mut shelf = div()
            .id("session-extension-widgets")
            .test_support()
            .aria_label(self.text(MessageId::SessionExtensionWidgets))
            .flex_shrink_0()
            .v_flex()
            .gap(theme::spacing::SM)
            .mx(theme::spacing::LG)
            .mb(theme::spacing::SM)
            .p(theme::spacing::MD)
            .rounded(theme::shape::OVERLAY)
            .bg(tokens.surface_container_low)
            .child(
                div()
                    .h_flex()
                    .gap(theme::spacing::XS)
                    .text_color(tokens.tertiary)
                    .text_size(theme::typography::LABEL_MEDIUM.size)
                    .line_height(theme::typography::LABEL_MEDIUM.line_height)
                    .font_semibold()
                    .child(IconName::LayoutDashboard)
                    .child(self.text(MessageId::SessionExtensionWidgets)),
            );
        for (key, content) in &widgets {
            shelf = shelf.child(
                div()
                    .id(format!("session-extension-widget-{key}"))
                    .test_support()
                    .aria_label(content.clone())
                    .v_flex()
                    .gap(theme::spacing::XS)
                    .p(theme::spacing::SM)
                    .rounded(theme::shape::CONTROL)
                    .border_1()
                    .border_color(tokens.outline_variant)
                    .bg(tokens.info_container)
                    .child(
                        div()
                            .text_size(theme::typography::LABEL_MEDIUM.size)
                            .line_height(theme::typography::LABEL_MEDIUM.line_height)
                            .font_semibold()
                            .text_color(tokens.tertiary)
                            .child(key.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme::typography::BODY_SMALL.size)
                            .line_height(theme::typography::BODY_SMALL.line_height)
                            .text_color(tokens.on_surface_variant)
                            .child(content.clone()),
                    ),
            );
        }
        Some(shelf.into_any_element())
    }

    /// Blocking extension dialog for this session.
    ///
    /// The widgets and their unsubmitted text belong to this panel, while the
    /// pending request and its deadline stay in the resource. A reply is only
    /// delivered through the injected [`ExtensionSink`] while the bound request
    /// still matches, so a re-shown dialog cannot answer a superseded request.
    pub(super) fn render_extension_dialog(
        &self,
        tokens: &MaterialTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (request, deadline) = {
            let state = self.resource.read(cx);
            let conversation = state.conversation()?;
            (
                conversation.pending_extension_request.clone(),
                conversation.pending_extension_deadline,
            )
        };
        let request = request?;
        let method = self.text(super::locale::extension_method(&request.method));
        let timeout = deadline
            .map(|deadline| {
                let remaining = deadline.saturating_duration_since(Instant::now());
                self.locale.tr(
                    MessageId::SessionExtensionExpires,
                    &[(
                        "count",
                        UiValue::Unsigned(remaining.as_secs().saturating_add(1)),
                    )],
                )
            })
            .unwrap_or_default();
        let request_label = request
            .title
            .clone()
            .or_else(|| request.message.clone())
            .unwrap_or_else(|| self.text(MessageId::SessionExtensionRequest));
        let request_id = request.id.clone();
        let mut controls = div().h_flex().gap(theme::spacing::SM).flex_wrap();
        match request.method {
            ExtensionMethod::Select => {
                for (index, option) in request.options.iter().cloned().enumerate() {
                    let answer = ExtensionAnswer::Text(option.clone());
                    let reply_id = request_id.clone();
                    controls = controls.child(
                        octarium_component::controls::button(format!("extension-option-{index}"))
                            .outline()
                            .compact()
                            .label(option)
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                panel.answer_extension(&reply_id, answer.clone(), cx);
                                cx.notify();
                            })),
                    );
                }
            }
            ExtensionMethod::Confirm => {
                let confirm_id = request_id.clone();
                let decline_id = request_id.clone();
                controls = controls
                    .child(
                        octarium_component::controls::button("extension-confirm")
                            .primary()
                            .compact()
                            .label(self.text(MessageId::SessionConfirm))
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                panel.answer_extension(
                                    &confirm_id,
                                    ExtensionAnswer::Confirm(true),
                                    cx,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        octarium_component::controls::compact_outline("extension-decline")
                            .label(self.text(MessageId::SessionDecline))
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                panel.answer_extension(
                                    &decline_id,
                                    ExtensionAnswer::Confirm(false),
                                    cx,
                                );
                                cx.notify();
                            })),
                    );
            }
            ExtensionMethod::Input => {
                let input_id = request_id.clone();
                controls = controls
                    .child(
                        octarium_component::input::input(&self.extension_input)
                            .aria_label(self.text(MessageId::SessionExtensionResponse)),
                    )
                    .child(
                        octarium_component::controls::button("extension-input-submit")
                            .primary()
                            .compact()
                            .label(self.text(MessageId::SessionSubmit))
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                let value = panel.extension_input.read(cx).value().to_string();
                                panel.answer_extension(&input_id, ExtensionAnswer::Text(value), cx);
                                cx.notify();
                            })),
                    );
            }
            ExtensionMethod::Editor => {
                let editor_id = request_id.clone();
                controls = controls
                    .child(
                        octarium_component::input::textarea(&self.extension_editor)
                            .h(theme::sizing::TEXTAREA_HEIGHT)
                            .aria_label(self.text(MessageId::SessionExtensionEditorResponse)),
                    )
                    .child(
                        octarium_component::controls::button("extension-editor-submit")
                            .primary()
                            .compact()
                            .label(self.text(MessageId::SessionSubmit))
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                let value = panel.extension_editor.read(cx).value().to_string();
                                panel.answer_extension(
                                    &editor_id,
                                    ExtensionAnswer::Text(value),
                                    cx,
                                );
                                cx.notify();
                            })),
                    );
            }
        }
        let cancel_id = request_id;
        controls = controls.child(
            octarium_component::controls::button("extension-cancel")
                .outline()
                .compact()
                .label(self.text(MessageId::SessionCancel))
                .on_click(cx.listener(move |panel, _, _, cx| {
                    panel.answer_extension(&cancel_id, ExtensionAnswer::Cancel, cx);
                    cx.notify();
                })),
        );

        Some(
            div()
                .id("session-extension-dialog")
                .test_support()
                .aria_label(self.locale.tr(
                    MessageId::SessionExtensionMethodRequest,
                    &[("method", UiValue::Text(method.clone()))],
                ))
                .flex_shrink_0()
                .v_flex()
                .gap(theme::spacing::SM)
                .mx(theme::spacing::LG)
                .mb(theme::spacing::SM)
                .p(theme::spacing::MD)
                .rounded(theme::shape::OVERLAY)
                .border_1()
                .border_color(tokens.outline_variant)
                .bg(tokens.warning_container)
                .text_color(tokens.on_surface)
                .child(
                    div()
                        .h_flex()
                        .gap(theme::spacing::SM)
                        .text_color(tokens.warning)
                        .text_size(theme::typography::TITLE_SMALL.size)
                        .line_height(theme::typography::TITLE_SMALL.line_height)
                        .font_semibold()
                        .child(IconName::TriangleAlert)
                        .child(self.locale.tr(
                            MessageId::SessionExtensionTitle,
                            &[
                                ("method", UiValue::Text(method)),
                                ("title", UiValue::Text(request_label)),
                            ],
                        )),
                )
                .child(
                    div()
                        .text_size(theme::typography::BODY_SMALL.size)
                        .line_height(theme::typography::BODY_SMALL.line_height)
                        .text_color(tokens.on_surface_variant)
                        .child(if timeout.is_empty() {
                            self.text(MessageId::SessionExtensionBelongs)
                        } else {
                            self.locale.tr(
                                MessageId::SessionExtensionBelongsExpires,
                                &[("expiry", UiValue::Text(timeout))],
                            )
                        }),
                )
                .child(controls)
                .into_any_element(),
        )
    }
}
