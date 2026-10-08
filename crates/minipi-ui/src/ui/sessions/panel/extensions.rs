use super::{
    AnyElement, Button, Context, ExtensionMethod, IconName, Input, Instant, IntoElement,
    MaterialTokens, Textarea, Value, Window, div, json, theme,
};
use super::{SessionNotice, SessionPanel};
use crate::i18n::message::{MessageId, UiText, UiValue};

use gpui_kit::component::StyledExt as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{
    InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _,
};

impl SessionPanel {
    /// Rebinds the dialog entities to this session's current extension request.
    /// The per-request maps are the model of unsubmitted answers, so changing
    /// request id can never reuse the prior request's text accidentally.
    pub(super) fn sync_extension_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let request = self
            .resource
            .read(cx)
            .conversation()
            .pending_extension_request
            .clone();
        let request_id = request.as_ref().map(|request| request.id.clone());
        if request_id == self.bound_extension_request {
            return;
        }
        if request_id.is_none() {
            // The dialog was answered or expired. Drop the archived answer for
            // the finished request rather than resurrecting it under an id that
            // never returns, and clear both widgets so the next request starts
            // from its own prefill.
            if let Some(previous) = self.bound_extension_request.take() {
                self.extension_input_drafts.remove(&previous);
                self.extension_editor_drafts.remove(&previous);
            }
            self.extension_input.update(cx, |input, cx| {
                input.set_value(String::new(), window, cx);
            });
            self.extension_editor.update(cx, |editor, cx| {
                editor.set_value(String::new(), window, cx);
            });
            return;
        }
        if let Some(previous) = self.bound_extension_request.take() {
            let input = self.extension_input.read(cx).value().to_string();
            let editor = self.extension_editor.read(cx).value().to_string();
            self.extension_input_drafts.insert(previous.clone(), input);
            self.extension_editor_drafts.insert(previous, editor);
        }
        self.bound_extension_request = request_id.clone();
        let value = request_id
            .as_ref()
            .and_then(|id| {
                self.extension_input_drafts
                    .get(id)
                    .or_else(|| self.extension_editor_drafts.get(id))
                    .cloned()
            })
            .or_else(|| request.as_ref().and_then(|request| request.prefill.clone()))
            .unwrap_or_default();
        self.extension_input.update(cx, |input, cx| {
            input.set_value(value.clone(), window, cx);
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
            editor.set_value(value, window, cx);
        });
    }

    pub(super) fn answer_extension(
        &mut self,
        request_id: &str,
        value: Value,
        cx: &mut Context<Self>,
    ) {
        if self.bound_extension_request.as_deref() != Some(request_id)
            || self
                .resource
                .read(cx)
                .conversation()
                .pending_extension_request
                .as_ref()
                .is_none_or(|request| request.id != request_id)
        {
            self.notice = Some(SessionNotice::warning(UiText::message(
                MessageId::SessionExtensionStale,
            )));
            cx.notify();
            return;
        }
        let Some(sink) = self.extension_sink.clone() else {
            self.notice = Some(SessionNotice::warning(UiText::message(
                MessageId::SessionExtensionDisconnected,
            )));
            cx.notify();
            return;
        };
        if sink(&self.session_id, value, cx) {
            self.extension_input_drafts.remove(request_id);
            self.extension_editor_drafts.remove(request_id);
            self.notice = None;
        } else {
            self.notice = Some(SessionNotice::error(UiText::message(
                MessageId::SessionExtensionRefused,
            )));
        }
        cx.notify();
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
            .conversation()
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
            let conversation = state.conversation();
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
                    let payload = json!({ "value": option.clone() });
                    let reply_id = request_id.clone();
                    controls = controls.child(
                        Button::new(format!("extension-option-{index}"))
                            .outline()
                            .compact()
                            .label(option)
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                panel.answer_extension(&reply_id, payload.clone(), cx);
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
                        Button::new("extension-confirm")
                            .primary()
                            .compact()
                            .label(self.text(MessageId::SessionConfirm))
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                panel.answer_extension(
                                    &confirm_id,
                                    json!({ "confirmed": true }),
                                    cx,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        crate::ui::components::controls::compact_outline("extension-decline")
                            .label(self.text(MessageId::SessionDecline))
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                panel.answer_extension(
                                    &decline_id,
                                    json!({ "confirmed": false }),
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
                        Input::new(&self.extension_input)
                            .aria_label(self.text(MessageId::SessionExtensionResponse)),
                    )
                    .child(
                        Button::new("extension-input-submit")
                            .primary()
                            .compact()
                            .label(self.text(MessageId::SessionSubmit))
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                let value = panel.extension_input.read(cx).value().to_string();
                                panel.answer_extension(&input_id, json!({ "value": value }), cx);
                                cx.notify();
                            })),
                    );
            }
            ExtensionMethod::Editor => {
                let editor_id = request_id.clone();
                controls = controls
                    .child(
                        Textarea::new(&self.extension_editor)
                            .h(theme::sizing::TEXTAREA_HEIGHT)
                            .aria_label(self.text(MessageId::SessionExtensionEditorResponse)),
                    )
                    .child(
                        Button::new("extension-editor-submit")
                            .primary()
                            .compact()
                            .label(self.text(MessageId::SessionSubmit))
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                let value = panel.extension_editor.read(cx).value().to_string();
                                panel.answer_extension(&editor_id, json!({ "value": value }), cx);
                                cx.notify();
                            })),
                    );
            }
        }
        let cancel_id = request_id;
        controls = controls.child(
            Button::new("extension-cancel")
                .outline()
                .compact()
                .label(self.text(MessageId::SessionCancel))
                .on_click(cx.listener(move |panel, _, _, cx| {
                    panel.answer_extension(&cancel_id, json!({ "cancelled": true }), cx);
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
