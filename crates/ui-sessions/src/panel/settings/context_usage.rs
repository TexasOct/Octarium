//! Context-window usage ring and compact token formatting.
use gpui_kit::{
    InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _,
    component::{Sizable as _, Size, StyledExt as _, progress::ProgressCircle},
    div,
};

use super::super::{App, Context, SessionPanel};
use crate::{
    i18n::message::{MessageId, UiValue},
    theme::{self, MaterialTokens},
};

pub(super) fn compact_tokens(value: u64) -> String {
    const K: f64 = 1_000.;
    const M: f64 = 1_000_000.;
    const B: f64 = 1_000_000_000.;
    if value < 1_000 {
        return value.to_string();
    }
    let value = value as f64;
    let (scaled, suffix, decimals) = if value < 100. * K {
        (value / K, "K", 1)
    } else if value < M {
        (value / K, "K", 0)
    } else if value < 10. * M {
        (value / M, "M", 1)
    } else if value < B {
        (value / M, "M", 0)
    } else {
        (value / B, "B", 1)
    };
    let mut text = format!("{scaled:.decimals$}");
    if text.ends_with(".0") {
        text.truncate(text.len() - 2);
    }
    // Rounding can push the largest value of a unit into the next one.
    match (text.as_str(), suffix) {
        ("1000", "K") => "1M".to_owned(),
        ("1000", "M") => "1B".to_owned(),
        _ => format!("{text}{suffix}"),
    }
}

impl SessionPanel {
    /// Context-window ring for the composer toolbar.
    pub(in crate::panel) fn render_context_control(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(used) = self
            .resource
            .read(cx)
            .conversation()
            .and_then(|conversation| conversation.context_tokens)
        else {
            return div().into_any_element();
        };
        let Some(window) = self.context_window(cx).filter(|window| *window > 0) else {
            return div().into_any_element();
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
        // The ring is the compact status glyph; exact numbers live in the
        // tooltip. Drop a zero decimal so 50% does not read as 50.0%.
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
                let fill = gpui_kit::relative(percent / 100.);
                minipi_component::overlay::tooltip_element(move |_, _| {
                    div()
                        .v_flex()
                        .gap(theme::spacing::SM)
                        .min_w(gpui_kit::rems(10.))
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap(theme::spacing::SM)
                                .child(
                                    div()
                                        .text_size(theme::typography::INTERFACE_SECONDARY.size)
                                        .line_height(
                                            theme::typography::INTERFACE_SECONDARY.line_height,
                                        )
                                        .text_color(tokens.on_surface_variant)
                                        .child(title.clone()),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(theme::typography::INTERFACE_PRIMARY.size)
                                        .line_height(
                                            theme::typography::INTERFACE_PRIMARY.line_height,
                                        )
                                        .font_semibold()
                                        .text_color(tokens.on_surface)
                                        .child(percent_text.clone()),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(theme::spacing::XS)
                                .rounded(theme::shape::FULL)
                                .bg(tokens.outline_variant)
                                .child(
                                    div().h_full().w(fill).rounded(theme::shape::FULL).bg(color),
                                ),
                        )
                        .child(
                            div()
                                .text_size(theme::typography::INTERFACE_SECONDARY.size)
                                .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
                                .text_color(tokens.on_surface_variant)
                                .child(detail.clone()),
                        )
                })
                .rounded(theme::shape::OVERLAY)
                .p(theme::spacing::SM)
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
    fn context_window(&self, cx: &App) -> Option<u64> {
        let resource = self.resource.read(cx);
        let settings = resource.settings()?;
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
