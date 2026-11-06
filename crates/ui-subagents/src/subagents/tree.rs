use super::*;
impl SubagentsSurface {
    pub(super) fn status_icon(
        &self,
        row: &Row,
        icon: Icon,
        namespace: &str,
    ) -> gpui_kit::AnyElement {
        if row.state == SubagentState::Running
            && (row.observation.is_none() || self.observation_connected)
            && row
                .freshness
                .is_none_or(|freshness| freshness == ObservationFreshness::Live)
        {
            icon.with_animation(
                SharedString::from(format!("{namespace}-{}", row.key)),
                Animation::new(Duration::from_secs(1))
                    .repeat_synced()
                    .with_easing(linear),
                |icon, phase| icon.transform(Transformation::rotate(percentage(phase))),
            )
            .into_any_element()
        } else {
            icon.into_any_element()
        }
    }

    pub(super) fn render_row(&mut self, row: Row, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let tokens = theme::MaterialTokens::current(cx);
        let selected_fill = theme::MaterialTokens::raised(cx);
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
            .size(theme::typography::INTERFACE_SECONDARY.size)
            .text_color(state_color);
        let status_icon = self.status_icon(&row, status_icon, "sa-spin");
        let kind = self.text(match row.kind {
            octarium_domain::session::subagents::SubagentNodeKind::Subagent => {
                MessageId::SubagentsKindSubagent
            }
            octarium_domain::session::subagents::SubagentNodeKind::Workflow => {
                MessageId::SubagentsKindWorkflow
            }
            octarium_domain::session::subagents::SubagentNodeKind::Step => {
                MessageId::SubagentsKindStep
            }
            octarium_domain::session::subagents::SubagentNodeKind::HostStep => {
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
                    .size(gpui_kit::rems(0.875)),
                    disclosure,
                )
                .custom(
                    ButtonCustomVariant::new(cx)
                        .foreground(tokens.on_surface_variant)
                        .hover(tokens.on_surface.alpha(0.06))
                        .active(tokens.on_surface.alpha(0.06)),
                )
                .w(gpui_kit::rems(1.))
                .h(gpui_kit::rems(1.75))
                .flex_shrink_0()
                .on_click(cx.listener(move |surface, _, _, cx| {
                    if !surface.collapsed.remove(&key) {
                        surface.collapsed.insert(key.clone());
                    }
                    cx.notify();
                })),
            );
        } else if self.full_tree {
            header = header.child(div().w(gpui_kit::rems(1.)).flex_shrink_0());
        }
        let activity = row
            .activity
            .as_ref()
            .and_then(|activity| activity.current_tool.clone());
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
        let mut metadata = if self.full_tree {
            kind.to_string()
        } else {
            String::new()
        };
        if let Some(freshness) = row
            .freshness
            .filter(|freshness| *freshness != ObservationFreshness::Live)
        {
            if !metadata.is_empty() {
                metadata.push_str(" · ");
            }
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
            if !metadata.is_empty() {
                metadata.push_str(" · ");
            }
            metadata.push_str(&activity);
        }
        let mut tooltip = format!("{label} · {state} · {metadata}");
        if let Some(activity) = &row.activity {
            for (count, message) in [
                (activity.turn_count, MessageId::SubagentsTurns),
                (activity.tool_count, MessageId::SubagentsTools),
            ] {
                if let Some(count) = count {
                    tooltip.push_str(" · ");
                    tooltip.push_str(
                        &self
                            .i18n
                            .tr(message, &[("count", UiValue::Unsigned(count))]),
                    );
                }
            }
        }
        if let Some((text, _)) = &hint {
            tooltip.push_str(" · ");
            tooltip.push_str(text);
        }
        let target = row.clone();
        let elapsed = row.elapsed.map(|duration| {
            if duration < std::time::Duration::from_secs(1) {
                // Sub-second runs keep their milliseconds instead of reading `0:00`.
                octarium_ui_message::work_time::duration_text(duration)
            } else if duration.as_secs() < 3600 {
                format!("{}:{:02}", duration.as_secs() / 60, duration.as_secs() % 60)
            } else {
                octarium_ui_message::work_time::duration_text(duration)
            }
        });
        header = header.child(
            octarium_component::controls::button(SharedString::from(format!("sa-node-{}", row.key)))
                // The outer row owns all fills; ghost buttons paint another
                // hover/pressed surface in the pinned Kit implementation.
                .custom(row_button)
                .compact()
                .tab_stop(true)
                .flex_1()
                .min_w_0()
                .h(gpui_kit::rems(3.5))
                .rounded(theme::spacing::XS)
                .px_0()
                .accessibility_label(label.clone())
                .tooltip(tooltip)
                .child(
                    div()
                        .h_flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .font_weight(gpui_kit::FontWeight::NORMAL)
                        .child(
                            div()
                                .v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .id(format!("sa-node-title-{}", row.key))
                                        .test_support()
                                        .text_size(theme::typography::INTERFACE_TITLE.size)
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .line_height(
                                            theme::typography::INTERFACE_PRIMARY.line_height,
                                        )
                                        .text_ellipsis()
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .min_w_0()
                                        .gap(theme::spacing::XS)
                                        .text_size(theme::typography::INTERFACE_SECONDARY.size)
                                        .line_height(
                                            theme::typography::INTERFACE_SECONDARY.line_height,
                                        )
                                        .text_color(tokens.on_surface_variant)
                                        .child(
                                            div()
                                                .id(SharedString::from(format!(
                                                    "sa-node-status-{}",
                                                    row.key
                                                )))
                                                .test_support()
                                                .h_flex()
                                                .gap(theme::spacing::XS)
                                                .flex_shrink_0()
                                                .role(gpui_kit::Role::Label)
                                                .aria_value(state.clone())
                                                .child(status_icon)
                                                .child(state),
                                        )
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
                                                    .min_w_0()
                                                    .text_ellipsis()
                                                    .text_color(color)
                                                    .role(gpui_kit::Role::Label)
                                                    .aria_value(text.clone())
                                                    .child(text),
                                            )
                                        })
                                        .children(elapsed.map(|text| {
                                            div()
                                                .id(format!("sa-node-elapsed-{}", row.key))
                                                .test_support()
                                                .aria_label(text.clone())
                                                .flex_shrink_0()
                                                .child(text)
                                        })),
                                ),
                        ),
                )
                .on_click(
                    cx.listener(move |surface, _, _, cx| surface.inspect(target.clone(), cx)),
                ),
        );
        let body = div()
            .id(SharedString::from(format!("sa-row-{}", row.key)))
            .test_support()
            .v_flex()
            .flex_1()
            .min_w_0()
            .justify_center()
            .h(gpui_kit::rems(ROW_HEIGHT / 16.))
            .px_2()
            .border_1()
            .border_color(if selected {
                tokens.outline
            } else {
                tokens.outline.alpha(0.)
            })
            .rounded(theme::shape::ROW)
            .hover(move |style| {
                style.bg(if selected {
                    selected_fill
                } else {
                    tokens.on_surface.alpha(0.04)
                })
            })
            .when(selected, |body| body.bg(selected_fill))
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
                            let scale = window.rem_size() / 16.;
                            for level in 0..depth {
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(
                                            bounds.left()
                                                + scale * (level as f32 * TREE_ADVANCE + 8.),
                                            bounds.top(),
                                        ),
                                        size(px(1.), scale * ROW_HEIGHT),
                                    ),
                                    tokens.outline_variant,
                                ));
                            }
                        },
                    )
                    .w(gpui_kit::rems(depth as f32 * TREE_ADVANCE / 16.))
                    .h(gpui_kit::rems(ROW_HEIGHT / 16.))
                    .flex_shrink_0(),
                )
            })
            .child(body)
            .into_any_element()
    }
}
