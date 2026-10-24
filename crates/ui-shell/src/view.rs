use crate::*;
use gpui_kit::component::{
    IconName,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::component::{StyledExt as _, h_resizable, resizable_panel};
use gpui_kit::{prelude::*, *};
use minipi_ui_theme::{self as theme, MaterialTokens};
fn icon_action(id: impl Into<ElementId>, icon: IconName, label: SharedString) -> Button {
    Button::new(id)
        .ghost()
        .compact()
        .icon(icon)
        .tooltip(label.clone())
        .accessibility_label(label)
}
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
    chrome_title: SharedString,
    subagents: Option<SubagentsLauncher>,
    /// The center pane's tab row, drawn in the top band by the host's dock.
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
    pub fn set_chrome_title(&mut self, title: SharedString, cx: &mut Context<Self>) {
        if self.chrome_title != title {
            self.chrome_title = title;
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
    /// Adopt the center pane's tab row, drawn in the top band instead of the
    /// dock. The row is a retained view: the same entity survives every layout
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
    /// The right drawer's menu card: one segmented container, exactly two
    /// segments, the selected one filled with `primary_container`.
    ///
    /// It is the drawer's top card, so it shares the drawer's width and radius
    /// inside the same resizable column as the content it switches.
    fn render_drawer_menu(
        &self,
        tokens: MaterialTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let segment = |id: &'static str, label: SharedString, pane: DrawerPane| {
            let active = self.drawer == pane;
            div()
                .id(id)
                .test_support()
                .h_flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .px(theme::spacing::SM)
                .gap(theme::spacing::XS)
                .min_w_0()
                .h_full()
                .rounded(theme::shape::CONTROL)
                .text_size(theme::typography::LABEL_MEDIUM.size)
                .text_color(if active {
                    tokens.on_primary_container
                } else {
                    tokens.on_surface_variant
                })
                .bg(if active {
                    tokens.primary_container
                } else {
                    tokens.surface_container_low
                })
                .hover(move |style| {
                    style.bg(if active {
                        tokens.primary_container
                    } else {
                        tokens.hover
                    })
                })
                .role(gpui_kit::Role::Button)
                .aria_label(label.clone())
                .child(div().flex_none().child(match pane {
                    DrawerPane::Files => IconName::File,
                    DrawerPane::Subagents => IconName::Bot,
                }))
                .child(div().min_w_0().truncate().child(label))
                .on_click(cx.listener(move |view, _, _, cx| view.select_drawer(pane, cx)))
        };
        div()
            .id("drawer-menu")
            .test_support()
            .h_flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(4.))
            .w_full()
            .h(MAIN_CHROME_HEIGHT - MAIN_CHROME_TOP_STEP)
            .p(theme::spacing::XS)
            .bg(tokens.surface_container_low)
            .rounded(MAIN_CHROME_RADIUS)
            .child(segment(
                "drawer-menu-files",
                self.labels.files.clone(),
                DrawerPane::Files,
            ))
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
                Button::new("new-terminal")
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
            chrome_title: "MiniPi".into(),
            drawer: DrawerPane::default(),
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
        let toolbar = div()
            .h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .child(
                icon_action(
                    "toggle-sessions",
                    if self.panels.session_visible {
                        IconName::PanelLeftClose
                    } else {
                        IconName::PanelLeftOpen
                    },
                    self.labels.sessions.clone(),
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.panels.session_visible = !view.panels.session_visible;
                    cx.emit(ShellAction::ToggleSessions);
                    cx.notify();
                })),
            );
        let files_toggle = div().flex_shrink_0().child(
            icon_action(
                "toggle-workspace-files",
                if self.panels.workspace_visible {
                    IconName::PanelRightClose
                } else {
                    IconName::PanelRightOpen
                },
                self.labels.files.clone(),
            )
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
        // Workspace chrome and Dock share the center panel's live width.
        let chrome = div()
            .id("conversation-chrome")
            .test_support()
            .h_flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .gap(MAIN_CHROME_GAP)
            .px(MAIN_CHROME_INSET)
            .pt(MAIN_CHROME_TOP_STEP)
            .h(MAIN_CHROME_HEIGHT)
            .bg(tokens.outer_canvas)
            .when(
                !self.panels.session_visible && cfg!(target_os = "macos") && !fullscreen,
                |d| d.pl(MACOS_TRAFFIC_LIGHT_INSET),
            )
            .child(toolbar)
            .child(
                div()
                    .id("chrome-title")
                    .test_support()
                    .aria_label(self.chrome_title.clone())
                    .min_w_0()
                    .max_w(px(240.))
                    .truncate()
                    .text_size(theme::typography::LABEL_MEDIUM.size)
                    .text_color(tokens.on_surface_variant)
                    .child(self.chrome_title.clone()),
            )
            .child(self.render_window_drag_region(cx))
            .when_some(self.center_tabs.clone(), |d, tabs| d.child(tabs))
            .child(files_toggle)
            .when_some(render_windows_controls(window, tokens, true), |d, c| {
                d.child(c)
            });
        // This heading belongs to the center column, not the window root.
        let band = div()
            .id("conversation-pane-heading")
            .test_support()
            .h_flex()
            .items_end()
            .flex_shrink_0()
            .w_full()
            .h(MAIN_CHROME_HEIGHT)
            .px(PANE_CARD_INSET)
            .child(chrome);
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
        let drawer_content = match self.drawer {
            DrawerPane::Files => self.slots.workspace.clone(),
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
                        // The gutter between two pane cards is the handle's
                        // hit area; the line keeps it visible there.
                        .bg(if handle.is_active() {
                            tokens.focus
                        } else {
                            tokens.outer_canvas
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
                    .child(pane_gutter(
                        div().relative().size_full().child(
                            div()
                                .id("sessions-pane")
                                .test_support()
                                .absolute()
                                .top(if fullscreen {
                                    theme::spacing::XS
                                } else {
                                    main_chrome_strip_height()
                                })
                                .bottom_0()
                                .left_0()
                                .right_0()
                                .v_flex()
                                .min_h_0()
                                .min_w_0()
                                .overflow_hidden()
                                .bg(tokens.outer_canvas)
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
                                        .p(theme::spacing::SM)
                                        .child(
                                            icon_action(
                                                "open-settings",
                                                IconName::Settings,
                                                self.labels.settings.clone(),
                                            )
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
                        .child(band)
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .pt(theme::spacing::XS)
                                .child(pane_gutter(
                                    // The workspace window is the pane card the right
                                    // drawer and its content card share a radius with.
                                    div()
                                        .id("workspace-window")
                                        .test_support()
                                        .size_full()
                                        .min_h_0()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .rounded(MAIN_CHROME_RADIUS)
                                        .bg(tokens.surface)
                                        .child(self.slots.center.clone()),
                                )),
                        ),
                ),
            )
            .child(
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
                                div()
                                    .w_full()
                                    .h(MAIN_CHROME_HEIGHT)
                                    .flex_shrink_0()
                                    .pt(MAIN_CHROME_TOP_STEP)
                                    .pl(PANE_CARD_INSET * 2.)
                                    .pr(PANE_CARD_INSET)
                                    .child(self.render_drawer_menu(tokens, cx)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .pt(theme::spacing::XS)
                                    .child(pane_gutter(
                                        div()
                                            .size_full()
                                            .min_h_0()
                                            .min_w_0()
                                            .pl(theme::spacing::XS)
                                            .py(theme::spacing::XS)
                                            .child(
                                                div()
                                                    .id("subagents-drawer")
                                                    .test_support()
                                                    .size_full()
                                                    .min_h_0()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .rounded(MAIN_CHROME_RADIUS)
                                                    .bg(tokens.surface)
                                                    .when_some(drawer_content, |card, content| {
                                                        card.child(
                                                            div()
                                                                .size_full()
                                                                .min_h_0()
                                                                .child(content),
                                                        )
                                                    }),
                                            ),
                                    )),
                            ),
                    ),
            );
        div()
            .size_full()
            .v_flex()
            .relative()
            .track_focus(&self.focus)
            .bg(tokens.outer_canvas)
            .text_color(tokens.on_surface)
            .child(div().flex_1().min_h_0().w_full().px(px(4.)).child(layout))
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

/// Two optional retained views are the same when they name the same entity.
fn same_view(left: &Option<AnyView>, right: &Option<AnyView>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => left.entity_id() == right.entity_id(),
        _ => false,
    }
}

/// A pane's card inset inside its resizable slot: half of the panes' gutter on
/// each inner side, so two neighbouring panes keep one full gutter between
/// their cards and the row's own padding completes the outer one.
/// Half of the panes' 8 px gutter: applied on every inner side of a pane slot,
/// two neighbouring panes keep one full gutter between their cards.
const PANE_CARD_INSET: Pixels = px(4.);

fn pane_gutter(pane: impl IntoElement) -> Div {
    div()
        .size_full()
        .min_h_0()
        .min_w_0()
        .px(PANE_CARD_INSET)
        .pb(PANE_CARD_INSET)
        .child(pane)
}

#[cfg(test)]
mod tests;
