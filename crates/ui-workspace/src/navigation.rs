//! Ordered navigation projection and retained view, independent of application ownership.
use std::collections::HashSet;

use gpui_kit::{
    Context, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    component::{Icon, IconName, StyledExt as _, button::ButtonVariants as _},
    div,
    prelude::FluentBuilder as _,
};

mod rows;
pub use octarium_component::shortcuts::OpenWorkspaceSearch;
use rows::icon_action;

/// Compatibility entry point; shared UI owns all application key definitions.
pub fn init(cx: &mut gpui_kit::App) {
    octarium_component::shortcuts::init(cx);
}
use octarium_domain::workspace::{ProjectId, WorkspaceId};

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
    OpenSearch,
    /// Open the guided new-workspace page. The host registers nothing until
    /// the page's first prompt names the workspace.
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
    pub search: String,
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
    pub fn localized(locale: octarium_domain::settings::locale::SupportedLocale) -> Self {
        use octarium_i18n::message::MessageId;
        let mut i18n = octarium_i18n::I18n::new(locale);
        Self {
            projects: i18n.tr(MessageId::NavigatorWorkspaces, &[]),
            add_project: i18n.tr(MessageId::NavigatorAddProject, &[]),
            search: i18n.tr(MessageId::NavigatorSearch, &[]),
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
            search: "Search sessions".into(),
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
    collapsed: HashSet<ProjectId>,
    open_menus: HashSet<String>,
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
            collapsed: HashSet::new(),
            open_menus: HashSet::new(),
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
        self.collapsed
            .retain(|id| projects.iter().any(|row| &row.id == id));
        // Explicit navigation (including search) must reveal the newly active
        // child, without undoing a user's collapse on an ordinary refresh.
        if self.active_workspace != active_workspace
            && let Some(parent) = projects.iter().find(|project| {
                project
                    .workspaces
                    .iter()
                    .any(|workspace| active_workspace.as_ref() == Some(&workspace.id))
            })
        {
            self.collapsed.remove(&parent.id);
        }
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
            .group("navigator-heading")
            .h_flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .px_3()
            .pt_4()
            .pb_3()
            .child(
                div()
                    .h_flex()
                    .id("navigator-heading-label")
                    .test_support()
                    // The heading shares the project glyph spine and the pane control tier.
                    .ml_2()
                    .h(theme::typography::NAVIGATION_CONTROL)
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .text_color(tokens.on_surface_variant)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::typography::NAVIGATION_HEADING.size)
                            .line_height(theme::typography::NAVIGATION_HEADING.line_height)
                            .child(labels.projects.clone()),
                    )
                    .when(self.busy, |header| {
                        header.child(gpui_kit::component::spinner::Spinner::new())
                    }),
            )
            .child(
                // Quiet at rest; heading hover or its own keyboard focus
                // reveals it, and the empty state keeps a labelled path.
                icon_action("add-project", IconName::Plus, labels.add_project.clone())
                    .opacity(0.)
                    .group_hover("navigator-heading", |style| style.opacity(1.))
                    .focus_visible(|style| style.opacity(1.))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NavigationIntent::AddProject))),
            )
    }

    fn render_search(
        &self,
        tokens: MaterialTokens,
        window: &gpui_kit::Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("navigator-search-region")
            .test_support()
            .flex_shrink_0()
            .px_3()
            .pb_3()
            .child(
                octarium_component::controls::content_button("navigator-search")
                    .w_full()
                    .h(theme::typography::NAVIGATION_ROW_HEIGHT)
                    .px_2()
                    .gap_2()
                    .rounded(theme::shape::SEGMENTED_CONTAINER)
                    .border_1()
                    .border_color(tokens.outline_variant)
                    // Keep the physical frame inside the same glyph spine as
                    // borderless project/footer rows, at every interface rem.
                    .px(window.rem_size() * 0.5 - gpui_kit::px(1.))
                    .bg(tokens.surface_container)
                    .text_color(tokens.on_surface_variant)
                    .hover(move |style| style.bg(tokens.hover))
                    .focus_visible(move |style| style.border_color(tokens.focus))
                    .accessibility_label(self.labels.search.clone())
                    .child(
                        div()
                            .id("navigator-search-icon")
                            .test_support()
                            .size(theme::typography::NAVIGATION_ICON)
                            .flex_shrink_0()
                            .child(
                                Icon::new(IconName::Search)
                                    .size(theme::typography::NAVIGATION_ICON),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::typography::NAVIGATION_HEADING.size)
                            .line_height(theme::typography::NAVIGATION_HEADING.line_height)
                            .child(self.labels.search.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme::typography::CHROME_SECONDARY.size)
                            .child(
                                octarium_component::shortcuts::Shortcut::OpenWorkspaceSearch.hint(),
                            ),
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NavigationIntent::OpenSearch))),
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
                    .ml_3()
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
                                octarium_component::input::input(&edit.input)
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
                                octarium_component::controls::button("save-row-rename")
                                    .primary()
                                    .compact()
                                    .label(self.labels.save.clone())
                                    .on_click(cx.listener(|view, _, _, cx| view.submit_rename(cx))),
                            )
                            .child(
                                octarium_component::controls::button("cancel-row-rename")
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
    fn render(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
            .child(self.render_heading(tokens, cx))
            .child(self.render_search(tokens, window, cx));
        // The header stays fixed; only project/workspace groups own scrolling.
        let mut projects = div()
            .id("navigator-projects")
            .test_support()
            .v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll();
        for project in &self.projects {
            let mut group = div()
                .id(format!("project-group-{}", project.id.as_str()))
                .test_support()
                .v_flex()
                .min_w_0()
                .flex_shrink_0();
            let mut workspaces = div().v_flex().min_w_0();
            let project_header = self.project_row(project, tokens, window, cx);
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
                let row = self.workspace_row(workspace, tokens, window, cx);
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
            projects = projects.child(group.when(
                !project.workspaces.is_empty() && !self.collapsed.contains(&project.id),
                |group| group.child(workspaces),
            ));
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
        list.child(projects)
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
        (tokens.surface_container_low, tokens.on_surface_variant)
    }
}

#[cfg(test)]
mod tests;
