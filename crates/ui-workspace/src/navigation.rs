//! Ordered navigation projection and retained view, independent of application ownership.
use gpui_kit::{
    Context, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    component::{Icon, IconName, StyledExt as _, button::ButtonVariants as _, menu::PopupMenuItem},
    div,
    prelude::FluentBuilder as _,
};
use minipi_component::{controls::icon_action, menu::DropdownMenu as _};
use minipi_domain::workspace::{ProjectId, WorkspaceId};

use crate::theme::{self, MaterialTokens};

#[derive(Clone)]
pub struct WorkspaceRow {
    pub id: WorkspaceId,
    pub name: String,
}

#[derive(Clone)]
pub struct ProjectRow {
    pub id: ProjectId,
    pub display_name: String,
    pub workspaces: Vec<WorkspaceRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavigationIntent {
    SelectWorkspace(WorkspaceId),
    AddProject,
    NewWorkspace(ProjectId),
    RenameProject(ProjectId),
    RemoveProject(ProjectId),
    RenameWorkspace(WorkspaceId),
    RemoveWorkspace(WorkspaceId),
    SubmitRename {
        target: NavigationRenameTarget,
        name: String,
    },
    CancelRename(NavigationRenameTarget),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavigationRenameTarget {
    Project(ProjectId),
    Workspace(WorkspaceId),
}
struct RenameEditor {
    target: NavigationRenameTarget,
    input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    error: Option<String>,
    _enter: gpui_kit::Subscription,
}

/// Resolved display strings supplied by the host; no registry or locale authority.
#[derive(Clone)]
pub struct NavigationLabels {
    pub projects: String,
    pub add_project: String,
    pub new_workspace: String,
    pub project_options: String,
    pub workspace_options: String,
    pub rename: String,
    pub remove_project: String,
    pub remove_workspace: String,
    pub empty_projects: String,
    pub no_workspace: String,
    pub unavailable: String,
    pub retry: String,
    pub save: String,
    pub cancel: String,
}
impl NavigationLabels {
    /// Resolve the whole navigator copy for one language. The host applies the
    /// result with [`Navigator::update_presentation`] on every locale change,
    /// which keeps the retained rows and rename editor in place.
    pub fn localized(locale: minipi_domain::settings::locale::SupportedLocale) -> Self {
        use minipi_i18n::message::MessageId;
        let mut i18n = minipi_i18n::I18n::new(locale);
        Self {
            projects: i18n.tr(MessageId::NavigatorWorkspaces, &[]),
            add_project: i18n.tr(MessageId::NavigatorAddProject, &[]),
            new_workspace: i18n.tr(MessageId::NavigatorNewWorkspace, &[]),
            project_options: i18n.tr(MessageId::NavigatorProjectOptions, &[]),
            workspace_options: i18n.tr(MessageId::NavigatorWorkspaceOptions, &[]),
            rename: i18n.tr(MessageId::NavigatorRename, &[]),
            remove_project: i18n.tr(MessageId::NavigatorRemoveProject, &[]),
            remove_workspace: i18n.tr(MessageId::NavigatorRemoveWorkspace, &[]),
            empty_projects: i18n.tr(MessageId::NavigatorEmptyProjects, &[]),
            no_workspace: i18n.tr(MessageId::NavigatorNoWorkspace, &[]),
            unavailable: i18n.tr(MessageId::ShellWorkspaceUnavailable, &[]),
            retry: i18n.tr(MessageId::NavigatorRetry, &[]),
            save: i18n.tr(MessageId::NavigatorSave, &[]),
            cancel: i18n.tr(MessageId::NavigatorCancel, &[]),
        }
    }
}

impl Default for NavigationLabels {
    fn default() -> Self {
        Self {
            projects: "Workspaces".into(),
            add_project: "Add project".into(),
            new_workspace: "New workspace".into(),
            project_options: "Project options".into(),
            workspace_options: "Workspace options".into(),
            rename: "Rename".into(),
            remove_project: "Remove project".into(),
            remove_workspace: "Remove workspace".into(),
            empty_projects: "Add a project folder to begin".into(),
            no_workspace: "No workspace selected".into(),
            unavailable: "Unavailable".into(),
            retry: "Retry".into(),
            save: "Save".into(),
            cancel: "Cancel".into(),
        }
    }
}

/// Row order is supplied by the application's persisted registry projection.
#[derive(Default)]
pub struct Navigator {
    projects: Vec<ProjectRow>,
    active_workspace: Option<WorkspaceId>,
    labels: NavigationLabels,
    root_unavailable: bool,
    rename: Option<RenameEditor>,
    rename_generation: u64,
    busy: bool,
}

impl Navigator {
    pub fn new(projects: Vec<ProjectRow>, active_workspace: Option<WorkspaceId>) -> Self {
        Self {
            projects,
            active_workspace,
            labels: NavigationLabels::default(),
            root_unavailable: false,
            rename: None,
            rename_generation: 0,
            busy: false,
        }
    }

    /// Updates the projection on the retained entity; callbacks keep their
    /// rendered row's captured workspace identity.
    pub fn hydrate(
        &mut self,
        projects: Vec<ProjectRow>,
        active_workspace: Option<WorkspaceId>,
        cx: &mut Context<Self>,
    ) {
        self.projects = projects;
        self.active_workspace = active_workspace;
        cx.notify();
    }

    /// Reflects the host's actual mutation barrier, including retained cleanup.
    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        if self.busy != busy {
            self.busy = busy;
            cx.notify();
        }
    }
    pub fn busy(&self) -> bool {
        self.busy
    }
    pub fn projects(&self) -> &[ProjectRow] {
        &self.projects
    }
    pub fn active_workspace(&self) -> Option<&WorkspaceId> {
        self.active_workspace.as_ref()
    }
    /// Retained "root unavailable" flag; label refreshes must carry it through
    /// [`Self::update_presentation`] instead of clearing it.
    pub fn root_unavailable(&self) -> bool {
        self.root_unavailable
    }
    pub fn with_presentation(mut self, labels: NavigationLabels, root_unavailable: bool) -> Self {
        self.labels = labels;
        self.root_unavailable = root_unavailable;
        self
    }
    pub fn update_presentation(
        &mut self,
        labels: NavigationLabels,
        root_unavailable: bool,
        cx: &mut Context<Self>,
    ) {
        self.labels = labels;
        self.root_unavailable = root_unavailable;
        cx.notify();
    }
    fn render_heading(
        &self,
        tokens: MaterialTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + gpui_kit::Styled {
        let labels = &self.labels;
        div()
            .id("navigator-heading")
            .test_support()
            .h_flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .px_3()
            .py_1()
            .child(
                div()
                    .h_flex()
                    .id("navigator-heading-label")
                    .test_support()
                    // The heading shares the project glyph spine and the pane control tier.
                    .ml_2()
                    .h_8()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .text_color(tokens.on_surface_variant)
                    .child(div().min_w_0().truncate().child(labels.projects.clone()))
                    .when(self.busy, |header| {
                        header.child(gpui_kit::component::spinner::Spinner::new())
                    }),
            )
            .child(
                icon_action("add-project", IconName::Plus, labels.add_project.clone())
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NavigationIntent::AddProject))),
            )
    }

    fn begin_rename(
        &mut self,
        target: NavigationRenameTarget,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        use gpui_kit::{
            AppContext as _,
            component::input::{InputEvent, InputState},
        };
        let name = match &target {
            NavigationRenameTarget::Project(id) => self
                .projects
                .iter()
                .find(|row| &row.id == id)
                .map(|row| row.display_name.clone()),
            NavigationRenameTarget::Workspace(id) => self
                .projects
                .iter()
                .flat_map(|row| &row.workspaces)
                .find(|row| &row.id == id)
                .map(|row| row.name.clone()),
        };
        let Some(name) = name else { return };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let enter = cx.subscribe(&input, |view, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                view.rename_generation = view.rename_generation.wrapping_add(1);
            }
            if matches!(event, InputEvent::PressEnter { .. }) {
                view.submit_rename(cx);
            }
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.rename_generation = self.rename_generation.wrapping_add(1);
        self.rename = Some(RenameEditor {
            target,
            input,
            error: None,
            _enter: enter,
        });
        cx.notify();
    }
    /// Window hosts use this identity to fence a delayed result from a reopened editor.
    pub fn rename_generation(&self) -> u64 {
        self.rename_generation
    }
    fn submit_rename(&self, cx: &mut Context<Self>) {
        if let Some(edit) = &self.rename {
            cx.emit(NavigationIntent::SubmitRename {
                target: edit.target.clone(),
                name: edit.input.read(cx).value().to_string(),
            });
        }
    }
    fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        if let Some(edit) = self.rename.take() {
            self.rename_generation = self.rename_generation.wrapping_add(1);
            cx.emit(NavigationIntent::CancelRename(edit.target));
            cx.notify();
        }
    }
    /// Applies a host validation result only to the editor with the captured target.
    /// An error retains input/focus; success retires the editor after host hydration.
    pub fn resolve_rename(
        &mut self,
        target: &NavigationRenameTarget,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = self.rename.as_mut().filter(|edit| &edit.target == target) {
            if let Some(error) = error {
                edit.error = Some(error);
            } else {
                self.rename = None;
            }
            cx.notify();
        }
    }
    fn rename_row(&self, project: bool, cx: &mut Context<Self>) -> gpui_kit::Div {
        let edit = self.rename.as_ref().expect("rendered rename target");
        let tokens = MaterialTokens::current(cx);
        let (row_id, input_id) = match &edit.target {
            NavigationRenameTarget::Project(id) => (
                format!("project-row-{}", id.as_str()),
                format!("rename-project-{}", id.as_str()),
            ),
            NavigationRenameTarget::Workspace(id) => (
                id.as_str().to_owned(),
                format!("rename-workspace-{}", id.as_str()),
            ),
        };
        let active = matches!(&edit.target, NavigationRenameTarget::Workspace(id) if self.active_workspace.as_ref() == Some(id));
        div()
            .v_flex()
            .child(
                div()
                    .id(row_id)
                    .test_support()
                    .h_flex()
                    .items_center()
                    .min_w_0()
                    .gap_2()
                    .ml(gpui_kit::rems(if project { 0.75 } else { 1.75 }))
                    .mr_3()
                    .pl_2()
                    .pr_2()
                    .py_1()
                    .rounded(theme::shape::ROW)
                    .bg(if active {
                        workspace_selection_colors(&tokens, active).0
                    } else {
                        tokens.surface_container_low
                    })
                    .text_color(workspace_selection_colors(&tokens, active).1)
                    .text_sm()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .capture_key_down(cx.listener(
                                |view, event: &gpui_kit::KeyDownEvent, _, cx| {
                                    if event.keystroke.key.eq_ignore_ascii_case("escape") {
                                        view.cancel_rename(cx);
                                    }
                                },
                            ))
                            .child(
                                minipi_component::input::input(&edit.input)
                                    .id(input_id)
                                    .aria_label(self.labels.rename.clone()),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .flex_shrink_0()
                            .gap(theme::spacing::XS)
                            .child(
                                minipi_component::controls::button("save-row-rename")
                                    .primary()
                                    .compact()
                                    .label(self.labels.save.clone())
                                    .on_click(cx.listener(|view, _, _, cx| view.submit_rename(cx))),
                            )
                            .child(
                                minipi_component::controls::button("cancel-row-rename")
                                    .ghost()
                                    .compact()
                                    .label(self.labels.cancel.clone())
                                    .on_click(cx.listener(|view, _, _, cx| view.cancel_rename(cx))),
                            ),
                    ),
            )
            .when_some(edit.error.clone(), |row, error| {
                row.child(
                    div()
                        .id(if project {
                            "rename-project-error"
                        } else {
                            "rename-workspace-error"
                        })
                        .test_support()
                        .px(theme::spacing::MD)
                        .text_color(tokens.error)
                        .child(error),
                )
            })
    }
}

impl EventEmitter<NavigationIntent> for Navigator {}

impl Render for Navigator {
    fn render(&mut self, _: &mut gpui_kit::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        let labels = &self.labels;
        let list = div()
            .id(if self.busy {
                "navigator-pending"
            } else {
                "navigator-ready"
            })
            .test_support()
            .size_full()
            .v_flex()
            .min_h_0()
            .min_w_0()
            .text_size(theme::typography::INTERFACE_PRIMARY.size)
            .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
            .bg(tokens.surface_container_low)
            .text_color(tokens.on_surface)
            .child(self.render_heading(tokens, cx));
        // The header stays fixed; only project/workspace groups own scrolling.
        let mut projects = div()
            .id("navigator-projects")
            .test_support()
            .v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll();
        for (index, project) in self.projects.iter().enumerate() {
            // Quiet: 10px after heading, 18px between projects, 4px from
            // project to its workspaces; siblings share contiguous row edges.
            let mut group = div()
                .id(format!("project-group-{}", project.id.as_str()))
                .test_support()
                .v_flex()
                .min_w_0()
                .flex_shrink_0()
                .mt(gpui_kit::rems(if index == 0 { 0.625 } else { 1.125 }));
            let mut workspaces = div().v_flex().min_w_0().mt_1();
            let project_id = project.id.clone();
            let rename = labels.rename.clone();
            let remove = labels.remove_project.clone();
            let project_header = div()
                .id(format!("project-row-{}", project.id.as_str()))
                .test_support()
                .h_flex()
                .items_center()
                .min_w_0()
                .gap_2()
                .mx_3()
                .px_2()
                .py_1()
                .aria_label(project.display_name.clone())
                .rounded(theme::shape::ROW)
                .bg(project_selection_color(
                    &tokens,
                    project
                        .workspaces
                        .iter()
                        .any(|workspace| self.active_workspace.as_ref() == Some(&workspace.id)),
                ))
                .text_color(tokens.on_surface)
                .child(
                    div()
                        .id(format!("project-icon-{}", project.id.as_str()))
                        .test_support()
                        .size_4()
                        .flex_shrink_0()
                        .child(Icon::new(IconName::Folder).size_4()),
                )
                .child(
                    div()
                        .id(format!("project-label-{}", project.id.as_str()))
                        .test_support()
                        .aria_label(project.display_name.clone())
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(project.display_name.clone()),
                )
                .child(
                    div()
                        .id(format!("project-actions-{}", project.id.as_str()))
                        .test_support()
                        .h_flex()
                        .items_center()
                        .justify_end()
                        .w(gpui_kit::rems(5.25))
                        .flex_shrink_0()
                        .gap_1()
                        .child(
                            div()
                                .id(format!("project-workspace-count-{}", project.id.as_str()))
                                .test_support()
                                .aria_label(project.workspaces.len().to_string())
                                .text_size(theme::typography::INTERFACE_SECONDARY.size)
                                .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
                                .text_color(tokens.on_surface_variant)
                                .child(project.workspaces.len().to_string()),
                        )
                        .child(
                            icon_action(
                                format!("new-workspace-{}", project.id.as_str()),
                                IconName::Plus,
                                labels.new_workspace.clone(),
                            )
                            .on_click(cx.listener({
                                let id = project.id.clone();
                                move |_, _, _, cx| {
                                    cx.emit(NavigationIntent::NewWorkspace(id.clone()))
                                }
                            })),
                        )
                        .child(
                            icon_action(
                                format!("project-menu-{}", project.id.as_str()),
                                IconName::Ellipsis,
                                labels.project_options.clone(),
                            )
                            .dropdown_menu({
                                let weak = cx.weak_entity();
                                move |menu, _, _| {
                                    let id = project_id.clone();
                                    let remove_id = project_id.clone();
                                    let rename_weak = weak.clone();
                                    let remove_weak = weak.clone();
                                    menu.item(PopupMenuItem::new(rename.clone()).on_click(
                                        move |_, window, cx| {
                                            let _ = rename_weak.update(cx, |view, cx| {
                                                view.begin_rename(
                                                    NavigationRenameTarget::Project(id.clone()),
                                                    window,
                                                    cx,
                                                );
                                                cx.emit(NavigationIntent::RenameProject(
                                                    id.clone(),
                                                ));
                                            });
                                        },
                                    ))
                                    .item(PopupMenuItem::separator())
                                    .item(
                                        PopupMenuItem::new(remove.clone()).on_click(
                                            move |_, _, cx| {
                                                let _ = remove_weak.update(cx, |_, cx| {
                                                    cx.emit(NavigationIntent::RemoveProject(
                                                        remove_id.clone(),
                                                    ))
                                                });
                                            },
                                        ),
                                    )
                                }
                            }),
                        ),
                );
            group = group.child(
                if self.rename.as_ref().is_some_and(|edit| {
                    edit.target == NavigationRenameTarget::Project(project.id.clone())
                }) {
                    self.rename_row(true, cx).into_any_element()
                } else {
                    project_header.into_any_element()
                },
            );
            for workspace in &project.workspaces {
                let target = workspace.id.clone();
                let active = self.active_workspace.as_ref() == Some(&workspace.id);
                let unavailable = active && self.root_unavailable;
                let menu_id = workspace.id.clone();
                let rename = labels.rename.clone();
                let remove = labels.remove_workspace.clone();
                let row = div()
                    .id(workspace.id.as_str().to_owned())
                    .test_support()
                    .h_flex()
                    .items_center()
                    .min_w_0()
                    .gap_2()
                    .pl_2()
                    .pr_2()
                    .py_1()
                    .aria_label(workspace.name.clone())
                    .rounded(theme::shape::ROW)
                    .ml_7()
                    .mr_3()
                    .bg(workspace_selection_colors(&tokens, active).0)
                    .text_color(workspace_selection_colors(&tokens, active).1)
                    .when(active, |row| row.font_medium())
                    .hover(move |style| {
                        style.bg(if active {
                            workspace_selection_colors(&tokens, active).0
                        } else {
                            tokens.hover
                        })
                    })
                    .cursor_default()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NavigationIntent::SelectWorkspace(target.clone()));
                    }))
                    .child(
                        div()
                            .id(format!("workspace-icon-{}", workspace.id.as_str()))
                            .test_support()
                            .size_4()
                            .flex_shrink_0()
                            .child(Icon::new(gpui_kit::assets::IconName::PanelsTopLeft).size_4()),
                    )
                    .child(
                        div()
                            .id(format!("workspace-label-{}", workspace.id.as_str()))
                            .test_support()
                            .aria_label(workspace.name.clone())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(workspace.name.clone()),
                    )
                    .when(unavailable, |row| {
                        row.child(labels.unavailable.clone()).child(
                            minipi_component::controls::button(format!(
                                "retry-workspace-{}",
                                workspace.id.as_str()
                            ))
                            .ghost()
                            .compact()
                            .label(labels.retry.clone())
                            .on_click(cx.listener({
                                let id = workspace.id.clone();
                                move |_, _, _, cx| {
                                    cx.emit(NavigationIntent::SelectWorkspace(id.clone()))
                                }
                            })),
                        )
                    })
                    .child(
                        icon_action(
                            format!("workspace-menu-{}", workspace.id.as_str()),
                            IconName::Ellipsis,
                            labels.workspace_options.clone(),
                        )
                        .flex_shrink_0()
                        .dropdown_menu({
                            let weak = cx.weak_entity();
                            move |menu, _, _| {
                                let id = menu_id.clone();
                                let remove_id = menu_id.clone();
                                let rename_weak = weak.clone();
                                let remove_weak = weak.clone();
                                menu.item(PopupMenuItem::new(rename.clone()).on_click(
                                    move |_, window, cx| {
                                        let _ = rename_weak.update(cx, |view, cx| {
                                            view.begin_rename(
                                                NavigationRenameTarget::Workspace(id.clone()),
                                                window,
                                                cx,
                                            );
                                            cx.emit(NavigationIntent::RenameWorkspace(id.clone()));
                                        });
                                    },
                                ))
                                .item(PopupMenuItem::separator())
                                .item(
                                    PopupMenuItem::new(remove.clone()).on_click(move |_, _, cx| {
                                        let _ = remove_weak.update(cx, |_, cx| {
                                            cx.emit(NavigationIntent::RemoveWorkspace(
                                                remove_id.clone(),
                                            ))
                                        });
                                    }),
                                )
                            }
                        }),
                    );
                workspaces = workspaces.child(
                    if self.rename.as_ref().is_some_and(|edit| {
                        edit.target == NavigationRenameTarget::Workspace(workspace.id.clone())
                    }) {
                        self.rename_row(false, cx).into_any_element()
                    } else {
                        row.into_any_element()
                    },
                );
            }
            projects = projects.child(group.when(!project.workspaces.is_empty(), |group| {
                group.child(workspaces)
            }));
        }
        if self.projects.is_empty() {
            projects = projects.child(
                div()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::LG)
                    .text_color(tokens.on_surface_variant)
                    .child(labels.empty_projects.clone()),
            );
        }
        if self.active_workspace.is_none() {
            projects = projects.child(
                div()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::SM)
                    .text_color(tokens.on_surface_variant)
                    .child(labels.no_workspace.clone()),
            );
        }
        list.child(projects)
    }
}

/// Parent context is derived from the active child, not a second selection.
fn project_selection_color(tokens: &MaterialTokens, active: bool) -> gpui_kit::Hsla {
    if active {
        tokens.surface_container
    } else {
        tokens.surface_container_low
    }
}

/// Navigation selection is accent, unlike the neutral Dock/drawer choices.
fn workspace_selection_colors(
    tokens: &MaterialTokens,
    active: bool,
) -> (gpui_kit::Hsla, gpui_kit::Hsla) {
    if active {
        (tokens.primary_container, tokens.on_primary_container)
    } else {
        (tokens.surface_container_low, tokens.on_surface)
    }
}

#[cfg(test)]
mod tests;
