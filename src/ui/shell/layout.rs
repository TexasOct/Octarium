use crate::i18n::message::MessageId;
use crate::ui::app::AppView;
use crate::ui::shell::chrome::{
    ChromeHeader, ChromePlacement, MACOS_TRAFFIC_LIGHT_INSET, render_windows_controls,
};
use crate::ui::workspace;
use gpui_kit::Div;
#[cfg(test)]
use std::time::Instant;

use gpui_kit::component::button::{Button, ButtonVariants as _};

use gpui_kit::InteractiveElement;
use gpui_kit::component::{
    Disableable as _, IconName, Selectable as _, StyledExt as _, TITLE_BAR_HEIGHT, h_resizable,
    resizable_panel,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, IntoElement, ParentElement as _, Pixels, Render, Styled as _, Window, div, px,
};

use crate::theme::{self, MaterialTokens};

#[derive(Clone, Copy, Debug)]
pub(in crate::ui) struct ShellPanelPreferences {
    pub(in crate::ui) session_width: f32,
    pub(in crate::ui) workspace_width: f32,
    pub(in crate::ui) session_visible: bool,
    pub(in crate::ui) workspace_visible: bool,
}

impl Default for ShellPanelPreferences {
    fn default() -> Self {
        Self {
            session_width: 240.0,
            workspace_width: 320.0,
            session_visible: true,
            workspace_visible: false,
        }
    }
}

impl AppView {
    /// dock layout. The shell keeps the native chrome and global close decision.
    pub(in crate::ui) fn render_session_center(
        &mut self,
        window: &mut Window,
        placement: ChromePlacement,
        cx: &mut Context<Self>,
    ) -> Div {
        let tokens = MaterialTokens::current(cx);
        let dock_empty = self.workspace.workspace_dock.as_ref().is_some_and(|dock| {
            self.saved.metadata.active_workspace.is_some() && !dock.center_has_tabs(cx)
        });
        let dock_area = self
            .workspace
            .workspace_dock
            .as_ref()
            .map(workspace::dock::WorkspaceDock::area);
        let files_visible = self.shell.shell_panels.workspace_visible;
        let workspace_label = self.locale.i18n.tr(MessageId::ShellWorkspaceHeading, &[]);
        let toggle_files_label = self.locale.i18n.tr(
            if files_visible {
                MessageId::ShellHideFiles
            } else {
                MessageId::ShellShowFiles
            },
            &[],
        );
        let refresh_files_label = self.locale.i18n.tr(MessageId::ShellRefreshFiles, &[]);
        let add_session_label = self.locale.i18n.tr(MessageId::SessionNew, &[]);
        let create_session_label = self.locale.i18n.tr(MessageId::ShellCreateSession, &[]);
        let show_files_label = toggle_files_label.clone();
        let empty_center = self.locale.i18n.tr(MessageId::ShellEmptyCenter, &[]);
        let empty_center_hint = self.locale.i18n.tr(MessageId::ShellEmptyCenterHint, &[]);
        let empty_workspace = self
            .locale
            .i18n
            .tr(MessageId::ShellSelectWorkspacePrompt, &[]);
        let unavailable_workspace = self
            .locale
            .i18n
            .tr(MessageId::ShellWorkspaceUnavailable, &[]);
        let header = div()
            .h_flex()
            .min_h(TITLE_BAR_HEIGHT)
            .gap(theme::spacing::MD)
            .px(theme::spacing::LG)
            .py(theme::spacing::SM)
            .when(
                cfg!(target_os = "windows")
                    && placement.owns_windows_controls(ChromeHeader::Conversation),
                |header| header.py_0(),
            )
            .bg(tokens.surface_container_low)
            .when(
                placement.reserves_macos_inset(ChromeHeader::Conversation),
                |header| header.pl(MACOS_TRAFFIC_LIGHT_INSET),
            )
            .child(self.render_window_drag_region(ChromeHeader::Conversation, cx))
            .child(self.render_locale_selector(cx))
            .child(
                Button::new("new-session")
                    .primary()
                    .compact()
                    .icon(IconName::Plus)
                    .tooltip(add_session_label.clone())
                    .accessibility_label(add_session_label)
                    .disabled(self.workspace.workspace_root.is_none())
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.create_session(window, cx);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(theme::typography::LABEL_SMALL.size)
                    .line_height(theme::typography::LABEL_SMALL.line_height)
                    .text_color(tokens.primary)
                    .font_semibold()
                    .child(workspace_label),
            )
            .child(
                Button::new("toggle-workspace-files")
                    .ghost()
                    .compact()
                    .icon(IconName::Folder)
                    .accessibility_label(toggle_files_label.clone())
                    .tooltip(toggle_files_label)
                    .selected(files_visible)
                    .toggled(files_visible)
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.shell.shell_panels.workspace_visible =
                            !view.shell.shell_panels.workspace_visible;
                        cx.notify();
                    })),
            )
            .when_some(self.file_ui.files_surface.clone(), |header, surface| {
                header.child(
                    Button::new("refresh-workspace-files")
                        .ghost()
                        .compact()
                        .icon(IconName::RotateCw)
                        .tooltip(refresh_files_label.clone())
                        .disabled(!files_visible)
                        .accessibility_label(refresh_files_label)
                        .on_click(cx.listener(move |_, _, window, cx| {
                            surface.update(cx, |surface, cx| {
                                surface.refresh_tree(window, cx);
                            });
                        })),
                )
            })
            .when_some(
                render_windows_controls(
                    window,
                    tokens,
                    placement.owns_windows_controls(ChromeHeader::Conversation),
                ),
                |header, controls| header.pr_0().child(controls),
            );
        div()
            .flex_1()
            .v_flex()
            .min_w_0()
            .min_h_0()
            .rounded(theme::shape::MAJOR_SURFACE)
            .overflow_hidden()
            .bg(tokens.surface)
            .child(header)
            .when_some(self.render_error_banner(cx), |center, banner| {
                center.child(banner)
            })
            .when_some(self.render_background_notice(cx), |center, notice| {
                center.child(notice)
            })
            .when_some(
                self.render_session_close_decision(cx),
                |center, decision| center.child(decision),
            )
            .child(match dock_area {
                Some(_) if self.workspace.workspace_root.is_some() && dock_empty => div()
                    .id("workspace-empty-center")
                    .flex_1()
                    .min_h_0()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .gap(theme::spacing::MD)
                    .px(theme::spacing::LG)
                    .bg(tokens.surface)
                    .child(
                        div()
                            .font_semibold()
                            .text_color(tokens.on_surface)
                            .child(empty_center),
                    )
                    .child(
                        div()
                            .text_color(tokens.on_surface_variant)
                            .child(empty_center_hint),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap(theme::spacing::SM)
                            .child(
                                Button::new("empty-create-session")
                                    .primary()
                                    .compact()
                                    .icon(IconName::Plus)
                                    .label(create_session_label)
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.create_session(window, cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("empty-show-files")
                                    .outline()
                                    .compact()
                                    .icon(IconName::Folder)
                                    .label(show_files_label)
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.shell.shell_panels.workspace_visible =
                                            !view.shell.shell_panels.workspace_visible;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .into_any_element(),
                Some(area) if self.workspace.workspace_root.is_some() => {
                    div().flex_1().min_h_0().child(area).into_any_element()
                }
                Some(_) | None if self.workspace.workspace_root.is_none() => div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .text_color(tokens.on_surface_variant)
                    .child(empty_workspace)
                    .into_any_element(),
                Some(_) | None => div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .text_color(tokens.on_surface_variant)
                    .child(unavailable_workspace)
                    .into_any_element(),
            })
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        let render_started = Instant::now();
        #[cfg(test)]
        self.shell
            .shell_renders
            .set(self.shell.shell_renders.get() + 1);
        let tokens = MaterialTokens::current(cx);
        let preferences = self.shell.shell_panels;
        let placement = ChromePlacement::for_workspace_shell(
            preferences.session_visible,
            preferences.workspace_visible,
        );
        let workspace_navigator = self.render_workspace_navigator(cx);
        let left_navigator = self.render_left_navigator(window, placement, workspace_navigator, cx);
        let conversation = self.render_session_center(window, placement, cx);
        let files = self.file_ui.files_surface.clone();
        let weak = cx.weak_entity();
        let layout = h_resizable("main-layout")
            .with_handle_appearance(std::rc::Rc::new(move |handle, _, _| {
                Some(
                    div()
                        .h_full()
                        .w(px(1.))
                        .bg(if handle.is_active() {
                            tokens.focus
                        } else {
                            tokens.outer_canvas
                        })
                        .into_any_element(),
                )
            }))
            .on_resize(move |state, _, cx| {
                let sizes = state.read(cx).sizes().clone();
                if sizes.len() != 3 {
                    return;
                }
                if let Some(view) = weak.upgrade() {
                    view.update(cx, |view, _| {
                        view.shell.shell_panels.session_width = sizes[0].as_f32();
                        view.shell.shell_panels.workspace_width = sizes[2].as_f32();
                    });
                }
            })
            .child(
                resizable_panel()
                    .visible(preferences.session_visible)
                    .size(px(preferences.session_width))
                    .size_range(px(280.)..px(600.))
                    .child(left_navigator),
            )
            .child(
                resizable_panel()
                    .size_range(px(480.)..Pixels::MAX)
                    .child(conversation),
            )
            .child(
                resizable_panel()
                    .visible(preferences.workspace_visible)
                    .size(px(preferences.workspace_width))
                    .size_range(px(180.)..px(480.))
                    .child(
                        div()
                            .size_full()
                            .v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .h_flex()
                                    .min_h(TITLE_BAR_HEIGHT)
                                    .items_center()
                                    .gap(theme::spacing::XS)
                                    .px(theme::spacing::SM)
                                    .bg(tokens.outer_canvas)
                                    .child(
                                        self.render_window_drag_region(ChromeHeader::Workspace, cx),
                                    )
                                    .when_some(
                                        render_windows_controls(
                                            window,
                                            tokens,
                                            placement
                                                .owns_windows_controls(ChromeHeader::Workspace),
                                        ),
                                        |header, controls| header.pr_0().child(controls),
                                    ),
                            )
                            .child(files.map_or_else(
                                || div().flex_1().min_h_0().into_any_element(),
                                |surface| {
                                    div().flex_1().min_h_0().child(surface).into_any_element()
                                },
                            )),
                    ),
            );

        #[cfg(test)]
        self.shell
            .shell_render_durations
            .borrow_mut()
            .push(render_started.elapsed());
        div()
            .size_full()
            .v_flex()
            .bg(tokens.outer_canvas)
            .text_color(tokens.on_surface)
            .child(div().flex_1().min_h_0().child(layout))
    }
}

/// Retained shell state owned by this UI feature.
pub(in crate::ui) struct ShellState {
    #[cfg(test)]
    pub(in crate::ui) shell_renders: std::cell::Cell<usize>,
    #[cfg(test)]
    pub(in crate::ui) shell_render_durations: std::cell::RefCell<Vec<std::time::Duration>>,
    pub(in crate::ui) shell_panels: ShellPanelPreferences,
    pub(in crate::ui) banner: Option<String>,
    pub(in crate::ui) window_drag_armed: bool,
    pub(in crate::ui) project_name_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub(in crate::ui) project_description_input:
        gpui_kit::Entity<gpui_kit::component::input::InputState>,
}
