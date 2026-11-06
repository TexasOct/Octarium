use gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window,
    component::{Icon, IconName, StyledExt as _, h_resizable, resizable_panel},
    div,
    prelude::FluentBuilder,
    px, relative, rems,
};
use octarium_component::controls::icon_action;
use octarium_ui_theme::{self as theme, MaterialTokens};

use crate::*;

#[derive(Clone)]
pub struct ShellLabels {
    pub sessions: SharedString,
    pub files: SharedString,
    pub settings: SharedString,
    pub dismiss: SharedString,
    /// Tooltip available to host-owned session creation controls.
    pub new_session: SharedString,
    /// The drawer's 子代理 segment, and the subagents launcher's fallback copy.
    pub subagents: SharedString,
}

/// What the right drawer shows. The drawer is the right pane: the two segments
/// switch its content and the pane's toggle opens and closes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawerPane {
    /// The files surface the host mounted as the drawer's files content.
    #[default]
    Files,
    /// The host's retained Git inspector, separate from file browsing.
    Git,
    /// The host's subagents browser, when it has one to place here.
    Subagents,
}

#[derive(Clone)]
pub struct ShellSlots {
    pub navigator: AnyView,
    pub center: AnyView,
    pub workspace: Option<AnyView>,
}
/// Host projection of the docked Subagents panel for the top chrome.
///
/// The shell never discovers agents itself: the host supplies the label the dock
/// action already carries, the focused session's agent count and whether that
/// session's docked panel is mounted. `None` hides the launcher, which is the
/// state before a workspace session is selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentsLauncher {
    pub label: SharedString,
    pub count: usize,
    /// The projection reports a live execution; the count reads as active work.
    pub running: bool,
    /// The focused session's docked panel is mounted.
    pub open: bool,
}
#[derive(Clone, Debug)]
pub enum ShellAction {
    ToggleSessions,
    ToggleWorkspace,
    OpenSettings,
    OpenSubagents,
    CreateSession,
    CreateTerminal,
    DismissNotice(u64),
    PanelsResized(ShellPanelPreferences),
    /// The right drawer's segmented menu asked for a different content.
    SelectDrawer(DrawerPane),
}
impl EventEmitter<ShellAction> for ShellView {}

pub struct ShellView {
    slots: ShellSlots,
    labels: ShellLabels,
    workspace_context_visible: bool,
    chrome_title: SharedString,
    chrome_project: Option<SharedString>,
    git_context: Option<AnyView>,
    git_drawer: Option<AnyView>,
    subagents: Option<SubagentsLauncher>,
    /// The center pane's retained tab row, below the window chrome.
    center_tabs: Option<AnyView>,
    /// The drawer's subagents content, when the host has a browser to place.
    subagents_drawer: Option<AnyView>,
    drawer: DrawerPane,
    panels: ShellPanelPreferences,
    notices: ShellState,
    pub(crate) window_drag_armed: bool,
    divider_held: std::rc::Rc<std::cell::Cell<bool>>,
    layout: Entity<gpui_kit::base::ResizableState>,
    focus: FocusHandle,
}
impl ShellView {
    /// Host-owned, retained branch/worktree context. Shell knows no Git state.
    pub fn set_git_context(&mut self, context: Option<AnyView>, cx: &mut Context<Self>) {
        if !same_view(&self.git_context, &context) {
            self.git_context = context;
            cx.notify();
        }
    }
    /// Mount Git without changing the user's current drawer selection.
    pub fn set_git_drawer(&mut self, git: Option<AnyView>, cx: &mut Context<Self>) {
        if same_view(&self.git_drawer, &git) {
            return;
        }
        if git.is_none() && self.drawer == DrawerPane::Git {
            self.drawer = DrawerPane::Files;
        }
        self.git_drawer = git;
        cx.notify();
    }
    pub fn git_visible(&self) -> bool {
        self.workspace_context_visible
            && self.panels.workspace_visible
            && self.drawer == DrawerPane::Git
            && self.git_drawer.is_some()
    }
    /// Hide workspace-only chrome and omit the drawer without changing retained
    /// pane preferences. The host restores this when leaving an unbound page.
    pub fn set_workspace_context_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.workspace_context_visible != visible {
            self.workspace_context_visible = visible;
            cx.notify();
        }
    }

    pub fn set_chrome_title(&mut self, title: SharedString, cx: &mut Context<Self>) {
        if self.chrome_title != title {
            self.chrome_title = title;
            cx.notify();
        }
    }
    /// Supplies the active workspace's real owning project, when available.
    pub fn set_chrome_project(&mut self, project: Option<SharedString>, cx: &mut Context<Self>) {
        if self.chrome_project != project {
            self.chrome_project = project;
            cx.notify();
        }
    }
    /// Adopts host-retained views without reconstructing shell layout or focus.
    pub fn hydrate_slots(&mut self, slots: ShellSlots, cx: &mut Context<Self>) {
        self.slots = slots;
        cx.notify();
    }
    pub fn hydrate_labels(&mut self, labels: ShellLabels, cx: &mut Context<Self>) {
        self.labels = labels;
        cx.notify();
    }
    /// Adopts the host's launcher projection. Repainting only happens when the
    /// projection really changed, because hosts refresh it on every host tick.
    pub fn set_subagents_launcher(
        &mut self,
        launcher: Option<SubagentsLauncher>,
        cx: &mut Context<Self>,
    ) {
        if self.subagents == launcher {
            return;
        }
        self.subagents = launcher;
        cx.notify();
    }
    pub fn subagents_launcher(&self) -> Option<&SubagentsLauncher> {
        self.subagents.as_ref()
    }
    /// Adopt the center pane's tab row, drawn below window chrome instead of
    /// inside the dock. The row is retained: the same entity survives every layout
    /// change, so tab identity, drag state and focus are never rebuilt here.
    pub fn set_center_tabs(&mut self, tabs: Option<AnyView>, cx: &mut Context<Self>) {
        if same_view(&self.center_tabs, &tabs) {
            return;
        }
        self.center_tabs = tabs;
        cx.notify();
    }
    /// Adopt the drawer's subagents content. Arriving content opens the drawer
    /// on that pane, which is the state a launch or a placement request asks
    /// for; retiring it returns the open drawer to its files content.
    pub fn set_subagents_drawer(&mut self, browser: Option<AnyView>, cx: &mut Context<Self>) {
        if same_view(&self.subagents_drawer, &browser)
            && !(browser.is_none() && self.drawer == DrawerPane::Subagents)
        {
            return;
        }
        if browser.is_some() {
            self.drawer = DrawerPane::Subagents;
            self.panels.workspace_visible = true;
        } else if self.drawer == DrawerPane::Subagents {
            self.drawer = DrawerPane::Files;
        }
        self.subagents_drawer = browser;
        cx.notify();
    }
    /// The drawer's selected content. The host owns the switch so a launcher or
    /// a placement request can select the subagents pane explicitly.
    pub fn drawer_pane(&self) -> DrawerPane {
        self.drawer
    }
    /// Effective Files presentation, independent of workspace selection authority.
    pub fn files_visible(&self) -> bool {
        self.workspace_context_visible
            && self.panels.workspace_visible
            && self.drawer == DrawerPane::Files
            && self.slots.workspace.is_some()
    }
    /// Restore the host's retained workspace choice without issuing a new
    /// placement command. User actions continue through `select_drawer`.
    pub fn restore_drawer(&mut self, pane: DrawerPane, cx: &mut Context<Self>) {
        if self.drawer != pane {
            self.drawer = pane;
            cx.notify();
        }
    }
    pub fn select_drawer(&mut self, pane: DrawerPane, cx: &mut Context<Self>) {
        if self.drawer == pane {
            return;
        }
        self.drawer = pane;
        cx.emit(ShellAction::SelectDrawer(pane));
        cx.notify();
    }
    /// Compact inset track with neutral raised selection. Kit buttons retain
    /// keyboard activation, focus and controlled toggle semantics.
    fn render_drawer_menu(
        &self,
        tokens: MaterialTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let segment = |id: &'static str, label: SharedString, pane: DrawerPane| {
            let icon = match pane {
                DrawerPane::Files => gpui_kit::assets::IconName::FileText,
                DrawerPane::Git => gpui_kit::assets::IconName::GitBranch,
                DrawerPane::Subagents => gpui_kit::assets::IconName::Bot,
            };
            octarium_component::controls::segmented_choice(id, self.drawer == pane, &tokens, cx)
                .h(octarium_component::pane_tabs::PANE_ITEM_HEIGHT)
                .px_2()
                .py_0()
                .child(Icon::new(icon).size(theme::typography::CHROME_ICON))
                .child(
                    div()
                        .id(format!("{id}-label"))
                        .test_support()
                        .min_w_0()
                        .text_size(theme::typography::DOCK_TITLE.size)
                        .line_height(theme::typography::DOCK_TITLE.line_height)
                        .truncate()
                        .child(label.clone()),
                )
                .tooltip(label.clone())
                .accessibility_label(label)
                .on_click(cx.listener(move |view, _, _, cx| view.select_drawer(pane, cx)))
        };
        div()
            .id("drawer-menu")
            .test_support()
            .h_flex()
            .items_center()
            .flex_shrink_0()
            .min_w_0()
            .max_w_full()
            .gap_0p5()
            .p_0p5()
            .border_1()
            .border_color(tokens.outline_variant)
            .bg(tokens.surface_container)
            .rounded(theme::shape::SEGMENTED_CONTAINER)
            .child(segment(
                "drawer-menu-files",
                self.labels.files.clone(),
                DrawerPane::Files,
            ))
            .when(self.git_drawer.is_some(), |menu| {
                menu.child(segment("drawer-menu-git", "Git".into(), DrawerPane::Git))
            })
            .when(
                self.subagents.is_some() || self.subagents_drawer.is_some(),
                |menu| {
                    menu.child(segment(
                        "drawer-menu-subagents",
                        self.labels.subagents.clone(),
                        DrawerPane::Subagents,
                    ))
                },
            )
    }
    pub fn adopt_panel_preferences(
        &mut self,
        preferences: ShellPanelPreferences,
        cx: &mut Context<Self>,
    ) {
        self.panels = preferences;
        cx.notify();
    }
    pub fn panel_preferences(&self) -> ShellPanelPreferences {
        self.panels
    }
    pub fn show_notice(&mut self, kind: NoticeKind, message: String, cx: &mut Context<Self>) {
        self.notices.push_notice(kind, message);
        cx.notify();
    }
    pub fn clear_notices(&mut self, cx: &mut Context<Self>) {
        self.notices.clear_banner();
        cx.notify();
    }
    pub fn dismiss_notice(&mut self, id: u64, cx: &mut Context<Self>) {
        self.notices.dismiss_notice(id);
        cx.notify();
    }
    pub fn creation_controls(
        &self,
        session_label: SharedString,
        terminal_label: SharedString,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .h_flex()
            .child(
                icon_action("create-session", IconName::Plus, session_label)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ShellAction::CreateSession))),
            )
            .child(
                octarium_component::controls::button("new-terminal")
                    .outline()
                    .compact()
                    .label(terminal_label)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ShellAction::CreateTerminal))),
            )
    }
    /// Host-owned localized empty/loading projection; no acquisition policy runs here.
    pub fn placeholder(title: SharedString, hint: SharedString) -> Div {
        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(title)
            .child(hint)
    }
    pub fn new(slots: ShellSlots, labels: ShellLabels, cx: &mut Context<Self>) -> Self {
        Self {
            slots,
            labels,
            subagents: None,
            center_tabs: None,
            subagents_drawer: None,
            chrome_title: "Octarium".into(),
            chrome_project: None,
            git_context: None,
            git_drawer: None,
            drawer: DrawerPane::default(),
            workspace_context_visible: true,
            panels: ShellPanelPreferences::default(),
            notices: ShellState::default(),
            window_drag_armed: false,
            divider_held: Default::default(),
            layout: cx.new(|_| gpui_kit::base::ResizableState::default()),
            focus: cx.focus_handle(),
        }
    }
}
impl Focusable for ShellView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        let fullscreen = cfg!(target_os = "macos") && window.is_fullscreen();
        // Synchronize before allocating the brand, so live drag geometry wins over
        // the saved preference while the divider is held.
        let held = self.divider_held.clone();
        let was_held = held.replace(false);
        if !was_held {
            self.layout.update(cx, |state, cx| {
                let sizes = state.sizes();
                if sizes.len() != 3 {
                    return;
                }
                let left = sizes[0].as_f32();
                let right = sizes[2].as_f32();
                if self.panels.session_visible && (left - self.panels.session_width).abs() > 0.5 {
                    state.resize_panel(0, px(self.panels.session_width), window, cx);
                }
                if self.panels.workspace_visible
                    && (right - self.panels.workspace_width).abs() > 0.5
                {
                    state.resize_panel(2, px(self.panels.workspace_width), window, cx);
                }
            });
        }
        let navigator_width = self
            .layout
            .read(cx)
            .sizes()
            .first()
            .copied()
            .filter(|width| *width > px(0.))
            .unwrap_or(px(self.panels.session_width));
        let chrome_leading = if cfg!(target_os = "macos") && !fullscreen {
            MACOS_TRAFFIC_LIGHT_INSET
        } else {
            MAIN_CHROME_INSET
        };
        let toolbar = div()
            .h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .child(
                octarium_component::controls::chrome_icon_action(
                    "toggle-sessions",
                    if self.panels.session_visible {
                        IconName::PanelLeftClose
                    } else {
                        IconName::PanelLeftOpen
                    },
                    self.labels.sessions.clone(),
                )
                // The native 42px band is a physical boundary, even at large rem.
                .max_w(px(32.))
                .max_h(px(32.))
                .on_click(cx.listener(|view, _, _, cx| {
                    view.panels.session_visible = !view.panels.session_visible;
                    cx.emit(ShellAction::ToggleSessions);
                    cx.notify();
                })),
            );
        let files_toggle = div().flex_shrink_0().child(
            octarium_component::controls::chrome_icon_action(
                "toggle-workspace-files",
                if self.panels.workspace_visible {
                    IconName::PanelRightClose
                } else {
                    IconName::PanelRightOpen
                },
                self.labels.files.clone(),
            )
            .max_w(px(32.))
            .max_h(px(32.))
            .on_click(cx.listener(|view, _, _, cx| {
                view.panels.workspace_visible = !view.panels.workspace_visible;
                cx.emit(ShellAction::ToggleWorkspace);
                cx.notify();
            })),
        );
        let toasts = self
            .notices
            .notices
            .iter()
            .map(|notice| {
                let id = notice.id;
                div()
                    .id(("shell-toast", id as usize))
                    .h_flex()
                    .p(px(12.))
                    .bg(tokens.surface_container_high)
                    .border_1()
                    .border_color(tokens.outline_variant)
                    .rounded(theme::shape::OVERLAY)
                    .shadow_lg()
                    .gap(px(8.))
                    .text_color(tokens.on_surface)
                    .child(
                        div()
                            .text_color(if notice.kind == NoticeKind::Error {
                                tokens.error
                            } else {
                                tokens.primary
                            })
                            .child(if notice.kind == NoticeKind::Error {
                                IconName::CircleX
                            } else {
                                IconName::Info
                            }),
                    )
                    .child(div().flex_1().min_w_0().child(notice.message.clone()))
                    .child(
                        icon_action(
                            ("shell-toast-close", id as usize),
                            IconName::Close,
                            self.labels.dismiss.clone(),
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.notices.dismiss_notice(id);
                            cx.emit(ShellAction::DismissNotice(id));
                            cx.notify();
                        })),
                    )
            })
            .collect::<Vec<_>>();
        // Window chrome spans every pane; Dock/drawer bands belong below it.
        let chrome = div()
            .id("conversation-chrome")
            .test_support()
            .h_flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .gap(MAIN_CHROME_GAP)
            .px(MAIN_CHROME_INSET)
            .py_0()
            // Reserve only the separately painted bottom hairline. Controls
            // share the remaining row's centre instead of a one-sided top step.
            .pb(MAIN_CHROME_DIVIDER_HEIGHT)
            .h(MAIN_CHROME_HEIGHT)
            .bg(tokens.surface_container_high)
            .when(cfg!(target_os = "macos") && !fullscreen, |d| {
                d.pl(MACOS_TRAFFIC_LIGHT_INSET)
            })
            .child(
                div()
                    .id("window-brand-allocation")
                    .test_support()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .flex_shrink_0()
                    .min_w(rems(6.))
                    .gap_2()
                    .when(self.panels.session_visible, |brand| {
                        brand.w(navigator_width - chrome_leading)
                    })
                    .child(window_wordmark()),
            )
            // The navigation toggle belongs to the content chrome, immediately
            // after the real sidebar boundary, before the breadcrumb.
            .child(toolbar)
            .when_some(
                self.chrome_project
                    .clone()
                    .filter(|_| self.workspace_context_visible),
                |chrome, project| {
                    chrome
                        .child(
                            div()
                                .id("chrome-project")
                                .test_support()
                                .aria_label(project.clone())
                                .min_w_0()
                                .max_w(rems(12.))
                                .truncate()
                                .text_sm()
                                .text_color(tokens.on_surface_variant)
                                .child(project),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(tokens.on_surface_variant)
                                .child("/"),
                        )
                },
            )
            .when(self.workspace_context_visible, |chrome| {
                chrome.child(workspace_breadcrumb(self.chrome_title.clone(), tokens))
            })
            .when(self.workspace_context_visible, |chrome| {
                chrome.when_some(self.git_context.clone(), |chrome, context| {
                    chrome.child(
                        div()
                            .id("chrome-git-context")
                            .test_support()
                            .min_w_0()
                            .max_w(rems(20.))
                            .child(context),
                    )
                })
            })
            .child(self.render_window_drag_region(cx))
            .when(self.workspace_context_visible, |chrome| {
                chrome.child(files_toggle)
            })
            .when_some(render_windows_controls(window, tokens, true), |d, c| {
                d.child(c)
            });
        // Native controls and the one drag region have one window-wide owner.
        let band = div()
            .id("conversation-pane-heading")
            .test_support()
            .relative()
            .h_flex()
            .items_end()
            .flex_shrink_0()
            .w_full()
            .h(MAIN_CHROME_HEIGHT)
            .child(chrome)
            // One physical hairline spans the entire native band. Keeping it
            // inside the fixed-height owner preserves the drag/control geometry.
            .child(
                div()
                    .id("window-chrome-divider")
                    .test_support()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(MAIN_CHROME_DIVIDER_HEIGHT)
                    .bg(tokens.outline),
            );
        let drawer_content = match self.drawer {
            DrawerPane::Files => self.slots.workspace.clone(),
            DrawerPane::Git => self.git_drawer.clone(),
            DrawerPane::Subagents => self.subagents_drawer.clone(),
        };
        let layout = h_resizable("main-layout")
            .with_state(&self.layout)
            .with_handle_appearance(std::rc::Rc::new(move |handle, _, _| {
                held.set(held.get() || handle.is_active());
                Some(
                    div()
                        .h_full()
                        .w(px(1.))
                        // A hairline separates continuous panes; Kit retains
                        // the wider resize hit target independently.
                        .bg(if handle.is_active() {
                            tokens.focus
                        } else {
                            tokens.outline_variant
                        })
                        .into_any_element(),
                )
            }))
            .on_resize(cx.listener(
                |view, state: &Entity<gpui_kit::base::ResizableState>, _, cx| {
                    let sizes = state.read(cx).sizes();
                    if sizes.len() == 3 {
                        view.panels.session_width = sizes[0].as_f32();
                        view.panels.workspace_width = sizes[2].as_f32();
                        cx.emit(ShellAction::PanelsResized(view.panels));
                    }
                },
            ))
            .child(
                resizable_panel()
                    .visible(self.panels.session_visible)
                    .size(px(self.panels.session_width))
                    .size_range(px(280.)..px(600.))
                    .flex_none()
                    .child(pane_surface(
                        div().relative().size_full().child(
                            div()
                                .id("sessions-pane")
                                .test_support()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .right_0()
                                .v_flex()
                                .min_h_0()
                                .min_w_0()
                                .overflow_hidden()
                                .bg(tokens.surface_container_low)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_h_0()
                                        .overflow_hidden()
                                        .child(self.slots.navigator.clone()),
                                )
                                .child(
                                    div()
                                        .id("navigator-footer")
                                        .test_support()
                                        .flex_shrink_0()
                                        .px_3()
                                        .py_3()
                                        .child(div().id("navigator-footer-divider").test_support()
                                            .h(px(1.)).mb_3().bg(tokens.outline_variant))
                                        .child(
                                            octarium_component::controls::quiet_action(
                                                "open-settings",
                                            )
                                            .w_full()
                                            .h(theme::typography::NAVIGATION_ROW_HEIGHT)
                                            .px_2()
                                            .text_color(tokens.on_surface_variant)
                                            .child(
                                                div()
                                                    .h_flex()
                                                    .w_full()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .id("settings-icon")
                                                            .test_support()
                                                            .size(theme::typography::NAVIGATION_ICON)
                                                            .flex_shrink_0()
                                                            .child(
                                                                Icon::new(IconName::Settings).size(
                                                                    theme::typography::NAVIGATION_ICON,
                                                                ),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("settings-label")
                                                            .test_support()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .text_size(
                                                                theme::typography::NAVIGATION_LABEL.size,
                                                            )
                                                            .line_height(
                                                                theme::typography::NAVIGATION_LABEL.line_height,
                                                            )
                                                            .truncate()
                                                            .child(self.labels.settings.clone()),
                                                    )
                                                    .child(div().id("settings-shortcut").test_support()
                                                        .flex_shrink_0()
                                                        .text_size(theme::typography::CHROME_SECONDARY.size)
                                                        .child(octarium_component::shortcuts::Shortcut::OpenSettings.hint())),
                                            )
                                            .accessibility_label(self.labels.settings.clone())
                                            .on_click(
                                                cx.listener(|_, _, _, cx| {
                                                    cx.emit(ShellAction::OpenSettings)
                                                }),
                                            ),
                                        ),
                                ),
                        ),
                    )),
            )
            .child(
                resizable_panel().size_range(px(480.)..Pixels::MAX).child(
                    div()
                        .id("workspace-column")
                        .test_support()
                        .v_flex()
                        .size_full()
                        .min_h_0()
                        .min_w_0()
                        .when_some(self.center_tabs.clone(), |column, tabs| {
                            column.child(
                                octarium_component::pane_tabs::pane_band("center-tab-band", cx)
                                    .test_support()
                                    .child(
                                        octarium_component::pane_tabs::pane_control_tier(
                                            "center-control-tier",
                                        )
                                        .child(tabs),
                                    ),
                            )
                        })
                        .child(
                            div().flex_1().min_h_0().child(pane_surface(
                                // The work area is continuous, not an inset card.
                                div()
                                    .id("workspace-window")
                                    .test_support()
                                    .size_full()
                                    .min_h_0()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .bg(tokens.surface)
                                    .child(self.slots.center.clone()),
                            )),
                        ),
                ),
            )
            .when(self.workspace_context_visible, |layout| layout.child(
                resizable_panel()
                    .visible(self.panels.workspace_visible)
                    .size(px(self.panels.workspace_width))
                    .size_range(px(180.)..px(480.))
                    .flex_none()
                    .child(
                        div()
                            .id("drawer-column")
                            .test_support()
                            .v_flex()
                            .size_full()
                            .min_h_0()
                            .min_w_0()
                            .child(
                                octarium_component::pane_tabs::pane_band("drawer-heading", cx)
                                    .test_support()
                                    .w_full()
                                    .child(
                                        octarium_component::pane_tabs::pane_control_tier("drawer-control-tier")
                                            .test_support()
                                            .max_w_full()
                                            .child(self.render_drawer_menu(tokens, cx)),
                                    ),
                            )
                            .child(
                                div().flex_1().min_h_0().child(pane_surface(
                                    div().size_full().min_h_0().min_w_0().child(
                                        div()
                                            .id("subagents-drawer")
                                            .test_support()
                                            .size_full()
                                            .min_h_0()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .bg(tokens.surface_container_high)
                                            .when_some(drawer_content, |card, content| {
                                                card.child(
                                                    div().size_full().min_h_0().child(content),
                                                )
                                            }),
                                    ),
                                )),
                            ),
                    ),
            ));
        div()
            .size_full()
            .v_flex()
            .relative()
            .track_focus(&self.focus)
            .bg(tokens.outer_canvas)
            .text_color(tokens.on_surface)
            .child(band)
            .child(div().flex_1().min_h_0().w_full().child(layout))
            .when(!self.notices.notices.is_empty(), |root| {
                root.child(
                    div()
                        .id("shell-toasts")
                        .test_support()
                        .absolute()
                        .bottom(px(16.))
                        .right(px(16.))
                        .w(px(380.))
                        .max_w(relative(0.92))
                        .v_flex()
                        .gap(px(8.))
                        .children(toasts),
                )
            })
    }
}

/// Local chrome roles: brand leads; real current workspace outranks its project.
fn window_wordmark() -> impl IntoElement + Styled {
    div()
        .id("window-brand")
        .test_support()
        .flex_shrink_0()
        .text_size(rems(17. / 16.))
        .font_bold()
        .child("octarium")
}

fn workspace_breadcrumb(title: SharedString, tokens: MaterialTokens) -> impl IntoElement + Styled {
    div()
        .id("chrome-title")
        .test_support()
        .aria_label(title.clone())
        .min_w_0()
        .max_w(rems(15.))
        .truncate()
        .text_size(rems(14. / 16.))
        .font_semibold()
        .text_color(tokens.on_surface)
        .child(title)
}

/// Two optional retained views are the same when they name the same entity.
fn same_view(left: &Option<AnyView>, right: &Option<AnyView>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => left.entity_id() == right.entity_id(),
        _ => false,
    }
}

/// A continuous pane occupies its entire resizable slot, with no card gutter.
fn pane_surface(pane: impl IntoElement) -> Div {
    div().size_full().min_h_0().min_w_0().child(pane)
}

#[cfg(test)]
mod tests;
