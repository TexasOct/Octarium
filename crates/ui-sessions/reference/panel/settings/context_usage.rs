//! Context-window usage ring and compact token formatting.
use gpui_kit::{
    InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _,
    component::{Sizable as _, Size, StyledExt as _, progress::ProgressCircle},
    div,
    prelude::FluentBuilder as _,
};

use super::super::{App, Context, SessionPanel};
use crate::{
    i18n::message::{MessageId, UiValue},
    theme::{self, MaterialTokens},
};

pub(super) fn compact_tokens(value: u64) -> String {
    if value < 1_000 {
        return value.to_string();
    }
    // Integer rounding keeps even u64::MAX well-defined. k/m are display
    // units only; all occupancy and cumulative accounting retain exact u64s.
    let (unit, suffix, decimal) = if value < 999_500 {
        (1_000_u128, "k", value < 100_000)
    } else {
        (1_000_000_u128, "m", value < 10_000_000)
    };
    let scale = if decimal { 10 } else { 1 };
    let rounded = (u128::from(value) * scale + unit / 2) / unit;
    if decimal && rounded % 10 != 0 {
        format!("{}.{:01}{suffix}", rounded / 10, rounded % 10)
    } else {
        format!("{}{suffix}", rounded / scale)
    }
}

/// A bounded inspector: label spine plus two comparable numeric columns.
fn usage_card(window: &gpui_kit::Window) -> gpui_kit::Div {
    div()
        .v_flex()
        .gap_3()
        .w((window.rem_size() * 20.).min(window.viewport_size().width - window.rem_size() * 4.))
        .text_size(theme::typography::INTERFACE_SECONDARY.size)
        .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
}

#[derive(Clone)]
struct UsageRow {
    id: &'static str,
    label: String,
    last: String,
    total: String,
}

#[derive(Clone)]
struct UsageDetails {
    latest: String,
    cumulative: String,
    note: String,
    counters_available: bool,
    context: String,
    rows: [UsageRow; 6],
}

impl UsageDetails {
    fn render(&self, separated: bool, cx: &App) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        if !self.counters_available {
            return div()
                .id("session-usage-unavailable")
                .v_flex()
                .gap_3()
                .text_color(tokens.on_surface_variant)
                .when(separated, |section| {
                    section
                        .pt_3()
                        .border_t_1()
                        .border_color(tokens.outline_variant)
                })
                .child(
                    div()
                        .id("session-context-observed")
                        .aria_label(self.context.clone())
                        .child(self.context.clone())
                        .test_support(),
                )
                .child(
                    div()
                        .id("session-usage-note")
                        .aria_label(self.note.clone())
                        .child(self.note.clone())
                        .test_support(),
                )
                .test_support();
        }
        let mono = gpui_kit::component::Theme::global(cx)
            .mono_font_family
            .clone();
        let label_column = div()
            .v_flex()
            .flex_1()
            .min_w_0()
            .child(div().h(theme::typography::INTERFACE_SECONDARY.line_height))
            .children(self.rows.iter().map(|row| {
                div()
                    .id(gpui_kit::SharedString::from(format!(
                        "session-usage-label-{}",
                        row.id
                    )))
                    .pt_1()
                    .when(row.id == "tokens", |cell| {
                        cell.text_color(tokens.on_surface).font_medium()
                    })
                    .aria_label(row.label.clone())
                    .child(row.label.clone())
                    .test_support()
            }));
        div()
            .id("session-usage-breakdown")
            .v_flex()
            .gap_3()
            .text_color(tokens.on_surface_variant)
            .when(separated, |section| {
                section
                    .pt_3()
                    .border_t_1()
                    .border_color(tokens.outline_variant)
            })
            .child(
                div()
                    .h_flex()
                    .items_stretch()
                    .gap_3()
                    .child(label_column)
                    .children(
                        [
                            ("last", &self.latest, true),
                            ("total", &self.cumulative, false),
                        ]
                        .map(|(id, heading, last)| {
                            div()
                                .v_flex()
                                .flex_shrink_0()
                                .min_w(gpui_kit::rems(5.))
                                .text_right()
                                .child(
                                    div()
                                        .id(gpui_kit::SharedString::from(format!(
                                            "session-usage-heading-{id}"
                                        )))
                                        .aria_label(heading.clone())
                                        .child(heading.clone())
                                        .test_support(),
                                )
                                .children(self.rows.iter().map(|row| {
                                    let value = if last { &row.last } else { &row.total };
                                    div()
                                        .id(gpui_kit::SharedString::from(format!(
                                            "session-usage-{id}-{}",
                                            row.id
                                        )))
                                        .pt_1()
                                        .font_family(mono.clone())
                                        .when(row.id == "tokens", |cell| cell.font_semibold())
                                        .text_color(tokens.on_surface)
                                        .aria_label(value.clone())
                                        .child(value.clone())
                                        .test_support()
                                }))
                        }),
                    ),
            )
            .child(
                div()
                    .id("session-usage-note")
                    .text_size(
                        theme::typography::INTERFACE_SECONDARY.size
                            * (theme::typography::LABEL_SMALL.size
                                / theme::typography::LABEL_MEDIUM.size),
                    )
                    .line_height(
                        theme::typography::INTERFACE_SECONDARY.line_height
                            * (theme::typography::LABEL_SMALL.line_height
                                / theme::typography::BODY_SMALL.line_height),
                    )
                    .aria_label(self.note.clone())
                    .child(self.note.clone())
                    .test_support(),
            )
            .test_support()
    }
}

impl SessionPanel {
    /// Context-window ring for the composer toolbar.
    pub(in crate::panel) fn render_context_control(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let resource = self.resource.read(cx);
        let conversation = resource.conversation();
        let usage = conversation.and_then(|conversation| conversation.usage.clone());
        // Only the ring needs a matching model and capacity. Cumulative usage
        // remains inspectable when occupancy is unavailable or the model changed.
        let occupancy = conversation
            .and_then(|conversation| conversation.context_tokens)
            .zip(self.context_window(cx).filter(|window| *window > 0))
            .filter(|_| {
                usage
                    .as_ref()
                    .is_none_or(|usage| self.usage_matches_selection(usage, cx))
            });
        let Some((used, window)) = occupancy else {
            return usage
                .as_ref()
                .filter(|usage| {
                    usage.counters_available != Some(false) || usage.context_tokens.is_some()
                })
                .map(|usage| self.render_usage_details(usage, cx))
                .unwrap_or_else(|| div().into_any_element());
        };
        let percent = (used as f32 / window as f32 * 100.).clamp(0., 100.);
        let tokens = MaterialTokens::current(cx);
        let color = if percent >= 90. {
            tokens.error
        } else if percent >= 75. {
            tokens.warning
        } else {
            tokens.on_surface_variant
        };
        // The ring is the compact status glyph; token quantities in its
        // tooltip use the same k/m units as latest and cumulative usage. Drop a zero decimal so 50%
        // does not read as 50.0%.
        let percent_text = if (percent - percent.round()).abs() < 0.05 {
            format!("{percent:.0}%")
        } else {
            format!("{percent:.1}%")
        };
        let label = self.locale.tr(
            MessageId::SessionContextUsage,
            &[("percent", UiValue::Text(percent_text.clone()))],
        );
        let title = self.text(MessageId::SessionContextTitle);
        let usage_details = usage.as_ref().map(|usage| self.usage_details(usage));
        let detail = self.locale.tr(
            MessageId::SessionContextDetail,
            &[
                ("used", UiValue::Text(compact_tokens(used))),
                ("window", UiValue::Text(compact_tokens(window))),
            ],
        );
        div()
            .id("session-context-usage")
            .size(super::super::composer::COMPOSER_ACTION_SIZE)
            .h_flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .aria_label(label.clone())
            .tooltip(move |window, cx| {
                let title = title.clone();
                let percent_text = percent_text.clone();
                let detail = detail.clone();
                let usage_details = usage_details.clone();
                let fill = gpui_kit::relative(percent / 100.);
                octarium_component::overlay::tooltip_element(move |window, cx| {
                    let tokens = MaterialTokens::current(cx);
                    usage_card(window)
                        .text_color(tokens.on_surface_variant)
                        .child(
                            div()
                                .id("session-context-summary")
                                .v_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .h_flex()
                                        .justify_between()
                                        .gap_3()
                                        .child(div().child(title.clone()))
                                        .child(
                                            div()
                                                .id("session-context-percent")
                                                .text_size(theme::typography::INTERFACE_TITLE.size)
                                                .line_height(
                                                    theme::typography::INTERFACE_TITLE.line_height,
                                                )
                                                .font_semibold()
                                                .text_color(tokens.on_surface)
                                                .aria_label(percent_text.clone())
                                                .child(percent_text.clone())
                                                .test_support(),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("session-context-detail")
                                        .text_size(theme::typography::INTERFACE_PRIMARY.size)
                                        .line_height(
                                            theme::typography::INTERFACE_PRIMARY.line_height,
                                        )
                                        .text_color(tokens.on_surface)
                                        .aria_label(detail.clone())
                                        .child(detail.clone())
                                        .test_support(),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h_1()
                                        .rounded(theme::shape::FULL)
                                        .bg(tokens.outline_variant)
                                        .child(
                                            div()
                                                .h_full()
                                                .w(fill)
                                                .rounded(theme::shape::FULL)
                                                .bg(color),
                                        ),
                                )
                                .test_support(),
                        )
                        .when_some(usage_details.as_ref(), |card, details| {
                            card.child(details.render(true, cx))
                        })
                        .id("session-usage-card")
                        .test_support()
                })
                .p_3()
                .build(window, cx)
            })
            .child(
                ProgressCircle::new("session-context-ring")
                    .value(percent)
                    .color(color)
                    .accessibility_label(label)
                    .with_size(Size::Medium),
            )
            .test_support()
            .into_any_element()
    }
    fn render_usage_details(
        &self,
        usage: &octarium_domain::session::usage::UsageSnapshot,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let tokens = MaterialTokens::current(cx);
        let details = self.usage_details(usage);
        let label = if usage.counters_available == Some(false) {
            details.context.clone()
        } else {
            self.text(MessageId::SessionTokenUsageTitle)
        };
        div()
            .id("session-token-usage")
            .size(super::super::composer::COMPOSER_ACTION_SIZE)
            .h_flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .aria_label(label.clone())
            .tooltip(move |window, cx| {
                let details = details.clone();
                octarium_component::overlay::tooltip_element(move |window, cx| {
                    usage_card(window)
                        .child(details.render(false, cx))
                        .id("session-usage-card")
                        .test_support()
                })
                .p_3()
                .build(window, cx)
            })
            .child(
                gpui_kit::component::Icon::new(gpui_kit::component::IconName::Info)
                    .size(theme::typography::INTERFACE_PRIMARY.size)
                    .text_color(tokens.on_surface_variant),
            )
            .test_support()
            .into_any_element()
    }

    fn usage_details(
        &self,
        usage: &octarium_domain::session::usage::UsageSnapshot,
    ) -> UsageDetails {
        let rows = [
            (
                "tokens",
                MessageId::SessionTokenUsageTokensLabel,
                usage.last.total,
                usage.total.total,
            ),
            (
                "input",
                MessageId::SessionTokenUsageInputLabel,
                usage.last.input,
                usage.total.input,
            ),
            (
                "cached",
                MessageId::SessionTokenUsageCachedLabel,
                usage.last.cached_input,
                usage.total.cached_input,
            ),
            (
                "cache-write",
                MessageId::SessionTokenUsageCacheWriteLabel,
                usage.last.cache_write_input,
                usage.total.cache_write_input,
            ),
            (
                "output",
                MessageId::SessionTokenUsageOutputLabel,
                usage.last.output,
                usage.total.output,
            ),
            (
                "reasoning",
                MessageId::SessionTokenUsageReasoningLabel,
                usage.last.reasoning_output,
                usage.total.reasoning_output,
            ),
        ]
        .map(|(id, label, last, total)| UsageRow {
            id,
            label: self.text(label),
            last: compact_tokens(last),
            total: compact_tokens(total),
        });
        UsageDetails {
            latest: self.text(MessageId::SessionTokenUsageLatestLabel),
            cumulative: self.text(MessageId::SessionTokenUsageTotalLabel),
            note: self.text(if usage.counters_available == Some(false) {
                MessageId::SessionUsageCountersUnavailable
            } else {
                MessageId::SessionTokenUsageNote
            }),
            counters_available: usage.counters_available != Some(false),
            context: match (
                usage.context_tokens,
                usage.context_window.filter(|window| *window > 0),
            ) {
                (Some(used), Some(window)) => self.locale.tr(
                    MessageId::SessionContextObserved,
                    &[
                        ("used", UiValue::Text(compact_tokens(used))),
                        ("window", UiValue::Text(compact_tokens(window))),
                    ],
                ),
                (Some(used), None) => self.locale.tr(
                    MessageId::SessionContextUsedOnly,
                    &[("used", UiValue::Text(compact_tokens(used)))],
                ),
                _ => self.text(MessageId::SessionContextUnavailable),
            },
            rows,
        }
    }

    fn usage_matches_selection(
        &self,
        usage: &octarium_domain::session::usage::UsageSnapshot,
        cx: &App,
    ) -> bool {
        let resource = self.resource.read(cx);
        let Some(settings) = resource.settings() else {
            return false;
        };
        let identity = settings
            .displayed()
            .and_then(|selection| selection.model.as_ref());
        let conversation = resource.conversation();
        let provider = identity.map(|model| model.provider.as_str()).or_else(|| {
            conversation.and_then(|conversation| conversation.current_provider.as_deref())
        });
        let model = identity.map(|model| model.id.as_str()).or_else(|| {
            conversation.and_then(|conversation| conversation.current_model.as_deref())
        });
        provider.is_some()
            && model.is_some()
            && provider == usage.provider.as_deref()
            && model == usage.model.as_deref()
    }

    fn context_window(&self, cx: &App) -> Option<u64> {
        let resource = self.resource.read(cx);
        let settings = resource.settings()?;
        if let Some(usage) = resource
            .conversation()
            .and_then(|conversation| conversation.usage.as_ref())
            && self.usage_matches_selection(usage, cx)
            && let Some(window) = usage.context_window.filter(|window| *window > 0)
        {
            return Some(window);
        }
        if let Some(model) = settings
            .displayed()
            .and_then(|selection| selection.selected_model.as_ref())
            && let Some(window) = model.context_window.filter(|window| *window > 0)
        {
            return Some(window);
        }
        // Catalog metadata may arrive separately from the selected-model
        // snapshot. Resolve only the same effective identity, never a stale
        // conversation model when a different local/runtime choice is shown.
        let pair = settings
            .displayed()
            .and_then(|selection| selection.model.as_ref());
        let conversation = resource.conversation();
        let (provider, id) = match pair {
            Some(pair) => (pair.provider.as_str(), pair.id.as_str()),
            None => {
                let conversation = conversation?;
                (
                    conversation.current_provider.as_deref()?,
                    conversation.current_model.as_deref()?,
                )
            }
        };
        settings
            .models
            .iter()
            .find(|model| model.identity.provider == provider && model.identity.id == id)
            .and_then(|model| model.context_window)
            .filter(|window| *window > 0)
    }
}
