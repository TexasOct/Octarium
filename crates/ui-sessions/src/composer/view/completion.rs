//! Slash-completion panel. The query scope, menu rows and insertion state are
//! [`crate::composer::completion`]; this module only renders them.

use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};

use crate::composer::{
    completion::Intent,
    state::{Composer, ComposerModel},
};

/// A bounded suggestion list beside (not replacing) the retained native editor.
pub(super) fn panel<M: ComposerModel>(state: Composer<M>) -> impl IntoElement {
    let rows = state.clone();
    let status = state.clone();
    let visible = state.clone();
    let viewport = element_ref();
    let content = element_ref();
    view()
        .modern_overlay_card()
        .flex_none()
        .min_w_0()
        .max_h_24()
        .style_when(
            move || visible.completion_rows().is_empty() && visible.completion_status().is_empty(),
            |s| s.hidden(),
        )
        .bg(style::color(ColorRole::Overlay))
        .border_color(style::color(ColorRole::Border))
        .rounded(px(style::shape::COMPLETION))
        .mb(px(dimension::COMPLETION_BOTTOM))
        .child(
            scroll().element_ref(&viewport).max_h_24().child(
                view()
                    .element_ref(&content)
                    .p(px(space::XS))
                    .child(
                        text(move || status.completion_status())
                            .modern_type(typography::SECONDARY)
                            .text_color(style::color(ColorRole::Muted)),
                    )
                    .child(each(
                        move || rows.completion_rows(),
                        |intent| (intent.menu(), intent.command.clone()),
                        move |intent, _| {
                            let captured = intent.get_untracked();
                            let accept = state.clone();
                            let selected = state.clone();
                            let gate = state.clone();
                            let selection = captured.clone();
                            let accessibility = state.clone();
                            let accessibility_selection = captured.clone();
                            let row = element_ref();
                            reveal_selected(
                                state.clone(),
                                captured.clone(),
                                viewport,
                                content,
                                row,
                            );
                            style::row()
                                .role(nsh_core::AccessibilityRole::Button)
                                .element_ref(&row)
                                .accessibility_state(move || nsh_core::AccessibilityState {
                                    selected: accessibility
                                        .completion_selected(&accessibility_selection),
                                    ..nsh_core::AccessibilityState::default()
                                })
                                .disabled(move || gate.completion_accept_disabled())
                                .on_press(move || accept.accept_completion(&captured))
                                .flex_col()
                                .h(auto())
                                .min_h(px(dimension::CONTROL_HEIGHT))
                                .px(px(dimension::COMPLETION_OPTION_INSET))
                                .py(px(dimension::COMPLETION_OPTION_INSET))
                                .gap(px(dimension::COMPLETION_OPTION_GAP))
                                .min_w_0()
                                .rounded(px(style::shape::COMPLETION_OPTION))
                                .bg(move || {
                                    if selected.completion_selected(&selection) {
                                        style::color(ColorRole::Hover)
                                    } else {
                                        AdaptiveColor::TRANSPARENT
                                    }
                                })
                                .child(
                                    text(move || format!("/{}", intent.get().command))
                                        .modern_type(typography::COMPLETION),
                                )
                                .child(
                                    text(move || intent.get().description)
                                        .modern_type(typography::SECONDARY)
                                        .text_color(style::color(ColorRole::Muted)),
                                )
                        },
                    )),
            ),
        )
}

/// Measure real row/content geometry, then reject late work for any other claim.
/// Aligning the selected row's leading edge also works with wrapped descriptions.
fn reveal_selected<M: ComposerModel>(
    state: Composer<M>,
    intent: Intent,
    viewport: ElementRef,
    content: ElementRef,
    row: ElementRef,
) {
    effect(move || {
        if !state.completion_selected(&intent) {
            return;
        }
        let Some(policy) = state.completion_reveal_policy(&intent) else {
            return;
        };
        if policy.menu != intent.menu() {
            return;
        }
        let state = state.clone();
        let intent = intent.clone();
        // Both requests observe the layout of the same outgoing commit.
        let row_measurement = row.measure();
        let content_measurement = content.measure();
        spawn(async move {
            let (Some(row_bounds), Some(content_bounds)) =
                (row_measurement.await, content_measurement.await)
            else {
                return;
            };
            if state.completion_reveal_policy(&intent).as_ref() != Some(&policy)
                || !state.completion_selected(&intent)
            {
                return;
            }
            let y = row_bounds.page.y.0 - content_bounds.page.y.0;
            if y.is_finite() {
                viewport.scroll_to(point(px(0.0), px(y.max(0.0))), false);
            }
        });
    });
}
