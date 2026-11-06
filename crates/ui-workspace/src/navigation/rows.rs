//! Quiet project/workspace rows. Domain selection remains host-controlled.
use gpui_kit::{Window, component::menu::PopupMenuItem};
use octarium_component::menu::DropdownMenu as _;

use super::*;

pub(super) fn icon_action(
    id: impl Into<gpui_kit::ElementId>,
    icon: IconName,
    label: impl Into<gpui_kit::SharedString>,
) -> gpui_kit::component::button::Button {
    octarium_component::controls::icon_action(id, icon, label)
        .size(theme::typography::NAVIGATION_CONTROL)
        .p_0()
}

impl Navigator {
    pub(super) fn project_row(
        &self,
        project: &ProjectRow,
        tokens: MaterialTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = project.id.clone();
        let expanded = !self.collapsed.contains(&id);
        let group = format!("project-row-{}", id.as_str());
        let hover_group = group.clone();
        div()
            .id(group.clone())
            .test_support()
            .group(group.clone())
            .h_flex()
            .min_w_0()
            .mx_3()
            .h(theme::typography::NAVIGATION_ROW_HEIGHT)
            .text_color(tokens.on_surface)
            .child(
                octarium_component::controls::content_button(format!(
                    "project-toggle-{}",
                    id.as_str()
                ))
                .flex_1()
                .min_w_0()
                .h_full()
                .px_2()
                .gap_2()
                .accessibility_label(project.display_name.clone())
                .aria_expanded(expanded)
                .border_1()
                .border_color(tokens.surface_container_low)
                // A physical hairline stays inside the shared row inset.
                .pl(window.rem_size() * 0.5 - gpui_kit::px(1.))
                .hover(move |style| style.bg(tokens.hover))
                .focus_visible(move |style| style.border_color(tokens.focus))
                .child(
                    div()
                        .id(format!("project-icon-{}", id.as_str()))
                        .test_support()
                        .size(theme::typography::NAVIGATION_ICON)
                        .flex_shrink_0()
                        .text_color(tokens.on_surface_variant)
                        .child(
                            Icon::new(if expanded {
                                IconName::FolderOpen
                            } else {
                                IconName::Folder
                            })
                            .size(theme::typography::NAVIGATION_ICON),
                        ),
                )
                .child(
                    div()
                        .id(format!("project-label-{}", id.as_str()))
                        .test_support()
                        .aria_label(project.display_name.clone())
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_semibold()
                        .text_size(theme::typography::NAVIGATION_LABEL.size)
                        .line_height(theme::typography::NAVIGATION_LABEL.line_height)
                        .child(project.display_name.clone()),
                )
                // Reserve only the secondary menu lane; the visible add
                // action stays on the common trailing spine.
                .pr_8()
                .on_click(cx.listener(move |view, _, _, cx| {
                    if !view.collapsed.remove(&id) {
                        view.collapsed.insert(id.clone());
                    }
                    cx.notify();
                })),
            )
            .child(
                div()
                    .id(format!("project-actions-{}", project.id.as_str()))
                    .test_support()
                    .h_flex()
                    .flex_shrink_0()
                    .child(
                        icon_action(
                            format!("new-workspace-{}", project.id.as_str()),
                            IconName::Plus,
                            self.labels.new_workspace.clone(),
                        )
                        .opacity(0.)
                        .group_hover(hover_group, |style| style.opacity(1.))
                        .focus_visible(|style| style.opacity(1.))
                        .on_click(cx.listener({
                            let id = project.id.clone();
                            move |view, _, _, cx| {
                                view.collapsed.remove(&id);
                                cx.emit(NavigationIntent::NewWorkspace(id.clone()));
                            }
                        })),
                    ),
            )
            .relative()
            .child(
                div()
                    .absolute()
                    .right(theme::typography::NAVIGATION_CONTROL)
                    .child(self.row_menu(
                        NavigationRenameTarget::Project(project.id.clone()),
                        group,
                        window,
                        cx,
                    )),
            )
    }

    pub(super) fn workspace_row(
        &self,
        workspace: &WorkspaceRow,
        tokens: MaterialTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.active_workspace.as_ref() == Some(&workspace.id);
        let (background, foreground) = workspace_selection_colors(&tokens, active);
        let group = format!("workspace-row-{}", workspace.id.as_str());
        div()
            .id(group.clone())
            .test_support()
            .group(group.clone())
            .relative()
            .mx_3()
            .min_w_0()
            .child(
                octarium_component::controls::content_button(workspace.id.as_str().to_owned())
                    .w_full()
                    .h(theme::typography::NAVIGATION_ROW_HEIGHT)
                    .pl_5()
                    .pr_10()
                    .gap_2()
                    .rounded(theme::shape::SEGMENTED_CONTAINER)
                    .bg(background)
                    .text_color(foreground)
                    .aria_selected(active)
                    .accessibility_label(workspace.name.clone())
                    .border_1()
                    .border_color(background)
                    .pl(window.rem_size() * 1.25 - gpui_kit::px(1.))
                    .when(active, |row| row.font_medium())
                    .hover(move |style| style.bg(if active { background } else { tokens.hover }))
                    .focus_visible(move |style| style.border_color(tokens.focus))
                    .child(
                        div()
                            .id(format!("workspace-icon-{}", workspace.id.as_str()))
                            .test_support()
                            .size(theme::typography::NAVIGATION_ICON)
                            .flex_shrink_0()
                            .child(
                                Icon::new(gpui_kit::assets::IconName::GitBranch)
                                    .size(theme::typography::NAVIGATION_ICON),
                            ),
                    )
                    .child(
                        div()
                            .id(format!("workspace-label-{}", workspace.id.as_str()))
                            .test_support()
                            .aria_label(workspace.name.clone())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::typography::NAVIGATION_LABEL.size)
                            .line_height(theme::typography::NAVIGATION_LABEL.line_height)
                            .child(workspace.name.clone()),
                    )
                    .on_click(cx.listener({
                        let id = workspace.id.clone();
                        move |_, _, _, cx| cx.emit(NavigationIntent::SelectWorkspace(id.clone()))
                    })),
            )
            .child(div().absolute().right_0().top_1p5().child(self.row_menu(
                NavigationRenameTarget::Workspace(workspace.id.clone()),
                group,
                window,
                cx,
            )))
            .when(active && self.root_unavailable, |row| {
                row.child(
                    div()
                        .h_flex()
                        .px_5()
                        .gap_2()
                        .text_color(tokens.on_surface_variant)
                        .child(self.labels.unavailable.clone())
                        .child(
                            octarium_component::controls::quiet_action(format!(
                                "retry-workspace-{}",
                                workspace.id.as_str()
                            ))
                            .label(self.labels.retry.clone())
                            .on_click(cx.listener({
                                let id = workspace.id.clone();
                                move |_, _, _, cx| {
                                    cx.emit(NavigationIntent::SelectWorkspace(id.clone()))
                                }
                            })),
                        ),
                )
            })
    }

    fn row_menu(
        &self,
        target: NavigationRenameTarget,
        group: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (id, label, remove) = match &target {
            NavigationRenameTarget::Project(id) => (
                format!("project-menu-{}", id.as_str()),
                self.labels.project_options.clone(),
                self.labels.remove_project.clone(),
            ),
            NavigationRenameTarget::Workspace(id) => (
                format!("workspace-menu-{}", id.as_str()),
                self.labels.workspace_options.clone(),
                self.labels.remove_workspace.clone(),
            ),
        };
        // Keep the stable tab stop and hit target even when quiet. Keyboard
        // focus and the open menu reveal the same affordance as row hover.
        let focus = window
            .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
            .read(cx)
            .clone();
        let visible = self.open_menus.contains(&id) || focus.is_focused(window);
        let rename = self.labels.rename.clone();
        let weak = cx.weak_entity();
        let open_weak = weak.clone();
        icon_action(id.clone(), IconName::Ellipsis, label)
            .track_focus(&focus)
            .opacity(if visible { 1. } else { 0. })
            .group_hover(group, |style| style.opacity(1.))
            .focus_visible(|style| style.opacity(1.))
            .dropdown_menu(move |menu, _, _| {
                let rename_target = target.clone();
                let remove_target = target.clone();
                let rename_weak = weak.clone();
                let remove_weak = weak.clone();
                menu.item(
                    PopupMenuItem::new(rename.clone()).on_click(move |_, window, cx| {
                        let _ = rename_weak.update(cx, |view, cx| {
                            view.begin_rename(rename_target.clone(), window, cx);
                            cx.emit(match &rename_target {
                                NavigationRenameTarget::Project(id) => {
                                    NavigationIntent::RenameProject(id.clone())
                                }
                                NavigationRenameTarget::Workspace(id) => {
                                    NavigationIntent::RenameWorkspace(id.clone())
                                }
                            });
                        });
                    }),
                )
                .item(PopupMenuItem::separator())
                .item(
                    PopupMenuItem::new(remove.clone()).on_click(move |_, _, cx| {
                        let _ = remove_weak.update(cx, |_, cx| {
                            cx.emit(match &remove_target {
                                NavigationRenameTarget::Project(id) => {
                                    NavigationIntent::RemoveProject(id.clone())
                                }
                                NavigationRenameTarget::Workspace(id) => {
                                    NavigationIntent::RemoveWorkspace(id.clone())
                                }
                            })
                        });
                    }),
                )
            })
            .on_open_change(move |open, _, cx| {
                let _ = open_weak.update(cx, |view, cx| {
                    if *open {
                        view.open_menus.insert(id.clone());
                    } else {
                        view.open_menus.remove(&id);
                    }
                    cx.notify();
                });
            })
    }
}
