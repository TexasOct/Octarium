use super::*;
impl SubagentsSurface {
    pub(super) fn render_row(
        &mut self,
        row: Row,
        select_gap: gpui_kit::Pixels,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let tokens = theme::MaterialTokens::current(cx);
        let selected = self.selected.as_ref().is_some_and(|s| s.key == row.key);
        let row_button = ButtonCustomVariant::new(cx).foreground(tokens.on_surface);
        let label = row.label.clone();
        let state = self.text(state_message(row.state));
        let (state_icon, state_color) = match row.state {
            SubagentState::Running => (IconName::LoaderCircle, tokens.primary),
            SubagentState::Complete => (IconName::Check, tokens.success),
            SubagentState::Failed | SubagentState::Rejected => (IconName::CircleX, tokens.error),
            SubagentState::Partial => (IconName::TriangleAlert, tokens.warning),
            SubagentState::Paused => (IconName::Pause, tokens.warning),
            SubagentState::Queued => (IconName::Dash, tokens.on_surface_variant),
            SubagentState::Stopped => (IconName::Ban, tokens.on_surface_variant),
        };
        let status_icon = Icon::new(state_icon)
            .size(px(if row.state == SubagentState::Running {
                10.
            } else {
                12.
            }))
            .text_color(state_color);
        let status_icon = if row.state == SubagentState::Running
            && row
                .freshness
                .is_none_or(|freshness| freshness == ObservationFreshness::Live)
        {
            status_icon
                .with_animation(
                    SharedString::from(format!("sa-spin-{}", row.key)),
                    Animation::new(Duration::from_secs(1))
                        .repeat_synced()
                        .with_easing(linear),
                    |icon, phase| icon.transform(Transformation::rotate(percentage(phase))),
                )
                .into_any_element()
        } else {
            status_icon.into_any_element()
        };
        let kind_icon = match row.kind {
            minipi_domain::session::subagents::SubagentNodeKind::Subagent => IconName::Bot,
            minipi_domain::session::subagents::SubagentNodeKind::Workflow => IconName::Network,
            minipi_domain::session::subagents::SubagentNodeKind::Step => IconName::Settings2,
            minipi_domain::session::subagents::SubagentNodeKind::HostStep => IconName::Info,
        };
        let kind = self.text(match row.kind {
            minipi_domain::session::subagents::SubagentNodeKind::Subagent => {
                MessageId::SubagentsKindSubagent
            }
            minipi_domain::session::subagents::SubagentNodeKind::Workflow => {
                MessageId::SubagentsKindWorkflow
            }
            minipi_domain::session::subagents::SubagentNodeKind::Step => {
                MessageId::SubagentsKindStep
            }
            minipi_domain::session::subagents::SubagentNodeKind::HostStep => {
                MessageId::SubagentsKindHost
            }
        });
        let key = row.key.clone();
        let mut header = div()
            .h_flex()
            .w_full()
            .items_center()
            .gap(theme::spacing::XS)
            .min_w_0();
        if row.branch {
            let collapsed = self.collapsed.contains(&key);
            let disclosure = self.i18n.tr(
                if collapsed {
                    MessageId::SubagentsExpand
                } else {
                    MessageId::SubagentsCollapse
                },
                &[("name", UiValue::Text(label.clone()))],
            );
            header = header.child(
                icon_action(
                    SharedString::from(format!("sa-disclosure-{key}")),
                    Icon::new(if collapsed {
                        IconName::ChevronRight
                    } else {
                        IconName::ChevronDown
                    })
                    .size(px(14.)),
                    disclosure,
                )
                .custom(
                    ButtonCustomVariant::new(cx)
                        .foreground(tokens.on_surface_variant)
                        .hover(tokens.on_surface.alpha(0.06))
                        .active(tokens.on_surface.alpha(0.06)),
                )
                .w(px(20.))
                .h(px(28.))
                .flex_shrink_0()
                .on_click(cx.listener(move |surface, _, _, cx| {
                    if !surface.collapsed.remove(&key) {
                        surface.collapsed.insert(key.clone());
                    }
                    cx.notify();
                })),
            );
        } else {
            header = header.child(div().w(px(20.)).flex_shrink_0());
        }
        let activity = row.activity.as_ref().map(|activity| {
            let mut text = activity.current_tool.clone().unwrap_or_default();
            for (count, message) in [
                (activity.turn_count, MessageId::SubagentsTurns),
                (activity.tool_count, MessageId::SubagentsTools),
            ] {
                if let Some(count) = count {
                    if !text.is_empty() {
                        text.push_str(" · ");
                    }
                    text.push_str(
                        &self
                            .i18n
                            .tr(message, &[("count", UiValue::Unsigned(count))]),
                    );
                }
            }
            text
        });
        let hint = match row
            .activity
            .as_ref()
            .and_then(|activity| activity.state.as_deref())
        {
            Some("needs_attention") => Some((
                self.text(MessageId::SubagentsNeedsAttention),
                tokens.warning,
            )),
            _ => None,
        };
        let mut metadata = kind.to_string();
        if let Some(freshness) = row
            .freshness
            .filter(|freshness| *freshness != ObservationFreshness::Live)
        {
            metadata.push_str(" · ");
            metadata.push_str(&self.i18n.tr(
                if freshness == ObservationFreshness::Disconnected {
                    MessageId::SubagentsDisconnected
                } else {
                    MessageId::SubagentsLastKnown
                },
                &[],
            ));
        }
        if let Some(activity) = activity.filter(|activity| !activity.is_empty()) {
            metadata.push_str(" · ");
            metadata.push_str(&activity);
        }
        let target = row.clone();
        header = header
            .child(
                Button::new(SharedString::from(format!("sa-node-{}", row.key)))
                    // The outer row owns all fills; ghost buttons paint another
                    // hover/pressed surface in the pinned Kit implementation.
                    .custom(row_button)
                    .compact()
                    .tab_stop(true)
                    .flex_1()
                    .min_w_0()
                    .h(px(50.))
                    .rounded(theme::spacing::XS)
                    .px_0()
                    .accessibility_label(label.clone())
                    .tooltip(label.clone())
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .min_w_0()
                            .items_start()
                            .font_weight(gpui_kit::FontWeight::NORMAL)
                            .gap(select_gap)
                            .child(
                                Icon::new(kind_icon)
                                    .size(px(16.))
                                    .flex_shrink_0()
                                    .mt(px(2.))
                                    .text_color(if row.state == SubagentState::Running {
                                        tokens.primary
                                    } else {
                                        tokens.on_surface_variant
                                    }),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(gpui_kit::FontWeight::NORMAL)
                                            .line_height(px(20.))
                                            .text_ellipsis()
                                            .child(label),
                                    )
                                    .child(
                                        div()
                                            .h_flex()
                                            .min_w_0()
                                            .gap(px(6.))
                                            .text_size(px(10.))
                                            .line_height(px(16.))
                                            .text_color(tokens.on_surface_variant)
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "sa-node-metadata-{}",
                                                        row.key
                                                    )))
                                                    .test_support()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_ellipsis()
                                                    .role(gpui_kit::Role::Label)
                                                    .aria_value(metadata.clone())
                                                    .child(metadata),
                                            )
                                            .when_some(hint, |metadata, (text, color)| {
                                                metadata.child(
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "sa-activity-hint-{}",
                                                            row.key
                                                        )))
                                                        .test_support()
                                                        .flex_shrink_0()
                                                        .text_color(color)
                                                        .role(gpui_kit::Role::Label)
                                                        .aria_value(text.clone())
                                                        .child(text),
                                                )
                                            }),
                                    ),
                            ),
                    )
                    .on_click(
                        cx.listener(move |surface, _, _, cx| surface.inspect(target.clone(), cx)),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap(theme::spacing::XS)
                    .ml(theme::spacing::SM)
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_size(theme::typography::LABEL_SMALL.size)
                    .line_height(theme::typography::LABEL_SMALL.line_height)
                    .text_color(state_color)
                    .child(status_icon)
                    .child(state),
            );
        let body = div()
            .id(SharedString::from(format!("sa-row-{}", row.key)))
            .test_support()
            .v_flex()
            .flex_1()
            .min_w_0()
            .h(px(ROW_HEIGHT))
            // Match the leading 20 px disclosure slot plus the 4 px header gap.
            .pr(theme::spacing::XL)
            .py(px(2.))
            .rounded(theme::shape::ROW)
            .hover(move |style| {
                style.bg(if selected {
                    tokens.primary.alpha(0.07)
                } else {
                    tokens.on_surface.alpha(0.04)
                })
            })
            .when(selected, |body| body.bg(tokens.primary.alpha(0.07)))
            .child(header);
        let depth = row.depth;
        div()
            .h_flex()
            .w_full()
            .min_w_0()
            .when(depth > 0, |wrapper| {
                wrapper.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            for level in 0..depth {
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(
                                            bounds.left() + px(level as f32 * TREE_ADVANCE + 10.),
                                            bounds.top(),
                                        ),
                                        size(px(1.), px(ROW_HEIGHT)),
                                    ),
                                    tokens.outline_variant,
                                ));
                            }
                        },
                    )
                    .w(px(depth as f32 * TREE_ADVANCE))
                    .h(px(ROW_HEIGHT))
                    .flex_shrink_0(),
                )
            })
            .child(body)
            .into_any_element()
    }
}
