//! Slash-completion layer: the query scope, its menu rows and the panel.

#![allow(
    dead_code,
    reason = "completion lifecycle accessors are shared with state"
)]
pub(crate) mod menu;
mod query;

pub(crate) use menu::Completion;
use nsh_base::button;
use nsh_core::prelude::*;

use crate::nsh::ui::{
    shell::style::{self, ColorRole, ModernStyled, typography},
    state::ViewState,
};

/// A bounded suggestion list beside (not replacing) the retained native editor.
pub(super) fn panel(state: ViewState) -> impl IntoElement {
    let rows = state.clone();
    let status = state.clone();
    let visible = state.clone();
    let viewport = element_ref();
    let content = element_ref();
    view()
        .flex_none()
        .min_w_0()
        .max_h_24()
        .style_when(
            move || visible.completion_rows().is_empty() && visible.completion_status().is_empty(),
            |s| s.hidden(),
        )
        .bg(style::color(ColorRole::Inset))
        .rounded(move || nsh_base::theme().radius)
        .child(
            scroll().element_ref(&viewport).max_h_24().child(
                view()
                    .element_ref(&content)
                    .p_1()
                    .child(
                        text(move || status.completion_status())
                            .modern_type(typography::SECONDARY)
                            .text_color(style::color(ColorRole::Muted)),
                    )
                    .child(each(
                        move || rows.completion_rows(),
                        |intent| (intent.menu, intent.command.clone()),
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
                            button()
                                .element_ref(&row)
                                .selected(move || {
                                    accessibility.completion_selected(&accessibility_selection)
                                })
                                .disabled(move || gate.completion_accept_disabled())
                                .on_press(move || accept.accept_completion(&captured))
                                .px_2()
                                .py_1()
                                .min_w_0()
                                .rounded(move || nsh_base::theme().radius)
                                .bg(move || {
                                    if selected.completion_selected(&selection) {
                                        style::color(ColorRole::Hover)
                                    } else {
                                        style::color(ColorRole::Inset)
                                    }
                                })
                                .hover(|s| s.bg(style::color(ColorRole::Hover)))
                                .focus(|s| {
                                    s.border_1().border_color(style::color(ColorRole::Focus))
                                })
                                .disabled_style(|s| s.opacity(0.45))
                                .child(
                                    text(move || format!("/{}", intent.get().command))
                                        .modern_type(typography::UI),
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
fn reveal_selected(
    state: ViewState,
    intent: menu::Intent,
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
        if policy.menu != intent.menu {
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
