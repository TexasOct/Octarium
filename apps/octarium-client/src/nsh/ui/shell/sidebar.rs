//! Retained, Backend-scoped workspace navigation over the shared disclosure owner.
mod binding;
mod model;
#[cfg(test)]
mod tests;

use std::{cell::RefCell, rc::Rc};

use nsh_base::button;
use nsh_core::{AccessibilityState, prelude::*};
use octarium_i18n::message::{MessageId, UiValue};
use octarium_ui_theme::style::{
    self, ColorRole, ModernStyled, dimension, shape, typography, weight,
};

use crate::nsh::{
    ui::shell::{
        layout::Layout,
        sidebar::binding::{Binding, Row, Target},
    },
    window::ViewState,
};

/// The workspace sidebar (Modern C04–C06): heading, project groups with their
/// workspaces, and a footer with the connection status, Reconnect and
/// Settings. Visibility and width remain style changes to this one mounted
/// tree.
pub(crate) fn navigation(
    state: ViewState,
    layout: Layout,
    settings_open: Signal<bool>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let model = state.model;
    let footer = footer(state.clone(), settings_open, copy);
    let handle = layout.drawer_handle(
        crate::nsh::ui::shell::layout::Drawer::Navigation,
        state.clone(),
        copy,
    );
    let binding = Rc::new(RefCell::new(Binding::default()));
    let disclosure_revision = signal(0_u64);
    let projection = binding.clone();
    let rows = computed(move || {
        disclosure_revision.get();
        model.with(|model| projection.borrow_mut().rows(model))
    });
    let empty = computed(move || rows.get().is_empty());
    let connected = computed(move || model.with(|model| model.connected));
    // "No projects" is a fact only once this connection's registry arrived.
    let registry_read = computed(move || {
        model.with(|model| model.connected && model.registry_request == Some(model.request))
    });
    let add_unavailable = state.connection.is_none();
    let composing = state.composition_blocked();
    let adding_blocked = computed(move || add_unavailable || !connected.get() || composing.get());
    let (heading_add, empty_add) = (state.clone(), state.clone());
    let tr = move |id: MessageId| copy.with(|i18n| i18n.borrow_mut().tr(id, &[]));
    let compact = layout.compact;
    let width = layout.navigation_width;
    let visible = layout.navigation_visible;
    let overlay_open = layout.navigation_overlay_open;
    view()
        .element_ref(&octarium_ui_theme::occlusion::region(move || compact.get() && visible.get()))
        .relative()
        .flex_col()
        .flex_none()
        .w(move || px(width.get()))
        .h_full()
        .min_h(px(0.0))
        .bg(nsh_core::element::AdaptiveColor::TRANSPARENT)
        .style_when(
            move || compact.get(),
            |s| {
                s.absolute()
                    .top(px(0.0))
                    .bottom(px(0.0))
                    .left(px(0.0))
                    .z_index(3)
                    .bg(style::color(ColorRole::Inset))
                    .border_r(px(dimension::BORDER))
                    .border_color(style::color(ColorRole::InputBorder))
            },
        )
        .style_when(move || !visible.get(), |s| s.hidden())
        .child(
            view()
                .flex_row()
                .items_center()
                .h(px(dimension::PANE_HEADER))
                .flex_shrink_0()
                .pl(px(dimension::SIDEBAR_HEADING_INSET_LEFT))
                .pr(px(dimension::SIDEBAR_HEADING_INSET_RIGHT))
                .child(view().flex_1().min_w(px(0.0)).child(dynamic(move || {
                    style::sidebar_heading_text(tr(MessageId::NavigatorWorkspaces))
                })))
                .child(
                    style::icon_action("plus")
                        .accessibility_label(move || {
                            Some(tr(MessageId::NavigatorAddProjectFolder).into())
                        })
                        .disabled(move || adding_blocked.get())
                        .on_press(move || {
                            heading_add.add_project(
                                tr(MessageId::NavigatorAddProjectFolder),
                                tr(MessageId::NavigatorAddProject),
                            )
                        }),
                ),
        )
        .child(when(
            move || empty.get(),
            move || {
                let add = empty_add.clone();
                dynamic(move || {
                    if connected.get() && !registry_read.get() {
                        // Still loading: keep the footer at the bottom.
                        view().flex_1().into_element()
                    } else if connected.get() {
                        let add = add.clone();
                        style::empty_state(
                            "folder",
                            &tr(MessageId::NavigatorNoProjects),
                            &tr(MessageId::NavigatorEmptyProjects),
                        )
                        .child(
                            style::label_action("plus")
                                .accessibility_label(move || {
                                    Some(tr(MessageId::NavigatorAddProjectFolder).into())
                                })
                                .disabled(move || adding_blocked.get())
                                .on_press(move || {
                                    add.add_project(
                                        tr(MessageId::NavigatorAddProjectFolder),
                                        tr(MessageId::NavigatorAddProject),
                                    )
                                })
                                .child(text(move || tr(MessageId::NavigatorAddProject))),
                        )
                        .into_element()
                    } else {
                        style::empty_state(
                            "triangle-alert",
                            &tr(MessageId::ShellNotConnected),
                            &tr(MessageId::NavigatorNotConnectedHint),
                        )
                        .into_element()
                    }
                })
            },
        ))
        .child(
            octarium_ui_theme::style::quiet_scroll()
                .flex_1()
                .min_h(px(0.0))
                .px(px(dimension::PROJECT_LIST_INSET_X))
                .style_when(move || empty.get(), |s| s.hidden())
                .child(each(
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
                        let workspace_layout = layout.clone();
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
                                    .min_h(px(dimension::WORKSPACE_ROW_MIN))
                                    .py(px(dimension::SIDEBAR_ROW_INSET_Y))
                                    .pr(px(dimension::SIDEBAR_ROW_INSET_X))
                                    .pl(px(if project {
                                        dimension::SIDEBAR_ROW_INSET_X
                                    } else {
                                        dimension::WORKSPACE_INDENT
                                    }))
                                    .rounded(px(shape::CONTROL))
                                    .modern_type(if project {
                                        typography::PROJECT
                                    } else {
                                        typography::WORKSPACE
                                    })
                                    .text_color(style::color(ColorRole::Muted))
                                    // A reserved inset bar, so selection never shifts the row.
                                    .border_l(px(dimension::SELECTED_MARK))
                                    .border_color(AdaptiveColor::TRANSPARENT)
                                    .hover(|s| {
                                        s.bg(style::color(ColorRole::Hover))
                                            .text_color(style::color(ColorRole::Text))
                                    })
                                    .active(|s| s.bg(style::color(ColorRole::Raised)))
                                    .focus(|s| {
                                        s.outline(px(dimension::BORDER))
                                            .outline_color(style::color(ColorRole::Focus))
                                            .outline_offset(px(0.0))
                                    })
                                    // Admission remains guarded without dimming navigation facts.
                                    .disabled_style(|s| s.opacity(1.0))
                                    .selected(move || row.get().selected)
                                    .selected_style(|s| {
                                        s.bg(style::color(ColorRole::Hover))
                                            .text_color(style::color(ColorRole::Text))
                                            .font_weight(weight::EMPHASIS)
                                            .border_color(style::color(ColorRole::Accent))
                                    })
                                    .accessibility_label(move || {
                                        Some(label(&row.get(), copy).into())
                                    })
                                    .disabled(move || {
                                        row.get().diagnostic.is_some()
                                            || !model.with(|model| model.connected)
                                            || guarded.navigation_blocked()
                                    })
                                    .on_press(move || {
                                        // Rehydrate from CURRENT facts before interpreting a queued
                                        // callback, including service epoch and exact parent/key.
                                        if select.navigation_blocked() {
                                            return;
                                        }
                                        let eligible = model.with(|model| {
                                            model.connected
                                                && model.registry_service == captured.service
                                                && model.request == captured.request
                                                && model.registry_request == Some(captured.request)
                                                && binding.borrow_mut().rows(model).iter().any(
                                                    |current| {
                                                        current.target == captured.target
                                                            && current.occurrence
                                                                == captured.occurrence
                                                            && current.diagnostic.is_none()
                                                    },
                                                )
                                        });
                                        if !eligible {
                                            return;
                                        }
                                        match &captured.target {
                                            Target::Project(id) => {
                                                binding.borrow_mut().toggle(id);
                                                disclosure_revision
                                                    .update(|revision| *revision += 1);
                                            }
                                            Target::Workspace(_, key) => {
                                                select.select_workspace(key.clone());
                                                workspace_layout.open_session(&select);
                                                overlay_open.set(false);
                                            }
                                        }
                                    })
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .w_full()
                                            .gap(px(dimension::SIDEBAR_ROW_GAP))
                                            .child(if project {
                                                dynamic(move || {
                                                    style::icon(if row.get().expanded {
                                                        "folder-open"
                                                    } else {
                                                        "folder"
                                                    })
                                                })
                                                .into_element()
                                            } else {
                                                style::icon("git-branch").into_element()
                                            })
                                            .child(
                                                text(move || row.get().title)
                                                    .flex_1()
                                                    .min_w(px(0.0)),
                                            )
                                            .child(when(
                                                move || {
                                                    row.with(|row| {
                                                        let Target::Workspace(_, key) = &row.target
                                                        else {
                                                            return false;
                                                        };
                                                        model.with(|model| {
                                                            model.connected
                                                                && model.selected.as_ref()
                                                                    == Some(key)
                                                                && model.sessions.iter().any(
                                                                    |session| {
                                                                        &session.key.workspace
                                                                            == key
                                                                            && session.state
                                                                                == octarium_domain::RuntimeState::Running
                                                                    },
                                                                )
                                                        })
                                                    })
                                                },
                                                move || {
                                                    style::status_dot(style::StatusDot::Running)
                                                        .label(move || -> SharedString {
                                                            tr(MessageId::SessionRuntimeRunning)
                                                                .into()
                                                        })
                                                },
                                            ))
                                            .child(when(
                                                move || project,
                                                move || {
                                                    dynamic(move || {
                                                        style::icon(if row.get().expanded {
                                                            "chevron-down"
                                                        } else {
                                                            "chevron-right"
                                                        })
                                                    })
                                                },
                                            )),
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
                )),
        )
        .child(footer)
        .child(handle)
}

/// The sidebar footer keeps non-healthy connection facts and explicit
/// Reconnect (never a retry of commands), but omits routine observing/count copy.
fn footer(
    state: ViewState,
    settings_open: Signal<bool>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let tr = move |id: MessageId| copy.with(|i18n| i18n.borrow_mut().tr(id, &[]));
    let model = state.model;
    let composing = state.composition_blocked();
    let reconnect_unavailable = state.connection.is_none();
    let reconnect = state;
    view()
        .flex_col()
        .flex_none()
        .gap(px(dimension::SIDEBAR_FOOTER_GAP))
        .px(px(dimension::SIDEBAR_FOOTER_INSET_X))
        .py(px(dimension::SIDEBAR_FOOTER_INSET_Y))
        .child(
            view()
                .flex_row()
                .items_center()
                .min_w(px(0.0))
                .gap(px(dimension::SIDEBAR_ROW_GAP))
                .pl(px(dimension::SIDEBAR_ROW_INSET_X))
                .child(view().flex_1().min_w(px(0.0)).child(when(
                    move || {
                        model.with(|m| {
                            !matches!(
                                m.status,
                                crate::nsh::model::Status::Observing
                                    | crate::nsh::model::Status::OpeningWorkspace
                            )
                        })
                    },
                    move || {
                        text(move || {
                            let status =
                                model.with(|model| model.status.text(model.sessions.len()));
                            copy.with(|i18n| i18n.borrow_mut().render(&status))
                        })
                        .modern_type(typography::SIDEBAR_FOOTER)
                        .text_color(style::color(ColorRole::Quiet))
                        .min_w(px(0.0))
                    },
                )))
                .child(
                    style::icon_action("refresh-cw")
                        .accessibility_label(move || Some(tr(MessageId::ShellReconnect).into()))
                        .disabled(move || reconnect_unavailable || composing.get())
                        .on_press(move || reconnect.reconnect()),
                ),
        )
        .child(
            style::label_action("settings-2")
                .w_full()
                .accessibility_label(move || Some(tr(MessageId::SettingsTitle).into()))
                .disabled(move || composing.get())
                .on_press(move || {
                    if !composing.get() {
                        settings_open.set(true);
                    }
                })
                .child(text(move || tr(MessageId::SettingsTitle))),
        )
}

fn label(row: &Row, copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>) -> String {
    if let Some(diagnostic) = row.diagnostic {
        return format!("{} — {diagnostic}", row.title);
    }
    let id = match row.target {
        Target::Project(_) if row.expanded => MessageId::ShellCollapseProject,
        Target::Project(_) => MessageId::ShellExpandProject,
        Target::Workspace(_, _) => MessageId::ShellSelectWorkspace,
    };
    copy.with(|i18n| {
        i18n.borrow_mut()
            .tr(id, &[("title", UiValue::Text(row.title.clone()))])
    })
}
