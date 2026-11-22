//! Retained, Backend-scoped workspace navigation over the shared disclosure owner.
mod archive;
mod binding;
mod model;
mod presentation;
mod reorder;
mod summary;
#[cfg(test)]
mod tests;

/// Drive the same row binding as the mounted sidebar with a real daemon snapshot.
#[cfg(test)]
pub(crate) fn assert_background_activity_row(
    snapshot: crate::runtime::snapshot::Snapshot,
    key: &octarium_api::WorkspaceKey,
    active: bool,
) {
    let model = snapshot.into();
    let mut binding = binding::Binding::default();
    for mode in [binding::Mode::Projects, binding::Mode::Activity] {
        let rows = binding.rows(&model, mode);
        let row = rows
            .iter()
            .find(|row| matches!(&row.target, binding::Target::Workspace(_, k) if k == key))
            .expect("background workspace in sidebar");
        assert!(!row.selected);
        assert!(row.summary.as_ref().is_some_and(|s| s.activity
            == if active {
                summary::Activity::Active
            } else {
                summary::Activity::Attention
            }));
    }
}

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
        sidebar::binding::{Binding, Mode, Row, Target},
    },
    window::ViewState,
};

/// Retained workspace sidebar: a project tree or activity-grouped list,
/// plus connection and settings controls.
pub(crate) fn navigation(
    state: ViewState,
    layout: Layout,
    settings_open: Signal<bool>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let model = state.model;
    let page = state.page;
    let in_draft = move || page.with(|page| *page == crate::nsh::window::Page::LocalDraft);
    let footer = footer(state.clone(), settings_open, copy);
    let handle = layout.drawer_handle(
        octarium_ui_surface::drawer::resize::DrawerSide::Left,
        state.clone(),
        copy,
    );
    let binding = Rc::new(RefCell::new(Binding::default()));
    let disclosure_revision = signal(0_u64);
    let mode = signal(Mode::Projects);
    let projection = binding.clone();
    let targets = reorder::Targets::default();
    let store = state.presentation.clone();
    let rows = computed(move || {
        disclosure_revision.get();
        model.with(|model| {
            projection
                .borrow_mut()
                .ordered_rows(model, mode.get(), store.get())
        })
    });
    let empty = computed(move || rows.get().is_empty());
    let has_projects = computed(move || model.with(|model| !model.projects.is_empty()));
    let connected = computed(move || model.with(|model| model.connected));
    // "No projects" is a fact only once this connection's registry arrived.
    let registry_read = computed(move || {
        model.with(|model| model.connected && model.registry_request == Some(model.request))
    });
    let add_unavailable = state.connection.is_none();
    let composing = state.composition_blocked();
    let adding_blocked = computed(move || add_unavailable || !connected.get() || composing.get());
    let (heading_add, empty_add) = (state.clone(), state.clone());
    let open_draft = state.clone();
    let tr = move |id: MessageId| copy.with(|i18n| i18n.borrow_mut().tr(id, &[]));
    let compact = layout.compact;
    let width = layout.navigation_width;
    let visible = layout.navigation_visible;
    let overlay_open = layout.navigation_overlay_open;
    view()
        .element_ref(&octarium_ui_theme::occlusion::region(move || {
            compact.get() && visible.get()
        }))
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
                .gap(px(4.0))
                .h(px(dimension::PANE_HEADER))
                .flex_shrink_0()
                .pl(px(dimension::SIDEBAR_HEADING_INSET_LEFT))
                .pr(px(dimension::SIDEBAR_HEADING_INSET_RIGHT))
                .child(view().flex_1().min_w(px(0.0)).child(dynamic(move || {
                    style::sidebar_heading_text(tr(MessageId::NavigatorWorkspaces))
                })))
                .child(presentation::view_switcher(mode, copy))
                .child(
                    view()
                        .tooltip(presentation::hint(move || {
                            tr(MessageId::NavigatorAddProjectFolder)
                        }))
                        .child(
                            style::icon_action("folder-plus")
                                .disabled_style(|s| {
                                    s.opacity(move || {
                                        style::availability_opacity(
                                            add_unavailable || !connected.get(),
                                            1.0,
                                        )
                                    })
                                })
                                .accessibility_label(move || {
                                    Some(tr(MessageId::NavigatorAddProjectFolder).into())
                                })
                                .disabled(move || adding_blocked.get())
                                .on_press(move || {
                                    heading_add.add_project(
                                        tr(MessageId::NavigatorAddProjectFolder),
                                        tr(MessageId::NavigatorAddProject),
                                        overlay_open,
                                    )
                                }),
                        ),
                ),
        )
        .child(
            view()
                .px(px(dimension::SIDEBAR_HEADING_INSET_RIGHT))
                .pb(px(dimension::SIDEBAR_ROW_INSET_Y))
                .child(
                    style::label_action("plus")
                        .disabled_style(|s| s.opacity(1.0))
                        .w_full()
                        .accessibility_label(move || Some(tr(MessageId::WorkspaceDraftOpen).into()))
                        .disabled(move || composing.get())
                        .selected(in_draft)
                        .selected_style(|s| {
                            s.bg(style::color(ColorRole::Hover))
                                .text_color(style::color(ColorRole::Accent))
                        })
                        .on_press(move || {
                            if open_draft.open_draft(None) {
                                overlay_open.set(false);
                            }
                        })
                        .child(text(move || tr(MessageId::WorkspaceDraftOpen))),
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
                    } else if connected.get() && has_projects.get() {
                        // An empty activity list is not an empty project registry.
                        style::empty_state("list", &tr(MessageId::NavigatorNoWorkspaces), "")
                            .into_element()
                    } else if connected.get() {
                        let add = add.clone();
                        style::empty_state(
                            "folder",
                            &tr(MessageId::NavigatorNoProjects),
                            &tr(MessageId::NavigatorEmptyProjects),
                        )
                        .child(
                            style::label_action("plus")
                                .disabled_style(|s| {
                                    s.opacity(move || {
                                        style::availability_opacity(
                                            add_unavailable || !connected.get(),
                                            1.0,
                                        )
                                    })
                                })
                                .accessibility_label(move || {
                                    Some(tr(MessageId::NavigatorAddProjectFolder).into())
                                })
                                .disabled(move || adding_blocked.get())
                                .on_press(move || {
                                    add.add_project(
                                        tr(MessageId::NavigatorAddProjectFolder),
                                        tr(MessageId::NavigatorAddProject),
                                        overlay_open,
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
                        let placeholder = matches!(captured.target, Target::NewWorkspace(_));
                        let select = state.clone();
                        let guarded = state.clone();
                        let workspace_layout = layout.clone();
                        let binding = binding.clone();
                        let trigger = element_ref();
                        let row_button = button()
                            .element_ref(&trigger)
                            .w_full()
                            .min_w(px(0.0))
                            .min_h(px(dimension::WORKSPACE_ROW_MIN))
                            .flex_col()
                            .items_start()
                            .gap(px(3.0))
                            .py(px(dimension::SIDEBAR_ROW_INSET_Y))
                            .pr(px(dimension::SIDEBAR_ROW_INSET_X))
                            .pl(move || {
                                px(if !project && mode.get() == Mode::Projects {
                                    dimension::WORKSPACE_INDENT
                                } else {
                                    dimension::SIDEBAR_ROW_INSET_X
                                })
                            })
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
                            .focus_visible(|s| {
                                s.outline(px(dimension::BORDER))
                                    .outline_color(style::color(ColorRole::Focus))
                                    .outline_offset(px(0.0))
                            })
                            // Admission remains guarded without dimming navigation facts.
                            .disabled_style(|s| s.opacity(1.0))
                            .selected(move || !in_draft() && row.get().selected)
                            .selected_style(|s| {
                                s.bg(style::color(ColorRole::Hover))
                                    .text_color(style::color(ColorRole::Text))
                                    .font_weight(weight::EMPHASIS)
                                    .border_color(style::color(ColorRole::Accent))
                            })
                            .accessibility_label(move || Some(label(&row.get(), copy).into()))
                            .disabled(move || {
                                row.get().diagnostic.is_some()
                                    || !model.with(|model| model.connected)
                                    || guarded.navigation_blocked()
                            })
                            .on_press(move || {
                                // Rehydrate from CURRENT facts before interpreting a queued
                                // callback, including service epoch and exact parent/key.
                                if select.navigation_blocked()
                                    || matches!(&captured.target, Target::Workspace(_, key) if select.is_current_workspace(key))
                                {
                                    return;
                                }
                                let eligible = model.with(|model| {
                                    model.connected
                                        && model.registry_service == captured.service
                                        && model.request == captured.request
                                        && model.registry_request == Some(captured.request)
                                        && binding
                                            .borrow_mut()
                                            .rows(model, mode.get_untracked())
                                            .iter()
                                            .any(|current| {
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
                                    Target::NewWorkspace(project) => {
                                        if let Some(service) = captured.service.clone()
                                            && select.open_draft(Some((
                                                captured.request,
                                                service,
                                                project.clone(),
                                            )))
                                        {
                                            overlay_open.set(false);
                                        }
                                    }
                                    Target::Workspace(_, key) => {
                                        select.select_workspace(key.clone());
                                        workspace_layout.open_session(&select);
                                    }
                                }
                            })
                            .child(if placeholder {
                                presentation::new_workspace(copy).into_element()
                            } else {
                                presentation::row_content(row, project, copy).into_element()
                            })
                            .child(when(
                                move || row.get().diagnostic.is_some(),
                                move || {
                                    text(move || row.get().diagnostic.unwrap_or_default())
                                        .modern_secondary()
                                },
                            ));
                        let row_button = targets.trigger(
                            state.clone(),
                            row,
                            mode,
                            rows,
                            disclosure_revision,
                            trigger.clone(),
                            row_button,
                        );
                        let row_button = rename_menu(state.clone(), row, trigger, row_button, copy);
                        view()
                            .flex_col()
                            .w_full()
                            .accessibility_state(move || AccessibilityState {
                                expanded: project.then(|| row.get().expanded),
                                ..AccessibilityState::default()
                            })
                            .child(when(
                                move || row.with(|row| row.section_start),
                                move || presentation::section_heading(row, copy),
                            ))
                            .child(row_button)
                    },
                )),
        )
        .child(footer)
        .child(handle)
}

// Context-menu handlers retain this exact row identity; opening never selects it.
fn rename_menu(
    state: ViewState,
    row: ReadSignal<Row>,
    trigger: ElementRef,
    button: impl IntoElement,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let guarded = state.clone();
    let archive_state = state.clone();
    octarium_ui_theme::occlusion::context_menu(|_| {})
        .disabled(move || {
            !row_can_rename(&guarded, &row.get()) && !archive::can_archive(&guarded, &row.get())
        })
        .popup_style(|s| s.modern_overlay_card())
        .trigger(button)
        .child(when(|| true, octarium_ui_theme::occlusion::modal))
        .child(when(
            move || matches!(row.get().target, Target::Workspace(..)),
            move || {
                let enabled = archive_state.clone();
                let archive_state = archive_state.clone();
                dynamic(move || {
                    let enabled = enabled.clone();
                    let archive_state = archive_state.clone();
                    octarium_ui_surface::menu::action(
                        "inbox",
                        copy.with(|i| i.borrow_mut().tr(MessageId::NavigatorArchiveWorkspace, &[])),
                    )
                    .disabled(move || !archive::can_archive(&enabled, &row.get()))
                    .on_select(move || archive::archive(&archive_state, &row.get_untracked()))
                })
            },
        ))
        .child(dynamic(move || {
            let guarded = state.clone();
            let select = state.clone();
            octarium_ui_surface::menu::action(
                "pencil",
                copy.with(|i| i.borrow_mut().tr(MessageId::NavigatorRenameOpen, &[])),
            )
            .disabled(move || !row_can_rename(&guarded, &row.get()))
            .on_select(move || {
                let captured = row.get_untracked();
                if !row_can_rename(&select, &captured) {
                    return;
                }
                match captured.target {
                    Target::Project(project) => {
                        if let Some(capture) = select.project_rename_capture(
                            captured.request,
                            captured.service,
                            &project,
                            &captured.title,
                        ) {
                            select.rename_project(capture, trigger);
                        }
                    }
                    Target::Workspace(_, key) => {
                        select.rename_workspace(captured.request, captured.service, key, trigger)
                    }
                    Target::NewWorkspace(_) => {}
                }
            })
        }))
}

fn row_can_rename(state: &ViewState, row: &Row) -> bool {
    if row.diagnostic.is_some() || row.occurrence != 0 {
        return false;
    }
    if let Target::Project(project) = &row.target {
        return state
            .project_rename_capture(row.request, row.service.clone(), project, &row.title)
            .is_some();
    }
    let Target::Workspace(project, key) = &row.target else {
        return false;
    };
    state.can_rename_workspace(row.request, &row.service, key)
        && state.model.with(|model| {
            model
                .workspaces
                .iter()
                .any(|current| &current.key == key && &current.project_id == project)
        })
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
    let archive_manager = archive::manager(state.clone(), copy);
    let reconnect = state;
    let hostname = move || {
        model
            .with(|m| m.server_hostname.clone())
            .unwrap_or_else(|| tr(MessageId::CoreUnavailable))
    };
    view()
        .flex_col()
        .flex_none()
        .gap(px(dimension::SIDEBAR_FOOTER_INSET_Y))
        .border_t(px(dimension::BORDER))
        .border_color(style::color(ColorRole::InputBorder))
        .px(px(dimension::SIDEBAR_FOOTER_INSET_X))
        .py(px(dimension::SIDEBAR_FOOTER_INSET_Y))
        .child(
            view()
                .flex_row()
                .items_center()
                .min_w(px(0.0))
                .gap(px(dimension::SIDEBAR_ROW_GAP))
                .pl(px(dimension::SIDEBAR_ROW_INSET_X))
                .text_color(style::color(ColorRole::Quiet))
                .child(style::icon("server"))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .tooltip(presentation::hint(hostname))
                        .child(
                            text(hostname)
                                .modern_type(typography::SIDEBAR_FOOTER)
                                .truncate(),
                        ),
                )
                .child(
                    view()
                        .tooltip(presentation::hint(move || tr(MessageId::ShellReconnect)))
                        .child(
                            style::icon_action("refresh-cw")
                                .disabled_style(|s| {
                                    s.opacity(style::availability_opacity(
                                        reconnect_unavailable,
                                        1.0,
                                    ))
                                })
                                .accessibility_label(move || {
                                    Some(tr(MessageId::ShellReconnect).into())
                                })
                                .disabled(move || reconnect_unavailable || composing.get())
                                .on_press(move || reconnect.reconnect()),
                        ),
                ),
        )
        .child(archive_manager)
        .child(when(
            move || {
                model.with(|m| {
                    !matches!(
                        m.status,
                        crate::nsh::window::model::Status::Observing
                            | crate::nsh::window::model::Status::OpeningWorkspace
                    )
                })
            },
            move || {
                view().px(px(dimension::SIDEBAR_ROW_INSET_X)).child(
                    text(move || {
                        let status = model.with(|model| model.status.text(model.sessions.len()));
                        copy.with(|i18n| i18n.borrow_mut().render(&status))
                    })
                    .modern_type(typography::SIDEBAR_FOOTER)
                    .text_color(style::color(ColorRole::Quiet)),
                )
            },
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(dimension::SIDEBAR_ROW_GAP))
                .child(
                    view()
                        .tooltip(presentation::hint(move || tr(MessageId::SettingsTitle)))
                        .child(
                            style::icon_action("settings-2")
                                .disabled_style(|s| s.opacity(1.0))
                                .bg(style::color(ColorRole::Inset))
                                .accessibility_label(move || {
                                    Some(tr(MessageId::SettingsTitle).into())
                                })
                                .disabled(move || composing.get())
                                .on_press(move || {
                                    if !composing.get() {
                                        settings_open.set(true);
                                    }
                                }),
                        ),
                ),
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
        Target::NewWorkspace(_) => {
            return copy.with(|i18n| {
                let action = i18n.borrow_mut().tr(MessageId::WorkspaceDraftOpen, &[]);
                format!("{action} — {}", row.title)
            });
        }
    };
    copy.with(|i18n| {
        i18n.borrow_mut()
            .tr(id, &[("title", UiValue::Text(row.title.clone()))])
    })
}
