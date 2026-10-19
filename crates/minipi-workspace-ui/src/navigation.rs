//! Ordered navigation projection and retained view, independent of application ownership.
use crate::theme::{self, MaterialTokens};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    menu::{DropdownMenu as _, PopupMenuItem},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};
use minipi_domain::workspace::{ProjectId, WorkspaceId};
use minipi_ui::components::controls::icon_action;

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
            projects: i18n.tr(MessageId::NavigatorProjects, &[]),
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
            projects: "Projects".into(),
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
    fn begin_rename(
        &mut self,
        target: NavigationRenameTarget,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        use gpui_kit::AppContext as _;
        use gpui_kit::component::input::{InputEvent, InputState};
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
                    .gap(if project {
                        theme::spacing::XS
                    } else {
                        theme::spacing::SM
                    })
                    .mx(theme::spacing::XS)
                    .pl(if project {
                        theme::spacing::MD
                    } else {
                        theme::spacing::LG
                    })
                    .pr(theme::spacing::MD)
                    .py(theme::spacing::SM)
                    .rounded(theme::shape::ROW)
                    .bg(if project {
                        tokens.surface_container_low
                    } else if active {
                        tokens.primary_container
                    } else {
                        tokens.outer_canvas
                    })
                    .text_color(if project {
                        tokens.primary
                    } else if active {
                        tokens.on_primary_container
                    } else {
                        tokens.on_surface
                    })
                    .when(project, |row| row.font_semibold())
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
                                gpui_kit::component::input::Input::new(&edit.input)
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
                                Button::new("save-row-rename")
                                    .primary()
                                    .compact()
                                    .label(self.labels.save.clone())
                                    .on_click(cx.listener(|view, _, _, cx| view.submit_rename(cx))),
                            )
                            .child(
                                Button::new("cancel-row-rename")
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
        let mut list = div()
            .id(if self.busy {
                "navigator-pending"
            } else {
                "navigator-ready"
            })
            .test_support()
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
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap(theme::spacing::SM)
                            .child(
                                Icon::new(gpui_kit::assets::IconName::FolderKanban)
                                    .size(px(16.))
                                    .flex_shrink_0()
                                    .text_color(tokens.on_surface_variant),
                            )
                            .child(labels.projects.clone())
                            .when(self.busy, |header| {
                                header.child(gpui_kit::component::spinner::Spinner::new())
                            }),
                    )
                    .child(
                        icon_action("add-project", IconName::Plus, labels.add_project.clone())
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(NavigationIntent::AddProject)),
                            ),
                    ),
            );
        for project in &self.projects {
            let project_id = project.id.clone();
            let rename = labels.rename.clone();
            let remove = labels.remove_project.clone();
            let project_header = div()
                .id(format!("project-row-{}", project.id.as_str()))
                .test_support()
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
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(project.display_name.clone()),
                )
                .child(
                    div()
                        .h_flex()
                        .flex_shrink_0()
                        .gap(theme::spacing::XS)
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
            list = list.child(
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
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NavigationIntent::SelectWorkspace(target.clone()));
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(workspace.name.clone()),
                    )
                    .when(unavailable, |row| {
                        row.child(labels.unavailable.clone()).child(
                            Button::new(format!("retry-workspace-{}", workspace.id.as_str()))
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
                list = list.child(
                    if self.rename.as_ref().is_some_and(|edit| {
                        edit.target == NavigationRenameTarget::Workspace(workspace.id.clone())
                    }) {
                        self.rename_row(false, cx).into_any_element()
                    } else {
                        row.into_any_element()
                    },
                );
            }
        }
        if self.projects.is_empty() {
            list = list.child(
                div()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::LG)
                    .text_color(tokens.on_surface_variant)
                    .child(labels.empty_projects.clone()),
            );
        }
        if self.active_workspace.is_none() {
            list = list.child(
                div()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::SM)
                    .text_color(tokens.on_surface_variant)
                    .child(labels.no_workspace.clone()),
            );
        }
        list
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn localized_navigation_labels_follow_the_resolved_language() {
        use minipi_domain::settings::locale::SupportedLocale;
        let zh = super::NavigationLabels::localized(SupportedLocale::ZhCn);
        assert_eq!(zh.projects, "项目");
        assert_eq!(zh.add_project, "添加项目");
        assert_eq!(zh.rename, "重命名");
        let en = super::NavigationLabels::localized(SupportedLocale::EnUs);
        assert_eq!(en.projects, "Projects");
        assert_eq!(en.add_project, "Add project");
    }

    use super::{Navigator, ProjectRow, WorkspaceRow};
    use gpui_kit::{AppContext as _, TestAppContext};
    use minipi_domain::workspace::{ProjectId, WorkspaceId};

    #[gpui_kit::test]
    fn mounted_rows_and_open_menu_capture_ids_across_hydration(cx: &mut TestAppContext) {
        use super::NavigationIntent;
        use gpui_kit::test::TestWindowExt as _;
        use std::{cell::RefCell, rc::Rc};
        cx.update(gpui_kit::init);
        let project =
            ProjectId::from_persisted_path(std::path::Path::new("/tmp/project-a")).unwrap();
        let first = WorkspaceId::parse("first").unwrap();
        let second = WorkspaceId::parse("second").unwrap();
        let rows = vec![ProjectRow {
            id: project.clone(),
            display_name: "Project A".into(),
            workspaces: vec![
                WorkspaceRow {
                    id: second.clone(),
                    name: "Second".into(),
                },
                WorkspaceRow {
                    id: first.clone(),
                    name: "First".into(),
                },
            ],
        }];
        let captured = Rc::new(RefCell::new(None));
        let slot = captured.clone();
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let initial = rows.clone();
        let active = first.clone();
        let (_, cx) = cx.add_window_view(move |window, cx| {
            let nav = cx.new(|_| Navigator::new(initial, Some(active)));
            cx.subscribe(&nav, move |_, _, intent: &NavigationIntent, _| {
                sink.borrow_mut().push(intent.clone())
            })
            .detach();
            *slot.borrow_mut() = Some(nav.clone());
            gpui_kit::component::Root::new(nav, window, cx)
        });
        let nav = captured.borrow_mut().take().unwrap();
        let entity = nav.entity_id();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(second.as_str().to_owned(), cx);
            window.click("add-project", cx);
            window.click(format!("new-workspace-{}", project.as_str()), cx);
            window.click(format!("project-menu-{}", project.as_str()), cx);
            window.render_frame(cx);
        });
        let mut reversed = rows.clone();
        reversed[0].workspaces.reverse();
        nav.update(cx, |nav, cx| {
            nav.hydrate(reversed, Some(second.clone()), cx)
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.within("popup-menu").click(2usize, cx);
        });
        assert_eq!(
            &*events.borrow(),
            &[
                NavigationIntent::SelectWorkspace(second.clone()),
                NavigationIntent::AddProject,
                NavigationIntent::NewWorkspace(project.clone()),
                NavigationIntent::RemoveProject(project)
            ]
        );
        assert_eq!(nav.entity_id(), entity);
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.projects()[0].workspaces[0].id, first);
            assert_eq!(nav.active_workspace(), Some(&second));
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(first.as_str().to_owned(), cx);
        });
        assert_eq!(
            events.borrow().last(),
            Some(&NavigationIntent::SelectWorkspace(first.clone()))
        );
        cx.update(|window, cx| {
            window.click(format!("workspace-menu-{}", first.as_str()), cx);
            window.render_frame(cx);
            window.within("popup-menu").click(0usize, cx);
            window.render_frame(cx);
            window.input("Edited name", cx);
        });
        let editor = nav.read_with(cx, |nav, cx| {
            let edit = nav.rename.as_ref().unwrap();
            assert_eq!(edit.input.read(cx).value().as_ref(), "Edited name");
            edit.input.entity_id()
        });
        cx.simulate_keystrokes("enter");
        let target = super::NavigationRenameTarget::Workspace(first.clone());
        assert_eq!(
            events.borrow().last(),
            Some(&NavigationIntent::SubmitRename {
                target: target.clone(),
                name: "Edited name".into()
            })
        );
        nav.update(cx, |nav, cx| {
            nav.resolve_rename(&target, Some("Host validation error".into()), cx);
            nav.hydrate(rows, Some(second), cx);
            let labels = super::NavigationLabels {
                save: "Enregistrer".into(),
                ..Default::default()
            };
            nav.update_presentation(labels, false, cx);
        });
        nav.read_with(cx, |nav, cx| {
            let edit = nav.rename.as_ref().unwrap();
            assert_eq!(edit.input.entity_id(), editor);
            assert_eq!(edit.input.read(cx).value().as_ref(), "Edited name");
            assert_eq!(edit.error.as_deref(), Some("Host validation error"));
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("save-row-rename").label(), Some("Enregistrer"));
        });
        cx.simulate_keystrokes("escape");
        assert_eq!(
            events.borrow().last(),
            Some(&NavigationIntent::CancelRename(target))
        );
        nav.read_with(cx, |nav, _| assert!(nav.rename.is_none()));
    }

    #[gpui_kit::test]
    fn hydration_retains_entity_and_order(cx: &mut TestAppContext) {
        let first = WorkspaceId::parse("first").unwrap();
        let second = WorkspaceId::parse("second").unwrap();
        let rows = vec![ProjectRow {
            id: ProjectId::from_persisted_path(std::path::Path::new("/tmp")).unwrap(),
            display_name: "Project".into(),
            workspaces: vec![
                WorkspaceRow {
                    id: second.clone(),
                    name: "Second".into(),
                },
                WorkspaceRow {
                    id: first.clone(),
                    name: "First".into(),
                },
            ],
        }];
        let view = cx.new(|_| Navigator::new(vec![], None));
        let id = view.entity_id();
        view.update(cx, |view, cx| view.hydrate(rows, Some(first.clone()), cx));
        view.read_with(cx, |view, _| {
            assert_eq!(view.active_workspace(), Some(&first));
            assert_eq!(view.projects()[0].workspaces[0].id, second);
            assert_eq!(view.projects()[0].workspaces[1].id, first);
        });
        assert_eq!(view.entity_id(), id);
    }
}
