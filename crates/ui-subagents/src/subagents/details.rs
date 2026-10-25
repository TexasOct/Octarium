use super::*;
impl SubagentsSurface {
    pub(super) fn inspector(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let tokens = theme::MaterialTokens::current(cx);
        let copy = self.text(MessageId::SubagentsCopy);
        let source = self.source(DetailTab::Task);
        let copy_source = source.clone();
        let refresh = self.text(MessageId::SubagentsRefresh);
        let close = self.text(MessageId::SubagentsClose);
        let open_agent = self.text(MessageId::SubagentsOpenAgent);
        let can_open = self.agent.is_none()
            && self.open_agent.is_some()
            && self
                .selected
                .as_ref()
                .is_some_and(|row| self.row_identity(row).is_some());
        let controls = div()
            .h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(theme::spacing::XS)
            .flex_wrap()
            .min_w_0()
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
                    minipi_component::controls::button("sa-open-agent")
                        .icon(IconName::ExternalLink)
                        .label(open_agent.clone())
                        .accessibility_label(open_agent)
                        .compact()
                        .on_click(cx.listener(|surface, _, window, cx| {
                            if let (Some(sink), Some(row)) =
                                (&surface.open_agent, &surface.selected)
                                && let Some(identity) = surface.row_identity(row)
                            {
                                sink(&surface.id, &identity, row.label.clone(), window, cx);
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
        let error = self.failure.clone().or_else(|| {
            self.reply
                .as_ref()
                .and_then(|r| r.reply.error.as_ref().map(|e| e.message.clone()))
        });
        let loading = self.loading;
        let truncated = self
            .reply
            .as_ref()
            .is_some_and(|r| model::truncated(r, DetailTab::Task));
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
        let mut body = div().v_flex().gap(theme::spacing::XS).min_w_0().child(
            div()
                .h_flex()
                .flex_wrap()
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
        );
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
            body = body.child(
                div()
                    .id("sa-detail-source")
                    .test_support()
                    .min_w_0()
                    .child(SelectableText::new("sa-selectable-source", source)),
            );
        } else {
            body = body.child(self.text(MessageId::SubagentsAbsent));
        }
        div()
            .id("sa-inspector")
            .test_support()
            .v_flex()
            .min_w_0()
            .min_h_0()
            .when(self.agent.is_none() && !self.browser_group, |body| {
                body.max_h(gpui_kit::relative(0.6))
            })
            .when(self.browser_group, |body| {
                body.max_h(gpui_kit::rems(20.)).flex_shrink_0()
            })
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
}
