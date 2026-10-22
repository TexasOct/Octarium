use super::*;
use gpui_kit::component::Selectable as _;
use minipi_domain::session::subagents::InspectionMessageKind;
impl SubagentsSurface {
    pub(super) fn inspector(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let tokens = theme::MaterialTokens::current(cx);
        let legacy = self
            .selected
            .as_ref()
            .is_some_and(|row| row.observation.is_none());
        let effective_tab = if legacy { self.tab } else { DetailTab::Task };
        let mut tabs = div().h_flex().items_center().gap(theme::spacing::XS);
        for (tab, label) in [
            (DetailTab::Task, MessageId::SubagentsTask),
            (DetailTab::Transcript, MessageId::SubagentsTranscript),
            (DetailTab::Output, MessageId::SubagentsOutput),
            (DetailTab::Raw, MessageId::SubagentsRaw),
        ]
        .into_iter()
        .filter(|_| legacy)
        {
            let text = self.text(label);
            tabs = tabs.child(
                Button::new(label.key())
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .foreground(if self.tab == tab {
                                tokens.primary
                            } else {
                                tokens.on_surface_variant
                            })
                            .color(if self.tab == tab {
                                tokens.primary.alpha(0.08)
                            } else {
                                tokens.on_surface.alpha(0.)
                            })
                            .hover(if self.tab == tab {
                                tokens.primary.alpha(0.08)
                            } else {
                                tokens.on_surface.alpha(0.04)
                            })
                            .active(if self.tab == tab {
                                tokens.primary.alpha(0.08)
                            } else {
                                tokens.on_surface.alpha(0.04)
                            }),
                    )
                    .compact()
                    .tab_stop(true)
                    .h(px(28.))
                    .accessibility_label(text.clone())
                    .child(
                        div()
                            .text_size(theme::typography::LABEL_MEDIUM.size)
                            .child(text),
                    )
                    .selected(self.tab == tab)
                    .when(self.tab == tab, |button| {
                        button
                            .bg(tokens.primary.alpha(0.08))
                            .text_color(tokens.primary)
                    })
                    .on_click(cx.listener(move |surface, _, _, cx| {
                        surface.tab = tab;
                        cx.notify();
                    })),
            );
        }
        let copy = self.text(MessageId::SubagentsCopy);
        let source = self.source(effective_tab);
        let copy_source = source.clone();
        let refresh = self.text(MessageId::SubagentsRefresh);
        let close = self.text(MessageId::SubagentsClose);
        let open_agent = self.text(MessageId::SubagentsOpenAgent);
        let can_open = self.agent.is_none()
            && self.open_agent.is_some()
            && self.selected.as_ref().is_some_and(|row| {
                row.kind == minipi_domain::session::subagents::SubagentNodeKind::Step
                    && row.observation.is_some()
            });
        let controls = div()
            .h_flex()
            .items_center()
            .gap(theme::spacing::XS)
            .child(
                icon_action(
                    "sa-refresh",
                    Icon::new(IconName::RefreshCw).size(px(14.)),
                    refresh,
                )
                .size(px(24.))
                .on_click(cx.listener(|surface, _, _, cx| {
                    if let Some(row) = surface.selected.clone() {
                        surface.inspect(row, cx);
                    }
                })),
            )
            .child(
                icon_action("sa-copy", Icon::new(IconName::Copy).size(px(14.)), copy)
                    .size(px(24.))
                    .disabled(source.is_none())
                    .on_click(move |_, _, cx| {
                        if let Some(source) = &copy_source {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                source.clone(),
                            ));
                        }
                    }),
            )
            .when(can_open, |controls| {
                controls.child(
                    icon_action(
                        "sa-open-agent",
                        Icon::new(IconName::ExternalLink).size(px(14.)),
                        open_agent,
                    )
                    .size(px(24.))
                    .on_click(cx.listener(|surface, _, window, cx| {
                        if let (Some(sink), Some(row)) = (&surface.open_agent, &surface.selected)
                            && let Some(target) = &row.observation
                        {
                            sink(&surface.id, &target.identity, row.label.clone(), window, cx);
                        }
                    })),
                )
            })
            .when(self.agent.is_none(), |controls| {
                controls.child(
                    icon_action(
                        "sa-inspector-close",
                        Icon::new(IconName::Close).size(px(14.)),
                        close,
                    )
                    .size(px(24.))
                    .on_click(cx.listener(|surface, _, _, cx| surface.close_inspection(cx))),
                )
            });
        let error = self
            .failure
            .clone()
            .or_else(|| {
                self.reply
                    .as_ref()
                    .and_then(|r| r.reply.error.as_ref().map(|e| e.message.clone()))
            })
            .or_else(|| {
                self.observed_reply
                    .as_ref()
                    .and_then(|reply| match effective_tab {
                        DetailTab::Task => None,
                        DetailTab::Transcript => {
                            reply.reply.field_errors.as_ref()?.transcript.clone()
                        }
                        DetailTab::Output => reply.reply.field_errors.as_ref()?.output.clone(),
                        DetailTab::Raw => None,
                    })
            });
        let loading = self.loading;
        let truncated = self
            .reply
            .as_ref()
            .is_some_and(|r| model::truncated(r, effective_tab));
        let stale = self.stale
            || (self
                .selected
                .as_ref()
                .is_some_and(|row| row.observation.is_some())
                && !self.observation_connected)
            || self
                .selected
                .as_ref()
                .and_then(|row| row.host.as_ref())
                .is_some_and(|host| host.stale == Some(true));
        let title = self
            .selected
            .as_ref()
            .map(|row| row.label.clone())
            .unwrap_or_default();
        let mut body = div()
            .v_flex()
            .gap(theme::spacing::XS)
            .min_w_0()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap(theme::spacing::SM)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_ellipsis()
                            .text_size(theme::typography::LABEL_MEDIUM.size)
                            .child(title),
                    )
                    .child(controls),
            )
            .child(tabs);
        for (shown, message) in [
            (stale, MessageId::SubagentsStale),
            (truncated, MessageId::SubagentsTruncated),
        ] {
            if shown {
                body = body.child(
                    div()
                        .text_size(px(11.))
                        .text_color(tokens.on_surface_variant)
                        .child(self.text(message)),
                );
            }
        }
        if let Some(error) = error {
            body = body.child(
                div()
                    .text_size(theme::typography::BODY_SMALL.size)
                    .text_color(tokens.error)
                    .child(self.i18n.tr(
                        MessageId::SubagentsUnavailable,
                        &[("reason", UiValue::Text(error))],
                    )),
            );
        }
        if loading {
            body = body.child(self.text(MessageId::SubagentsLoading));
        } else if let Some(source) = source {
            if effective_tab == DetailTab::Transcript
                && self.selected.as_ref().is_some_and(|row| row.host.is_none())
                && self
                    .observed_reply
                    .as_ref()
                    .is_none_or(|reply| reply.reply.transcript.is_none())
            {
                body = body.child(self.render_transcript(cx));
            } else {
                body = body.child(
                    div()
                        .id("sa-detail-source")
                        .test_support()
                        .min_w_0()
                        .when(effective_tab == DetailTab::Raw, |body| {
                            body.bg(tokens.surface_container_low)
                                .p(theme::spacing::SM)
                                .rounded(theme::shape::SURFACE)
                                .font_family("Menlo")
                                .text_size(theme::typography::LABEL_SMALL.size)
                        })
                        .child(SelectableText::new("sa-selectable-source", source)),
                );
            }
        } else {
            body = body.child(self.text(MessageId::SubagentsAbsent));
        }
        div()
            .id("sa-inspector")
            .test_support()
            .v_flex()
            .min_w_0()
            .min_h_0()
            .when(self.agent.is_none(), |body| body.max_h(px(420.)))
            .when(self.agent.is_some(), |body| body.flex_1())
            .overflow_y_scroll()
            .track_scroll(&self.detail_scroll)
            .border_t_1()
            .border_color(tokens.outline_variant)
            .bg(tokens.surface)
            .rounded_b(theme::shape::PANEL)
            .p(theme::spacing::MD)
            .child(body)
            .into_any_element()
    }
    fn render_transcript(&mut self, cx: &App) -> gpui_kit::AnyElement {
        let messages = self
            .reply
            .as_ref()
            .map(|reply| reply.reply.messages.clone())
            .unwrap_or_default();
        let tokens = theme::MaterialTokens::current(cx);
        let mut transcript = div().v_flex().gap(theme::spacing::SM).min_w_0();
        for (index, message) in messages.into_iter().enumerate() {
            let kind = self.text(match message.kind {
                InspectionMessageKind::Text => MessageId::SubagentsMessage,
                InspectionMessageKind::ToolCall => MessageId::SubagentsToolCall,
                InspectionMessageKind::ToolResult => MessageId::SubagentsToolResult,
            });
            let mut caption = div()
                .h_flex()
                .gap(theme::spacing::XS)
                .text_size(px(11.))
                .text_color(tokens.on_surface_variant)
                .child(message.role)
                .child(
                    div()
                        .id(("sa-message-kind", index))
                        .test_support()
                        .aria_label(kind.clone())
                        .child(kind),
                );
            if let Some(name) = message.name {
                caption = caption.child(name);
            }
            if message.is_error == Some(true) {
                caption = caption.child(self.text(MessageId::SubagentsToolError));
            }
            transcript = transcript.child(
                div().v_flex().min_w_0().child(caption).child(
                    div()
                        .min_w_0()
                        .when(message.kind != InspectionMessageKind::Text, |body| {
                            body.font_family("Menlo")
                        })
                        .child(SelectableText::new(
                            ("sa-transcript-source", index),
                            message.text,
                        )),
                ),
            );
        }
        transcript.into_any_element()
    }
}
