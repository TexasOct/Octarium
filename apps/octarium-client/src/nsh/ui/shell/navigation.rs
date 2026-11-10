//! Retained, Backend-scoped workspace navigation over the shared disclosure owner.
mod binding;

use std::{cell::RefCell, rc::Rc};

use nsh_base::button;
use nsh_core::{AccessibilityState, prelude::*};

use self::binding::{Binding, Row, Target};
use super::{
    super::state::ViewState,
    layout::Layout,
    style::{self, ColorRole, ModernStyled, dimension, space},
};

/// Visibility and width remain style changes to this one mounted tree.
pub(crate) fn navigation(state: ViewState, layout: Layout) -> impl IntoElement {
    let model = state.model;
    let binding = Rc::new(RefCell::new(Binding::default()));
    let disclosure_revision = signal(0_u64);
    let projection = binding.clone();
    let rows = computed(move || {
        disclosure_revision.get();
        model.with(|model| projection.borrow_mut().rows(model))
    });
    view()
        .flex_col()
        .flex_none()
        .w(move || px(layout.navigation_width.get()))
        .h_full()
        .min_h(px(0.0))
        .bg(nsh_core::element::AdaptiveColor::TRANSPARENT)
        .style_when(move || !layout.navigation_visible.get(), |s| s.hidden())
        .child(
            view()
                .flex_row()
                .items_center()
                .min_h(px(dimension::PANE_HEADER))
                .pl(rems(1.05))
                .pr(rems(0.55))
                .child(text("Workspaces").modern_secondary()),
        )
        .child(scroll().flex_1().min_h(px(0.0)).px(rems(0.55)).child(each(
            move || rows.get(),
            |row| {
                (
                    row.service.clone(),
                    row.request,
                    row.target.clone(),
                    row.occurrence,
                )
            },
            move |row, _| {
                let captured = row.get_untracked();
                let project = matches!(captured.target, Target::Project(_));
                let select = state.clone();
                let guarded = state.clone();
                let binding = binding.clone();
                view()
                    .flex_col()
                    .w_full()
                    .accessibility_state(move || AccessibilityState {
                        expanded: project.then(|| row.get().expanded),
                        ..AccessibilityState::default()
                    })
                    .child(
                        button()
                            .w_full()
                            .min_w(px(0.0))
                            .min_h(rems(2.3))
                            .py(rems(0.45))
                            .pr(rems(0.55))
                            .pl(rems(if project { 0.55 } else { 1.55 }))
                            .rounded(rems(0.375))
                            .text_size(rems(if project { 0.82 } else { 0.87 }))
                            .line_height(rems(1.35))
                            .text_color(style::color(ColorRole::Muted))
                            .hover(|s| s.bg(style::color(ColorRole::Hover)))
                            .focus(|s| {
                                s.border(px(1.0))
                                    .border_color(style::color(ColorRole::Focus))
                            })
                            .selected(move || row.get().selected)
                            .selected_style(|s| {
                                s.bg(style::color(ColorRole::Selection))
                                    .text_color(style::color(ColorRole::Text))
                            })
                            .accessibility_label(move || Some(label(&row.get()).into()))
                            .disabled(move || {
                                row.get().diagnostic.is_some()
                                    || !model.with(|model| model.connected)
                                    || guarded.composing.get()
                                    || guarded.file_composing.get()
                            })
                            .on_press(move || {
                                // Rehydrate from CURRENT facts before interpreting a queued
                                // callback, including service epoch and exact parent/key.
                                if select.composing.get() || select.file_composing.get() {
                                    return;
                                }
                                let eligible = model.with(|model| {
                                    model.connected
                                        && model.registry_service == captured.service
                                        && model.request == captured.request
                                        && model.registry_request == Some(captured.request)
                                        && binding.borrow_mut().rows(model).iter().any(|current| {
                                            current.target == captured.target
                                                && current.occurrence == captured.occurrence
                                                && current.diagnostic.is_none()
                                        })
                                });
                                if !eligible {
                                    return;
                                }
                                match &captured.target {
                                    Target::Project(id) => {
                                        binding.borrow_mut().toggle(id);
                                        disclosure_revision.update(|revision| *revision += 1);
                                    }
                                    Target::Workspace(_, key) => {
                                        select.select_workspace(key.clone())
                                    }
                                }
                            })
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .w_full()
                                    .gap(px(space::SM))
                                    .child(text(move || row.get().title).flex_1().min_w(px(0.0)))
                                    .child(text(move || {
                                        if project {
                                            if row.get().expanded { "⌄" } else { "›" }
                                        } else {
                                            ""
                                        }
                                    })),
                            )
                            .child(when(
                                move || row.get().diagnostic.is_some(),
                                move || {
                                    text(move || row.get().diagnostic.unwrap_or_default())
                                        .modern_secondary()
                                },
                            )),
                    )
            },
        )))
}

fn label(row: &Row) -> String {
    let kind = match row.target {
        Target::Project(_) if row.expanded => "Collapse project",
        Target::Project(_) => "Expand project",
        Target::Workspace(_, _) => "Select workspace",
    };
    match row.diagnostic {
        Some(diagnostic) => format!("{} — {diagnostic}", row.title),
        None => format!("{kind} {}", row.title),
    }
}
