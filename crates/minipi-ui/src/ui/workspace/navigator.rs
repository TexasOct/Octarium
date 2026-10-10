//! Project and workspace navigation controls.

use crate::workspaces::registry::ProjectIdExt as _;
use gpui_kit::StatefulInteractiveElement as _;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{IconName, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, Div, InteractiveElement as _, ParentElement as _, Styled as _,
    Window, div,
};

use crate::domain::workspace::{ProjectId, ProjectMetadata, WorkspaceId};
use crate::i18n::message::{MessageId, UiText, UiValue};
use crate::persistence::MetadataValidationError;
use crate::theme::{self, MaterialTokens};

use crate::ui::app::AppView;
use crate::ui::workspace::switch::{RenameTarget, RowRename};

/// A navigator frame's ordered rows, snapshotted from the registry before the
/// loop.
///
/// The loop bodies call `&self` helpers and register `cx.listener` closures, so
/// the registry cannot stay borrowed for the duration. Copying just the fields
/// the rows read avoids deep-copying every project, workspace and session list
/// on each frame.
struct NavigatorProjectRow {
    id: ProjectId,
    display_name: String,
    workspaces: Vec<NavigatorWorkspaceRow>,
}

struct NavigatorWorkspaceRow {
    id: WorkspaceId,
    name: String,
}

impl AppView {
    pub(in crate::ui) fn render_workspace_navigator(&mut self, cx: &mut Context<Self>) -> Div {
        let tokens = MaterialTokens::current(cx);
        let (projects, has_ordered_projects, active_workspace) = {
            let metadata = &self.saved.metadata;
            let projects = metadata
                .project_order
                .iter()
                .filter_map(|project_id| {
                    let project = metadata.projects.get(project_id)?;
                    let workspaces = metadata
                        .workspace_order
                        .iter()
                        .filter_map(|workspace_id| {
                            let workset = metadata.workspaces.get(workspace_id)?;
                            (workset.project_id == *project_id).then(|| NavigatorWorkspaceRow {
                                id: workspace_id.clone(),
                                name: workset.name.clone(),
                            })
                        })
                        .collect();
                    Some(NavigatorProjectRow {
                        id: project.id.clone(),
                        display_name: project.display_name.clone(),
                        workspaces,
                    })
                })
                .collect::<Vec<_>>();
            (
                projects,
                !metadata.project_order.is_empty(),
                metadata.active_workspace.clone(),
            )
        };
        let root_available = self.workspace.workspace_root.is_some();
        let projects_label = self.locale.i18n.tr(MessageId::NavigatorProjects, &[]);
        let add_project_label = self.locale.i18n.tr(MessageId::NavigatorAddProject, &[]);
        let new_workspace_label = self.locale.i18n.tr(MessageId::NavigatorNewWorkspace, &[]);
        let project_options_label = self.locale.i18n.tr(MessageId::NavigatorProjectOptions, &[]);
        let workspace_options_label = self
            .locale
            .i18n
            .tr(MessageId::NavigatorWorkspaceOptions, &[]);
        let rename_label = self.locale.i18n.tr(MessageId::NavigatorRename, &[]);
        let remove_project_label = self.locale.i18n.tr(MessageId::NavigatorRemoveProject, &[]);
        let remove_workspace_label = self
            .locale
            .i18n
            .tr(MessageId::NavigatorRemoveWorkspace, &[]);
        let save_label = self.locale.i18n.tr(MessageId::NavigatorSave, &[]);
        let cancel_label = self.locale.i18n.tr(MessageId::NavigatorCancel, &[]);
        let mut list = div()
            .size_full()
            .v_flex()
            .min_h_0()
            .bg(tokens.outer_canvas)
            .text_color(tokens.on_surface)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::SM)
                    .child(projects_label)
                    .child(
                        Button::new("add-project")
                            .ghost()
                            .compact()
                            .icon(IconName::Plus)
                            .tooltip(add_project_label.clone())
                            .accessibility_label(add_project_label)
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.choose_project_directory(window, cx);
                            })),
                    ),
            );
        for project in &projects {
            let project_edit = self.workspace.rename.as_ref().filter(
                |edit| matches!(&edit.target, RenameTarget::Project(id) if id == &project.id),
            );
            let project_menu_id = project.id.clone();
            let project_rename_label = rename_label.clone();
            let project_remove_label = remove_project_label.clone();
            list = list.child(
                div()
                    .id(format!("project-row-{}", project.id.as_str()))
                    .h_flex()
                    .items_center()
                    .min_w_0()
                    .gap(theme::spacing::XS)
                    .mx(theme::spacing::XS)
                    .px(theme::spacing::MD)
                    .py(theme::spacing::SM)
                    .rounded(theme::shape::ROW)
                    .bg(tokens.surface_container_low)
                    .font_semibold()
                    .text_color(tokens.primary)
                    .when_some(project_edit, |row, edit| {
                        row.child(self.rename_input(
                            edit,
                            format!("rename-project-{}", project.id.as_str()),
                            rename_label.clone(),
                            cx,
                        ))
                    })
                    .when(project_edit.is_none(), |row| {
                        row.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(project.display_name.clone()),
                        )
                    })
                    .child(
                        div()
                            .h_flex()
                            .flex_shrink_0()
                            .gap(theme::spacing::XS)
                            .when_some(project_edit, |actions, _| {
                                actions.child(self.rename_actions(
                                    save_label.clone(),
                                    cancel_label.clone(),
                                    cx,
                                ))
                            })
                            .when(project_edit.is_none(), |actions| {
                                actions.child(
                                    Button::new(format!("new-workspace-{}", project.id.as_str()))
                                        .ghost()
                                        .compact()
                                        .icon(IconName::Plus)
                                        .tooltip(new_workspace_label.clone())
                                        .accessibility_label(new_workspace_label.clone())
                                        .on_click(cx.listener({
                                            let id = project.id.clone();
                                            move |view, _, _, cx| view.create_workspace(&id, cx)
                                        })),
                                )
                            })
                            .when(project_edit.is_none(), |actions| {
                                actions.child(
                                    Button::new(format!("project-menu-{}", project.id.as_str()))
                                        .ghost()
                                        .compact()
                                        .icon(IconName::Ellipsis)
                                        .tooltip(project_options_label.clone())
                                        .accessibility_label(project_options_label.clone())
                                        .dropdown_menu({
                                            let weak = cx.weak_entity();
                                            move |menu, _, _| {
                                                let id = project_menu_id.clone();
                                                let remove_id = project_menu_id.clone();
                                                let remove_label = project_remove_label.clone();
                                                let rename_label = project_rename_label.clone();
                                                let rename_weak = weak.clone();
                                                let remove_weak = weak.clone();
                                                menu.item(
                                                    PopupMenuItem::new(rename_label.clone())
                                                        .on_click(move |_, window, cx| {
                                                            let _ = rename_weak.update(
                                                                cx,
                                                                |view, cx| {
                                                                    view.begin_project_rename(
                                                                        &id, window, cx,
                                                                    )
                                                                },
                                                            );
                                                        }),
                                                )
                                                .item(PopupMenuItem::separator())
                                                .item(PopupMenuItem::new(remove_label).on_click(
                                                    move |_, window, cx| {
                                                        let _ =
                                                            remove_weak.update(cx, |view, cx| {
                                                                view.confirm_project_removal(
                                                                    &remove_id, window, cx,
                                                                )
                                                            });
                                                    },
                                                ))
                                            }
                                        }),
                                )
                            }),
                    ),
            );
            let rename_error = project_edit
                .and_then(|edit| edit.error.as_ref())
                .map(|error| self.locale.i18n.render(error));
            if let Some(error) = rename_error {
                list = list.child(
                    div()
                        .id("rename-project-error")
                        .px(theme::spacing::MD)
                        .text_color(tokens.error)
                        .child(error),
                );
            }
            for workspace in &project.workspaces {
                let active = active_workspace.as_ref() == Some(&workspace.id);
                let unavailable = active && !root_available;
                let id = workspace.id.clone();
                let workspace_rename_label = rename_label.clone();
                let workspace_remove_label = remove_workspace_label.clone();
                let workspace_edit = self.workspace.rename.as_ref().filter(|edit| {
                    matches!(&edit.target, RenameTarget::Workspace(id) if id == &workspace.id)
                });
                list = list.child(
                    div()
                        .id(workspace.id.as_str().to_owned())
                        .h_flex()
                        .items_center()
                        .gap(theme::spacing::SM)
                        .pl(theme::spacing::LG)
                        .pr(theme::spacing::MD)
                        .py(theme::spacing::SM)
                        .rounded(theme::shape::ROW)
                        .mx(theme::spacing::XS)
                        .bg(if active {
                            tokens.primary_container
                        } else {
                            tokens.outer_canvas
                        })
                        .text_color(if active {
                            tokens.on_primary_container
                        } else {
                            tokens.on_surface
                        })
                        .when(workspace_edit.is_none(), |row| {
                            row.cursor_pointer().on_click(cx.listener(
                                move |view, _, window, cx| {
                                    view.request_workspace_switch(id.clone(), window, cx);
                                },
                            ))
                        })
                        .when_some(workspace_edit, |row, edit| {
                            row.child(self.rename_input(
                                edit,
                                format!("rename-workspace-{}", workspace.id.as_str()),
                                rename_label.clone(),
                                cx,
                            ))
                        })
                        .when(workspace_edit.is_none(), |row| {
                            row.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(workspace.name.clone()),
                            )
                        })
                        .when(unavailable && workspace_edit.is_none(), |row| {
                            row.child("Unavailable")
                        })
                        .when(unavailable && workspace_edit.is_none(), |row| {
                            row.child(
                                Button::new(format!("retry-workspace-{}", workspace.id.as_str()))
                                    .ghost()
                                    .compact()
                                    .label("Retry")
                                    .on_click(cx.listener({
                                        let id = workspace.id.clone();
                                        move |view, _, window, cx| {
                                            view.request_workspace_switch(id.clone(), window, cx)
                                        }
                                    })),
                            )
                        })
                        .when_some(workspace_edit, |row, _| {
                            row.child(self.rename_actions(
                                save_label.clone(),
                                cancel_label.clone(),
                                cx,
                            ))
                        })
                        .when(workspace_edit.is_none(), |row| {
                            row.child(
                                Button::new(format!("workspace-menu-{}", workspace.id.as_str()))
                                    .ghost()
                                    .compact()
                                    .icon(IconName::Ellipsis)
                                    .tooltip(workspace_options_label.clone())
                                    .accessibility_label(workspace_options_label.clone())
                                    .dropdown_menu({
                                        let menu_workspace_id = workspace.id.clone();
                                        let weak = cx.weak_entity();
                                        move |menu, _, _| {
                                            let rename_id = menu_workspace_id.clone();
                                            let remove_id = menu_workspace_id.clone();
                                            let remove_label = workspace_remove_label.clone();
                                            let rename_label = workspace_rename_label.clone();
                                            let rename_weak = weak.clone();
                                            let remove_weak = weak.clone();
                                            menu.item(
                                                PopupMenuItem::new(rename_label.clone()).on_click(
                                                    move |_, window, cx| {
                                                        let id = rename_id.clone();
                                                        let _ =
                                                            rename_weak.update(cx, |view, cx| {
                                                                view.begin_workspace_rename(
                                                                    &id, window, cx,
                                                                )
                                                            });
                                                    },
                                                ),
                                            )
                                            .item(PopupMenuItem::separator())
                                            .item(
                                                PopupMenuItem::new(remove_label).on_click(
                                                    move |_, _, cx| {
                                                        let _ =
                                                            remove_weak.update(cx, |view, cx| {
                                                                view.remove_workspace(
                                                                    &remove_id, cx,
                                                                )
                                                            });
                                                    },
                                                ),
                                            )
                                        }
                                    }),
                            )
                        }),
                );
                let rename_error = workspace_edit
                    .and_then(|edit| edit.error.as_ref())
                    .map(|error| self.locale.i18n.render(error));
                if let Some(error) = rename_error {
                    list = list.child(
                        div()
                            .id("rename-workspace-error")
                            .px(theme::spacing::MD)
                            .text_color(tokens.error)
                            .child(error),
                    );
                }
            }
        }
        if !has_ordered_projects {
            list = list.child(
                div()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::LG)
                    .text_color(tokens.on_surface_variant)
                    .child(self.locale.i18n.tr(MessageId::NavigatorEmptyProjects, &[])),
            );
        }
        if active_workspace.is_none() {
            list = list.child(
                div()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::SM)
                    .text_color(tokens.on_surface_variant)
                    .child(self.locale.i18n.tr(MessageId::NavigatorNoWorkspace, &[])),
            );
        }
        list
    }

    pub(in crate::ui) fn choose_project_directory(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let receiver = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                self.locale
                    .i18n
                    .tr(MessageId::NavigatorAddProject, &[])
                    .into(),
            ),
        });
        let weak = cx.weak_entity();
        cx.spawn_in(window, async move |_, cx| {
            let selected = match receiver.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => None,
                Ok(Err(error)) => {
                    let message = error.to_string();
                    let _ = weak.update(cx, |view, cx| {
                        view.shell
                            .push_banner(format!("Could not choose project folder: {message}"));
                        cx.notify();
                    });
                    return;
                }
                Err(_) => return,
            };
            let Some(path) = selected else { return };
            let validation = cx
                .background_executor()
                .spawn(async move { validate_project_directory(path) })
                .await;
            let _ = weak.update_in(cx, |view, window, cx| {
                match validation {
                    Ok(project) => {
                        let duplicate = view.saved.metadata.projects.contains_key(&project.id);
                        let mut candidate = view.saved.metadata.clone();
                        match candidate.register_project(project) {
                            Ok(workspace_id) => match view.schedule_candidate_metadata(candidate) {
                                Ok(()) => {
                                    if duplicate {
                                        view.shell
                                            .push_banner("Project already registered".to_owned());
                                    }
                                    view.request_workspace_switch(workspace_id, window, cx);
                                }
                                Err(error) => view
                                    .shell
                                    .push_banner(format!("Could not save project: {error}")),
                            },
                            Err(error) => view
                                .shell
                                .push_banner(format!("Could not add project: {error}")),
                        }
                    }
                    Err(error) => view
                        .shell
                        .push_banner(format!("Could not add project folder: {error}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn create_workspace(
        &mut self,
        project_id: &ProjectId,
        cx: &mut Context<Self>,
    ) {
        let mut candidate = self.saved.metadata.clone();
        let name = format!("Workspace {}", candidate.workspace_order.len() + 1);
        match candidate.create_workspace(project_id, name) {
            Ok(_) => {
                if let Err(error) = self.schedule_candidate_metadata(candidate) {
                    self.shell
                        .push_banner(format!("Could not create workspace: {error}"));
                }
            }
            Err(error) => self
                .shell
                .push_banner(format!("Could not create workspace: {error}")),
        }
        cx.notify();
    }

    fn rename_input(
        &self,
        edit: &RowRename,
        id: String,
        label: String,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .capture_key_down(cx.listener(|view, event: &gpui_kit::KeyDownEvent, _, cx| {
                if event.keystroke.key.eq_ignore_ascii_case("escape") {
                    view.cancel_row_rename(cx);
                }
            }))
            .child(Input::new(&edit.input).id(id).aria_label(label))
    }

    fn rename_actions(&self, save: String, cancel: String, cx: &mut Context<Self>) -> Div {
        div()
            .h_flex()
            .flex_shrink_0()
            .gap(theme::spacing::XS)
            .child(
                Button::new("save-row-rename")
                    .primary()
                    .compact()
                    .label(save)
                    .on_click(cx.listener(|view, _, _, cx| view.submit_row_rename(cx))),
            )
            .child(
                Button::new("cancel-row-rename")
                    .ghost()
                    .compact()
                    .label(cancel)
                    .on_click(cx.listener(|view, _, _, cx| view.cancel_row_rename(cx))),
            )
    }

    fn begin_row_rename(
        &mut self,
        target: RenameTarget,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let enter = cx.subscribe(
            &input,
            |view, _, event: &gpui_kit::component::input::InputEvent, cx| {
                if matches!(
                    event,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                ) {
                    view.submit_row_rename(cx);
                }
            },
        );
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.workspace.rename = Some(RowRename {
            target,
            input,
            error: None,
            _enter: enter,
        });
        self.shell.clear_banner();
        cx.notify();
    }

    pub(in crate::ui) fn begin_project_rename(
        &mut self,
        id: &ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(project) = self.saved.metadata.projects.get(id) {
            self.begin_row_rename(
                RenameTarget::Project(id.clone()),
                project.display_name.clone(),
                window,
                cx,
            );
        }
    }

    pub(in crate::ui) fn begin_workspace_rename(
        &mut self,
        id: &WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(workspace) = self.saved.metadata.workspaces.get(id) {
            self.begin_row_rename(
                RenameTarget::Workspace(id.clone()),
                workspace.name.clone(),
                window,
                cx,
            );
        }
    }

    fn cancel_row_rename(&mut self, cx: &mut Context<Self>) {
        self.workspace.rename = None;
        cx.notify();
    }

    fn submit_row_rename(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.workspace.rename.as_ref() else {
            return;
        };
        let target = edit.target.clone();
        let name = edit.input.read(cx).value().to_string();
        let mut candidate = self.saved.metadata.clone();
        let result = match target {
            RenameTarget::Project(id) => {
                let description = candidate
                    .projects
                    .get(&id)
                    .and_then(|project| project.description.clone());
                candidate.update_project(&id, name, description)
            }
            RenameTarget::Workspace(id) => candidate.rename_workspace(&id, name),
        };
        let result = result
            .map_err(|error| match error {
                MetadataValidationError::DuplicateWorkspaceName => {
                    UiText::message(MessageId::NavigatorRenameDuplicate)
                }
                MetadataValidationError::InvalidWorkspace(_)
                | MetadataValidationError::InvalidProject => {
                    UiText::message(MessageId::NavigatorRenameInvalid)
                }
                other => UiText::message(MessageId::NavigatorRenameFailed)
                    .with_arg("reason", UiValue::Text(other.to_string())),
            })
            .and_then(|_| {
                self.schedule_candidate_metadata(candidate)
                    .map_err(|reason| {
                        UiText::message(MessageId::NavigatorRenameFailed)
                            .with_arg("reason", UiValue::Text(reason))
                    })
            });
        match result {
            Ok(()) => {
                self.workspace.rename = None;
                self.shell.clear_banner();
            }
            Err(error) => {
                if let Some(edit) = self.workspace.rename.as_mut() {
                    edit.error = Some(error);
                }
            }
        }
        cx.notify();
    }

    pub(in crate::ui) fn remove_workspace(&mut self, id: &WorkspaceId, cx: &mut Context<Self>) {
        if self.saved.metadata.active_workspace.as_ref() == Some(id)
            && (self.workspace.workspace_root.is_some()
                || self.workspace.workspace_dock.is_some()
                || self.file_ui.files_surface.is_some()
                || self.session_ui.sessions.is_some()
                || self.workspace.workspace_switch_state.is_some())
        {
            self.shell
                .push_banner("Switch to another workspace before removing this one".into());
            cx.notify();
            return;
        }
        let mut candidate = self.saved.metadata.clone();
        match candidate
            .remove_workspace(id)
            .map_err(|error| error.to_string())
            .and_then(|_| self.schedule_candidate_metadata(candidate))
        {
            Ok(()) => self.shell.clear_banner(),
            Err(error) => self
                .shell
                .push_banner(format!("Could not remove workspace: {error}")),
        }
        cx.notify();
    }

    pub(in crate::ui) fn confirm_project_removal(
        &mut self,
        id: &ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.saved.metadata.projects.get(id) else {
            return;
        };
        let project_name = project.display_name.clone();
        let id = id.clone();
        let weak = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, cx| {
            let locale = weak
                .upgrade()
                .map(|view| view.read(cx).locale.resolved_locale())
                .unwrap_or(crate::domain::settings::locale::SupportedLocale::EnUs);
            let mut i18n = crate::i18n::I18n::new(locale);
            let title = i18n.tr(MessageId::NavigatorRemoveProject, &[]);
            let description = i18n.tr(
                MessageId::NavigatorRemoveProjectConfirm,
                &[("project", UiValue::Text(project_name.clone()))],
            );
            let cancel = i18n.tr(MessageId::NavigatorCancel, &[]);
            let id = id.clone();
            let weak = weak.clone();
            dialog
                .title(title.clone())
                .description(description)
                .confirm()
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(title)
                        .cancel_text(cancel)
                        .show_cancel(true),
                )
                .on_ok(move |_, window, cx| {
                    weak.update(cx, |view, cx| view.remove_project(&id, window, cx))
                        .unwrap_or(false)
                })
        });
    }

    pub(in crate::ui) fn remove_project(
        &mut self,
        id: &ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.workspace.workspace_switch_state.is_some()
            || self.workspace.pending_workspace_switch.is_some()
            || self.workspace.pending_project_removal.is_some()
            || self.is_closing()
        {
            self.shell
                .push_banner("Finish or cancel the current workspace operation first".into());
            cx.notify();
            return false;
        }
        if !self.saved.metadata.projects.contains_key(id) {
            return false;
        }
        // An already queued startup result must not restore a removed registry entry.
        self.saved.startup_metadata_request = None;
        if self
            .saved
            .metadata
            .active_workspace
            .as_ref()
            .is_some_and(|active| {
                self.saved
                    .metadata
                    .workspaces
                    .get(active)
                    .is_some_and(|workspace| &workspace.project_id == id)
            })
            && (self.workspace.workspace_root.is_some()
                || self.workspace.workspace_dock.is_some()
                || self.file_ui.files_surface.is_some()
                || self.session_ui.sessions.is_some())
        {
            self.workspace.pending_project_removal = Some(id.clone());
            self.workspace.workspace_switch_generation =
                self.workspace.workspace_switch_generation.wrapping_add(1);
            self.workspace.workspace_switch_state =
                Some(crate::ui::workspace::switch::WorkspaceSwitchState {
                    token: self.workspace.workspace_switch_generation,
                    phase: crate::workspaces::switch::WorkspaceSwitchPhase::Preparing,
                    target_mount: None,
                    sessions: Vec::new(),
                    decision: None,
                    outgoing: None,
                    captured: Vec::new(),
                    capture_started: false,
                });
            self.confirm_workspace_switch(window, cx);
            return true;
        }
        let mut candidate = self.saved.metadata.clone();
        let success = match candidate
            .remove_project_with_workspaces(id)
            .map_err(|error| error.to_string())
            .and_then(|_| self.schedule_candidate_metadata(candidate))
        {
            Ok(()) => {
                self.shell.clear_banner();
                true
            }
            Err(error) => {
                self.shell
                    .push_banner(format!("Could not remove project: {error}"));
                false
            }
        };
        cx.notify();
        success
    }
}

fn validate_project_directory(path: std::path::PathBuf) -> Result<ProjectMetadata, String> {
    let canonical = std::fs::canonicalize(&path).map_err(|error| error.to_string())?;
    if !canonical.is_dir() {
        return Err("selected path is not a directory".into());
    }
    let id = ProjectId::from_canonical_root(&canonical).map_err(|error| error.to_string())?;
    let display_name = canonical
        .file_name()
        .unwrap_or(canonical.as_os_str())
        .to_string_lossy()
        .trim()
        .to_owned();
    Ok(ProjectMetadata {
        id,
        display_name,
        description: None,
    })
}
