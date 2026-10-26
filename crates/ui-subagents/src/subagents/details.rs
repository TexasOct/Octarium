use gpui_kit::component::Sizable as _;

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
                    Icon::new(IconName::RefreshCw).size(gpui_kit::rems(0.875)),
                    refresh,
                )
                .size(theme::typography::INTERFACE_CONTROL_HEIGHT)
                .loading(self.loading)
                .on_click(cx.listener(|surface, _, _, cx| {
                    if !surface.loading
                        && let Some(row) = surface.selected.clone()
                    {
                        surface.inspect(row, cx);
                    }
                })),
            )
            .child(
                icon_action(
                    "sa-copy",
                    Icon::new(IconName::Copy).size(gpui_kit::rems(0.875)),
                    copy,
                )
                .size(theme::typography::INTERFACE_CONTROL_HEIGHT)
                .disabled(source.is_none())
                .on_click(move |_, _, cx| {
                    if let Some(source) = &copy_source {
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(source.clone()));
                    }
                }),
            )
            .when(self.agent.is_none(), |controls| {
                controls.child(
                    icon_action(
                        "sa-inspector-close",
                        Icon::new(IconName::Close).size(gpui_kit::rems(0.875)),
                        close,
                    )
                    .size(theme::typography::INTERFACE_CONTROL_HEIGHT)
                    .on_click(cx.listener(|surface, _, window, cx| {
                        surface.close_inspection(cx);
                        surface.focus.focus(window, cx);
                    })),
                )
            });
        let open_control = can_open.then(|| {
            minipi_component::controls::button("sa-open-agent")
                .small()
                .outline()
                .child(
                    div()
                        .h_flex()
                        .justify_center()
                        .gap_2()
                        .text_size(theme::typography::INTERFACE_PRIMARY.size)
                        .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
                        .child(open_agent.clone())
                        .child(
                            Icon::new(IconName::ArrowRight).size(theme::typography::INTERFACE_ICON),
                        ),
                )
                .accessibility_label(open_agent.clone())
                .tooltip(open_agent)
                .w_full()
                .h_8()
                .min_w_0()
                .flex_shrink_1()
                .on_click(cx.listener(|surface, _, window, cx| {
                    if let (Some(sink), Some(row)) = (&surface.open_agent, &surface.selected)
                        && let Some(identity) = surface.row_identity(row)
                    {
                        sink(&surface.id, &identity, row.label.clone(), window, cx);
                    }
                }))
        });
        let error = self.failure.clone().or_else(|| {
            self.reply
                .as_ref()
                .and_then(|r| r.reply.error.as_ref().map(|e| e.message.clone()))
        });
        // Background refresh is not initial loading: keep both the authored
        // task and a settled empty state in place while the button shows progress.
        let loading = self.loading && self.reply.is_none() && self.observed_reply.is_none();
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
        let mut body = div().v_flex().gap(theme::spacing::SM).min_w_0().child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap(theme::spacing::SM)
                .child(
                    div()
                        .id("sa-detail-title")
                        .test_support()
                        .aria_label(title.clone())
                        .flex_1()
                        .min_w_0()
                        .text_ellipsis()
                        .text_size(theme::typography::INTERFACE_TITLE.size)
                        .line_height(theme::typography::INTERFACE_TITLE.line_height)
                        .font_semibold()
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
                        .text_size(theme::typography::INTERFACE_SECONDARY.size)
                        .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
                        .text_color(tokens.on_surface_variant)
                        .child(self.text(message)),
                );
            }
        }
        if let Some(error) = error {
            body = body.child(
                div()
                    .text_size(theme::typography::INTERFACE_PRIMARY.size)
                    .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
                    .text_color(tokens.error)
                    .child(self.i18n.tr(
                        MessageId::SubagentsUnavailable,
                        &[("reason", UiValue::Text(error))],
                    )),
            );
        }
        if loading {
            body = body.child(
                div()
                    .id("sa-detail-loading")
                    .role(gpui_kit::Role::Status)
                    .test_support()
                    .child(self.text(MessageId::SubagentsLoading)),
            );
        }
        if let Some(source) = source {
            let (snippet, shortened) = model::task_snippet(&source);
            let displayed = if self.task_expanded { source } else { snippet };
            if shortened {
                body = body.child(
                    minipi_component::controls::quiet_action("sa-task-disclosure")
                        .label(self.text(if self.task_expanded {
                            MessageId::SubagentsCollapseTask
                        } else {
                            MessageId::SubagentsExpandTask
                        }))
                        .on_click(cx.listener(|surface, _, _, cx| {
                            surface.task_expanded = !surface.task_expanded;
                            cx.notify();
                        })),
                );
            }
            body = body.child(
                div()
                    .id("sa-detail-source")
                    .test_support()
                    .min_w_0()
                    .text_size(theme::typography::INTERFACE_PRIMARY.size)
                    .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
                    .text_color(tokens.on_surface_variant)
                    .child(SelectableText::new("sa-selectable-source", displayed)),
            );
        } else if !loading {
            body = body.child(
                div()
                    .id("sa-detail-empty")
                    .test_support()
                    .child(self.text(MessageId::SubagentsAbsent)),
            );
        }
        let role = self
            .selected
            .as_ref()
            .and_then(|row| row.host.as_ref())
            .and_then(|host| host.role.clone());
        let context = self.child_observables.context_tokens.map(|count| {
            self.i18n.tr(
                MessageId::SubagentsContextTokens,
                &[("count", UiValue::Unsigned(count))],
            )
        });
        for (key, value) in [
            (MessageId::SubagentsDetailRole, role),
            (MessageId::SubagentsDetailSource, self.origin_title.clone()),
            (
                MessageId::SubagentsDetailModel,
                self.child_observables.model.clone(),
            ),
            (
                MessageId::SubagentsDetailProvider,
                self.child_observables.provider.clone(),
            ),
            (
                MessageId::SubagentsDetailThinking,
                self.child_observables.thinking.clone(),
            ),
            (MessageId::SubagentsDetailContext, context),
        ] {
            if let Some(value) = value {
                body = body.child(
                    div()
                        .id(format!("sa-detail-{}", key.key()))
                        .test_support()
                        .aria_label(value.clone())
                        .h_flex()
                        .flex_wrap()
                        .gap_2()
                        .min_w_0()
                        .pt_2()
                        .text_size(theme::typography::INTERFACE_SECONDARY.size)
                        .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
                        .text_color(tokens.on_surface_variant)
                        .child(div().min_w_0().text_ellipsis().child(self.text(key)))
                        .child(
                            div()
                                .id(format!("sa-detail-value-{}", key.key()))
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .text_right()
                                .text_ellipsis()
                                .child(value),
                        ),
                );
            }
        }
        if let Some(selected) = &self.selected {
            let inventory = model::inventory_rows_with_tree(
                self.snapshot.as_ref(),
                self.observed.as_ref(),
                &HashSet::new(),
                true,
            );
            if let Some(index) = inventory.iter().position(|row| row.key == selected.key) {
                let depth = inventory[index].depth;
                let mut steps = div()
                    .id("sa-detail-steps")
                    .test_support()
                    .v_flex()
                    .gap_2()
                    .min_w_0()
                    .pt_3();
                let mut count = 0;
                for row in inventory
                    .iter()
                    .skip(index + 1)
                    .take_while(|row| row.depth > depth)
                {
                    let (icon, color) = match row.state {
                        SubagentState::Complete => (IconName::Check, tokens.success),
                        SubagentState::Failed | SubagentState::Rejected => {
                            (IconName::TriangleAlert, tokens.error)
                        }
                        SubagentState::Running => {
                            (IconName::LoaderCircle, tokens.on_surface_variant)
                        }
                        _ => (IconName::Dash, tokens.on_surface_variant),
                    };
                    steps = steps.child(
                        div()
                            .id(format!("sa-detail-step-{}", row.key))
                            .test_support()
                            .aria_label(format!(
                                "{} · {}",
                                row.label,
                                self.text(state_message(row.state))
                            ))
                            .h_flex()
                            .gap_2()
                            .min_w_0()
                            .text_size(theme::typography::INTERFACE_SECONDARY.size)
                            .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
                            .child(
                                self.status_icon(
                                    row,
                                    Icon::new(icon)
                                        .size(theme::typography::INTERFACE_ICON)
                                        .text_color(color),
                                    "sa-detail-spin",
                                ),
                            )
                            .child(div().min_w_0().text_ellipsis().child(row.label.clone())),
                    );
                    count += 1;
                }
                if count > 0 {
                    body = body.child(steps);
                }
            }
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
            .child(
                div()
                    .id("sa-detail-divider")
                    .test_support()
                    .flex_shrink_0()
                    .mx_5()
                    .h(px(1.))
                    .bg(tokens.outline_variant),
            )
            .child(
                div()
                    .id("sa-detail-scroll")
                    .test_support()
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.detail_scroll)
                    .px_5()
                    .py_4()
                    .child(body),
            )
            .when_some(open_control, |inspector, control| {
                inspector.child(
                    div()
                        .id("sa-detail-footer")
                        .test_support()
                        .flex_shrink_0()
                        .min_w_0()
                        .px_5()
                        .py_4()
                        .child(control),
                )
            })
            .into_any_element()
    }
}
