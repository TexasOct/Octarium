use crate::i18n::message::MessageId;
use crate::ui::app::AppView;
use crate::ui::components::controls::icon_action;
use crate::ui::shell::chrome::{
    ChromeHeader, ChromePlacement, MACOS_TRAFFIC_LIGHT_INSET, render_windows_controls,
};
use crate::ui::workspace;
use gpui_kit::Div;
#[cfg(test)]
use std::time::Instant;

use gpui_kit::component::button::{Button, ButtonVariants as _};

use gpui_kit::InteractiveElement;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    Icon, IconName, StyledExt as _, TITLE_BAR_HEIGHT, h_resizable, resizable_panel,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Entity, IntoElement, ParentElement as _, Pixels, Render, SharedString, Styled as _,
    Window, div, px,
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
        let files_visible =
            self.shell.shell_panels.workspace_visible && self.file_ui.files_surface.is_some();
        let sessions_visible = self.shell.shell_panels.session_visible;
        // Each label reaches the button as a `SharedString`, so converting the
        // translated `String` here makes the later second use a cheap
        // small-string/refcount copy rather than another heap allocation.
        let toggle_sessions_label = SharedString::from(self.locale.i18n.tr(
            if sessions_visible {
                MessageId::ShellHideSidebar
            } else {
                MessageId::ShellShowSidebar
            },
            &[],
        ));
        let toggle_files_label = SharedString::from(self.locale.i18n.tr(
            if files_visible {
                MessageId::ShellHideFiles
            } else {
                MessageId::ShellShowFiles
            },
            &[],
        ));
        let create_session_label = self.locale.i18n.tr(MessageId::ShellCreateSession, &[]);
        let create_terminal_label = self.locale.i18n.tr(MessageId::TerminalNew, &[]);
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
            .id("conversation-pane-heading")
            .test_support()
            .h_flex()
            .min_h(TITLE_BAR_HEIGHT)
            // The detached sidebar menu shares this fixed title-row allocation.
            // Compact controls otherwise make its height depend on the rem size.
            .h(theme::sizing::PANE_HEADER_HEIGHT)
            .flex_shrink_0()
            .gap(theme::spacing::MD)
            .px(theme::spacing::LG)
            // Only the top inset is padding *inside* this row. The 8px below the
            // controls comes from the dock's own inset, so the controls sit the
            // same distance from the window edge and from the dock below them.
            .pt(theme::spacing::SM)
            .bg(tokens.outer_canvas)
            .when(
                placement.reserves_macos_inset(ChromeHeader::Conversation),
                |header| header.pl(MACOS_TRAFFIC_LIGHT_INSET),
            )
            // The rail toggle leads the title bar so it keeps its place once the
            // rail collapses, which is exactly when it is needed.
            .child(
                icon_action(
                    "toggle-sessions",
                    Icon::new(if sessions_visible {
                        gpui_kit::assets::IconName::PanelLeftClose
                    } else {
                        gpui_kit::assets::IconName::PanelLeftOpen
                    }),
                    toggle_sessions_label,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.shell.shell_panels.session_visible =
                        !view.shell.shell_panels.session_visible;
                    cx.notify();
                })),
            )
            .child(self.render_window_drag_region(ChromeHeader::Conversation, cx))
            // The rail owns the appearance and language controls; collapsing it
            // moves them here so neither becomes unreachable.
            .when(!sessions_visible, |header| {
                header.child(self.render_rail_controls(cx))
            })
            .when_some(self.session_ui.catalog.selected.clone(), |header, id| {
                header.child(
                    Button::new("open-subagents-dock")
                        .ghost()
                        .compact()
                        .icon(gpui_kit::assets::IconName::Bot)
                        .label(self.locale.i18n.tr(MessageId::SubagentsTitle, &[]))
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.place_subagents(
                                id.clone(),
                                workspace::subagents::SubagentPlacement::Dock,
                                window,
                                cx,
                            );
                        })),
                )
            })
            .child(
                icon_action(
                    "toggle-workspace-files",
                    // Paired with the rail toggle: this one collapses the file
                    // pane. Neither takes the primary highlight, so both read
                    // the same in light and dark.
                    Icon::new(if files_visible {
                        gpui_kit::assets::IconName::PanelRightClose
                    } else {
                        gpui_kit::assets::IconName::PanelRightOpen
                    }),
                    toggle_files_label,
                )
                .on_click(cx.listener(|view, _, window, cx| {
                    view.subagent_ui.sidebar_selected = false;
                    view.shell.shell_panels.workspace_visible =
                        !view.shell.shell_panels.workspace_visible;
                    view.reconcile_subagents(window, cx);
                    cx.notify();
                })),
            )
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
            .bg(tokens.outer_canvas)
            .child(header)
            .when_some(self.render_background_notice(cx), |center, notice| {
                center.child(notice)
            })
            .child(match dock_area {
                _ if !self.initial_workspace_ready() => div()
                    .id("workspace-initial-loading")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .p(theme::spacing::SM)
                    .child(center_placeholder_card(
                        tokens,
                        vec![
                            Icon::new(IconName::Loader).into_any_element(),
                            div()
                                .child(self.locale.i18n.tr(MessageId::WorkspaceLoading, &[]))
                                .into_any_element(),
                        ],
                    ))
                    .into_any_element(),
                Some(_) if self.workspace.workspace_root.is_some() && dock_empty => div()
                    .id("workspace-empty-center")
                    .flex_1()
                    .min_h_0()
                    .p(theme::spacing::SM)
                    .child(center_placeholder_card(
                        tokens,
                        vec![
                            div()
                                .font_semibold()
                                .text_color(tokens.on_surface)
                                .child(empty_center)
                                .into_any_element(),
                            div()
                                .text_color(tokens.on_surface_variant)
                                .child(empty_center_hint)
                                .into_any_element(),
                            div()
                                .h_flex()
                                .gap(theme::spacing::SM)
                                .child(
                                    Button::new("new-session")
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
                                )
                                .child(
                                    Button::new("new-terminal")
                                        .outline()
                                        .compact()
                                        .label(create_terminal_label)
                                        .on_click(cx.listener(|view, _, window, cx| {
                                            view.create_terminal(window, cx);
                                        })),
                                )
                                .into_any_element(),
                        ],
                    ))
                    .into_any_element(),
                Some(area) if self.workspace.workspace_root.is_some() => div()
                    .flex_1()
                    .min_h_0()
                    // With the tab group's own `spacing::XS` gutter this puts the
                    // dock card 8px inside the pane on every side, matching the
                    // file panel's card beside it.
                    .p(theme::spacing::XS)
                    .child(area)
                    .into_any_element(),
                Some(_) | None if self.workspace.workspace_root.is_none() => div()
                    .flex_1()
                    .min_h_0()
                    .p(theme::spacing::SM)
                    .child(center_placeholder_card(
                        tokens,
                        vec![
                            div()
                                .text_color(tokens.on_surface_variant)
                                .child(empty_workspace)
                                .into_any_element(),
                        ],
                    ))
                    .into_any_element(),
                Some(_) | None => div()
                    .flex_1()
                    .min_h_0()
                    .p(theme::spacing::SM)
                    .child(center_placeholder_card(
                        tokens,
                        vec![
                            div()
                                .text_color(tokens.on_surface_variant)
                                .child(unavailable_workspace)
                                .into_any_element(),
                        ],
                    ))
                    .into_any_element(),
            })
    }
}

/// The center presents one container boundary whether or not a panel is mounted:
/// an inset around a `shape::PANEL` card. The mounted dock reaches the same
/// boundary with `spacing::XS` on its container plus the tab group's own
/// `spacing::XS` frame gutter.
fn center_placeholder_card(tokens: MaterialTokens, children: Vec<gpui_kit::AnyElement>) -> Div {
    div()
        .size_full()
        .min_w_0()
        .min_h_0()
        .v_flex()
        .items_center()
        .justify_center()
        .gap(theme::spacing::MD)
        .px(theme::spacing::LG)
        .rounded(theme::shape::PANEL)
        .overflow_hidden()
        .bg(tokens.surface)
        .children(children)
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell_focus = self
            .settings_dialog
            .shell_focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        if window.focused(cx).is_none() {
            shell_focus.focus(window, cx);
        }
        #[cfg(test)]
        let render_started = Instant::now();
        #[cfg(test)]
        self.shell
            .shell_renders
            .set(self.shell.shell_renders.get() + 1);
        let tokens = MaterialTokens::current(cx);
        // Root changes belong after layout, outside this entity's render borrow.
        let dialog_owner = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = dialog_owner.update(cx, |view, cx| {
                view.sync_session_close_dialog(window, cx);
            });
        });
        self.reconcile_subagents(window, cx);
        let mut preferences = self.shell.shell_panels;
        let subagents = self.render_subagent_sidebar(cx);
        preferences.workspace_visible &=
            self.file_ui.files_surface.is_some() || subagents.is_some();
        let placement = ChromePlacement::for_workspace_shell(
            preferences.session_visible,
            preferences.workspace_visible,
        );
        let workspace_navigator = self.render_workspace_navigator(cx);
        let left_navigator = self.render_left_navigator(window, placement, workspace_navigator, cx);
        let conversation = self.render_session_center(window, placement, cx);
        let files = self.file_ui.files_surface.clone();
        let agents_choice = self.selected_subagents(cx).map(|(id, _)| id);
        if let Some(files) = &files {
            let key = agents_choice.as_ref().map(|id| id.0.clone());
            let owner = cx.weak_entity();
            let label = self.locale.i18n.tr(MessageId::SubagentsTitle, &[]);
            files.update(cx, |files, cx| {
                files.set_adjacent_tab(
                    key,
                    label,
                    std::rc::Rc::new(move |window, cx| {
                        if let Some(id) = &agents_choice {
                            let _ = owner.update(cx, |view, cx| {
                                view.place_subagents(
                                    id.clone(),
                                    workspace::subagents::SubagentPlacement::Sidebar,
                                    window,
                                    cx,
                                );
                            });
                        }
                    }),
                    cx,
                );
            });
        }
        let sidebar_content = subagents.or_else(|| {
            files.map(|surface| div().flex_1().min_h_0().child(surface).into_any_element())
        });
        let workspace_controls = render_windows_controls(
            window,
            tokens,
            placement.owns_windows_controls(ChromeHeader::Workspace),
        );
        let weak = cx.weak_entity();
        let divider_held = self.shell.divider_held.clone();
        // Three panels host two handles, and the handle renderer runs once per
        // handle. A plain overwrite let the resting right handle clear the flag
        // the dragged left handle had just set, so the restore below snapped the
        // drawer back and the drag looked locked. Snapshot the previous frame's
        // aggregate, reset it, and OR every handle into it during layout.
        let divider_was_held = divider_held.get();
        divider_held.set(false);
        let layout =
            h_resizable("main-layout")
                .with_state(&self.shell.main_layout)
                .with_handle_appearance(std::rc::Rc::new(move |handle, _, _| {
                    divider_held.set(divider_held.get() || handle.is_active());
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
                    // Copy only the two widths the callback persists instead of
                    // cloning the state's whole size vector each resize.
                    let (session_width, workspace_width) = {
                        let state = state.read(cx);
                        let sizes = state.sizes();
                        if sizes.len() != 3 {
                            return;
                        }
                        (sizes[0].as_f32(), sizes[2].as_f32())
                    };
                    if let Some(view) = weak.upgrade() {
                        view.update(cx, |view, _| {
                            view.shell.shell_panels.session_width = session_width;
                            view.shell.shell_panels.workspace_width = workspace_width;
                        });
                    }
                })
                .child(
                    resizable_panel()
                        .visible(preferences.session_visible)
                        .size(px(preferences.session_width))
                        .size_range(px(280.)..px(600.))
                        // The drawer holds its width against flex distribution; the
                        // restore below covers the kit's proportional rescale.
                        .flex_none()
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
                        .flex_none()
                        .child(
                            div()
                                .size_full()
                                .v_flex()
                                .min_w_0()
                                // No header row of its own. The file panel's card starts
                                // at the pane inset on every side, so this pane adds no
                                // empty band above it. The row appears only where it has
                                // to host the native window controls.
                                .when_some(workspace_controls, |pane, controls| {
                                    pane.child(
                                        div()
                                            .h_flex()
                                            .min_h(TITLE_BAR_HEIGHT)
                                            .items_center()
                                            .gap(theme::spacing::XS)
                                            .px(theme::spacing::SM)
                                            .pt(theme::spacing::SM)
                                            .bg(tokens.outer_canvas)
                                            .child(self.render_window_drag_region(
                                                ChromeHeader::Workspace,
                                                cx,
                                            ))
                                            .pr_0()
                                            .child(controls),
                                    )
                                })
                                .when_some(sidebar_content, |pane, content| pane.child(content)),
                        ),
                );

        // A container resize rescales every panel proportionally, and that rescale
        // lands in the group's prepaint, after this render. Restore both drawers to
        // their persisted widths whenever they drifted; the conversation pane is the
        // flexible one, so it absorbs the difference. A held divider handle is a
        // drag in progress, which owns the widths until `on_resize` persists them.
        if !divider_was_held {
            self.shell.main_layout.update(cx, |state, cx| {
                // Snapshot the two drawer widths this render needs, then drop the
                // immutable borrow so `resize_panel` can take `&mut state`. This
                // runs every frame, so cloning the whole vector here was per-frame
                // heap traffic.
                let (session_width, workspace_width) = {
                    let sizes = state.sizes();
                    if sizes.len() != 3 {
                        return;
                    }
                    (sizes[0].as_f32(), sizes[2].as_f32())
                };
                if preferences.session_visible
                    && (session_width - preferences.session_width).abs() > 0.5
                {
                    state.resize_panel(0, px(preferences.session_width), window, cx);
                }
                if preferences.workspace_visible
                    && (workspace_width - preferences.workspace_width).abs() > 0.5
                {
                    state.resize_panel(2, px(preferences.workspace_width), window, cx);
                }
            });
        }

        #[cfg(test)]
        self.shell
            .shell_render_durations
            .borrow_mut()
            .push(render_started.elapsed());
        div()
            .size_full()
            .v_flex()
            .relative()
            .track_focus(&shell_focus)
            .on_action(cx.listener(
                |view, _: &crate::ui::settings::dialog::OpenSettings, window, cx| {
                    view.open_settings(window, cx);
                },
            ))
            .bg(tokens.outer_canvas)
            .text_color(tokens.on_surface)
            .child(div().flex_1().min_h_0().child(layout))
            // Floating shell notices paint last so no pane's clip can hide them.
            .when_some(self.render_toasts(cx), |root, toasts| root.child(toasts))
    }
}

/// Retained shell state owned by this UI feature.
pub(in crate::ui) struct ShellState {
    #[cfg(test)]
    pub(in crate::ui) shell_renders: std::cell::Cell<usize>,
    #[cfg(test)]
    pub(in crate::ui) shell_render_durations: std::cell::RefCell<Vec<std::time::Duration>>,
    pub(in crate::ui) shell_panels: ShellPanelPreferences,
    /// The shell's own resizable state.
    ///
    /// Owning it lets the shell correct a container-driven rescale: the kit
    /// rescales every panel proportionally when its container changes size, and a
    /// panel's recorded size then overrides the `.size(..)` passed on later
    /// renders, so a window resize would otherwise move both drawers.
    pub(in crate::ui) main_layout: Entity<gpui_kit::base::ResizableState>,
    /// Set while a divider handle is pressed or dragging.
    ///
    /// The handle's own state is the only public signal that a drag is in
    /// progress, and the drawer restore must not fight one.
    pub(in crate::ui) divider_held: std::rc::Rc<std::cell::Cell<bool>>,
    /// Shell-level toasts, oldest first.
    ///
    /// Errors accumulate here and render as a floating stack in the window's
    /// bottom-right corner, so several failures stay visible at once instead of
    /// the last write overwriting the rest.
    pub(in crate::ui) notices: Vec<ShellNotice>,
    pub(in crate::ui) notice_seq: u64,
    pub(in crate::ui) window_drag_armed: bool,
    pub(in crate::ui) project_name_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub(in crate::ui) project_description_input:
        gpui_kit::Entity<gpui_kit::component::input::InputState>,
}

/// Severity of one shell toast, which picks its accent icon and color.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::ui) enum NoticeKind {
    Error,
}

/// One dismissible shell toast.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::ui) struct ShellNotice {
    pub(in crate::ui) id: u64,
    pub(in crate::ui) kind: NoticeKind,
    pub(in crate::ui) message: String,
}
