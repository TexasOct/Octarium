use crate::*;
use gpui_kit::component::{
    IconName,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::component::{StyledExt as _, h_resizable, resizable_panel};
use gpui_kit::{prelude::*, *};
use minipi_ui::theme::{self, MaterialTokens};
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
mod tests {
    use super::{
        ShellAction, ShellLabels, ShellPanelPreferences, ShellSlots, ShellView, SubagentsLauncher,
    };
    use gpui_kit::component::StyledExt as _;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
        Render, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext, Window, div,
    };
    use std::{cell::RefCell, rc::Rc};
    struct Child;
    impl Render for Child {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    struct Tabs;
    impl Render for Tabs {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("fixture-center-tabs")
                .test_support()
                .h_flex()
                .flex_1()
                .min_w_0()
                .child(div().child("tab"))
        }
    }

    /// One shell window, optionally carrying the host's launcher projection.
    fn shell(
        cx: &mut TestAppContext,
        launcher: Option<SubagentsLauncher>,
    ) -> (Entity<ShellView>, &mut VisualTestContext) {
        let (view, cx) = bare_shell(cx);
        view.update(cx, |view, cx| view.set_subagents_launcher(launcher, cx));
        (view, cx)
    }

    fn bare_shell(cx: &mut TestAppContext) -> (Entity<ShellView>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            minipi_ui::theme::register_themes(cx);
            cx.set_reduce_motion(true);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let navigator = cx.new(|_| Child).into();
            let center = cx.new(|_| Child).into();
            ShellView::new(
                ShellSlots {
                    navigator,
                    center,
                    workspace: Some(cx.new(|_| Child).into()),
                },
                ShellLabels {
                    sessions: "Sessions".into(),
                    files: "Files".into(),
                    settings: "Settings".into(),
                    dismiss: "Dismiss".into(),
                    new_session: "New session".into(),
                    subagents: "Subagents".into(),
                },
                cx,
            )
        });
        (view, cx)
    }

    #[gpui_kit::test]
    fn workspace_header_and_drawer_menu_follow_live_divider_widths(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, MouseButton, point, px};
        let (view, cx) = bare_shell(cx);
        view.update(cx, |view, cx| {
            view.adopt_panel_preferences(
                ShellPanelPreferences {
                    session_width: 300.,
                    session_visible: true,
                    workspace_width: 320.,
                    workspace_visible: true,
                },
                cx,
            )
        });
        cx.simulate_resize(gpui_kit::size(px(1500.), px(900.)));
        for _ in 0..2 {
            cx.update(|window, cx| window.render_frame(cx));
        }
        let check = |cx: &mut VisualTestContext| {
            cx.update(|window, _| {
                let header = window.find("conversation-chrome").bounds();
                let content = window.find("workspace-window").bounds();
                let menu = window.find("drawer-menu").bounds();
                let drawer = window.find("subagents-drawer").bounds();
                assert_eq!(header.left(), content.left());
                assert_eq!(header.right(), content.right());
                assert_eq!(menu.left(), drawer.left());
                assert_eq!(menu.right(), drawer.right());
            })
        };
        check(cx);
        for (panel, delta) in [(0usize, 60.), (2, -60.)] {
            let before = view.read_with(cx, |view, cx| view.layout.read(cx).sizes()[panel]);
            let boundary = cx.update(|window, _| {
                let card = window
                    .find(if panel == 0 {
                        "sessions-pane"
                    } else {
                        "subagents-drawer"
                    })
                    .bounds();
                if panel == 0 {
                    card.right() + super::PANE_CARD_INSET
                } else {
                    card.left() - super::PANE_CARD_INSET * 2.
                }
            });
            let start = point(boundary - px(2.), px(200.));
            cx.simulate_mouse_move(start, None, Modifiers::default());
            cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
            cx.update(|window, cx| window.render_frame(cx));
            for offset in [delta / 2., delta] {
                cx.simulate_mouse_move(
                    point(start.x + px(offset), start.y),
                    Some(MouseButton::Left),
                    Modifiers::default(),
                );
                cx.update(|window, cx| window.render_frame(cx));
                check(cx);
            }
            let live = view.read_with(cx, |view, cx| view.layout.read(cx).sizes()[panel]);
            assert!(
                (live - before).abs() > px(10.),
                "divider must really resize while held"
            );
            cx.simulate_mouse_up(
                point(start.x + px(delta), start.y),
                MouseButton::Left,
                Modifiers::default(),
            );
            cx.update(|window, cx| window.render_frame(cx));
            check(cx);
            view.read_with(cx, |view, cx| {
                let saved = if panel == 0 {
                    view.panels.session_width
                } else {
                    view.panels.workspace_width
                };
                assert!((view.layout.read(cx).sizes()[panel].as_f32() - saved).abs() < 1.);
            });
        }
    }
    #[gpui_kit::test]
    fn the_workspace_heading_keeps_tabs_between_drag_region_and_controls(cx: &mut TestAppContext) {
        let (view, cx) = shell(cx, None);
        view.update(cx, |view, cx| {
            view.set_center_tabs(Some(cx.new(|_| Tabs).into()), cx)
        });
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(900.)));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, _| {
            assert!(
                window.try_find("open-subagents").is_none(),
                "no selected session means no launcher"
            );
            let band = window.find("conversation-pane-heading").bounds();
            let card = window.find("conversation-chrome").bounds();
            assert_eq!(card.size.height, crate::chrome::MAIN_CHROME_HEIGHT);
            assert_eq!(card.top(), band.top());
            assert_eq!(card.left() - band.left(), super::PANE_CARD_INSET);
            assert_eq!(card.left(), window.find("workspace-window").bounds().left());
            assert_eq!(
                card.right(),
                window.find("workspace-window").bounds().right()
            );
            // The tab row is inside the card, between the drag region and the
            // controls that follow it: the row is the card's elastic middle.
            let drag = window.find("conversation-window-drag-region").bounds();
            let tabs = window.find("fixture-center-tabs").bounds();
            let files = window.find("toggle-workspace-files").bounds();
            assert!(drag.top() >= card.top() && drag.bottom() <= card.bottom());
            assert!(tabs.top() >= card.top() && tabs.bottom() <= card.bottom());
            assert!(
                drag.right() <= tabs.left(),
                "the row starts after the drag region: {drag:?} {tabs:?}"
            );
            assert!(
                tabs.right() <= files.left(),
                "the right controls follow the row: {tabs:?} {files:?}"
            );
            assert!(card.left() <= drag.left() && files.right() <= card.right());
        });
    }

    #[gpui_kit::test]
    fn pane_cards_keep_the_eight_pixel_gutters_and_share_one_top(cx: &mut TestAppContext) {
        let (view, cx) = bare_shell(cx);
        view.update(cx, |view, cx| {
            view.adopt_panel_preferences(
                ShellPanelPreferences {
                    session_width: 300.,
                    session_visible: true,
                    workspace_width: 360.,
                    workspace_visible: true,
                },
                cx,
            )
        });
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(900.)));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, cx| window.render_frame(cx));
        let width = gpui_kit::px(1200.);
        cx.update(|window, _| {
            let sessions = window.find("sessions-pane").bounds();
            let workspace = window.find("workspace-window").bounds();
            let drawer = window.find("subagents-drawer").bounds();
            let gutter = minipi_ui::theme::spacing::SM;
            // Every pane card is one card in the same row: one top, one bottom,
            // and one gutter between neighbours and against the window edges.
            assert_eq!(sessions.top(), workspace.top());
            assert_eq!(sessions.top() + super::PANE_CARD_INSET, drawer.top());
            assert_eq!(sessions.top(), crate::chrome::main_chrome_strip_height());
            assert_eq!(sessions.bottom(), workspace.bottom());
            assert_eq!(sessions.bottom() - super::PANE_CARD_INSET, drawer.bottom());
            assert_eq!(sessions.left(), gutter);
            assert_eq!(workspace.left() - sessions.right(), gutter);
            assert_eq!(
                drawer.left() - workspace.right(),
                gutter + super::PANE_CARD_INSET
            );
            assert_eq!(width - drawer.right(), gutter);
            assert_eq!(
                width - drawer.right(),
                gpui_kit::px(900.) - drawer.bottom(),
                "drawer right and bottom window margins match"
            );
        });
    }

    #[gpui_kit::test]
    fn the_drawer_is_a_menu_card_and_a_content_card_over_the_right_pane(cx: &mut TestAppContext) {
        let (view, cx) = bare_shell(cx);
        let browser = cx.update(|_, cx| cx.new(|_| Child));
        view.update(cx, |view, cx| {
            view.adopt_panel_preferences(
                ShellPanelPreferences {
                    session_width: 300.,
                    session_visible: true,
                    workspace_width: 360.,
                    workspace_visible: true,
                },
                cx,
            );
            view.set_subagents_drawer(Some(browser.into()), cx);
        });
        assert_eq!(
            view.read_with(cx, |view, _| view.drawer_pane()),
            super::DrawerPane::Subagents,
            "arriving content opens the drawer on its own pane"
        );
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(900.)));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, _| {
            let menu = window.find("drawer-menu").bounds();
            let card = window.find("subagents-drawer").bounds();
            let workspace = window.find("workspace-window").bounds();
            let band = window.find("conversation-chrome").bounds();
            // Exactly one menu card, and it is the drawer's top card: same row
            // as the band's chrome card, same radius family and the same
            // left/right edges as the content card under it.
            assert_eq!(
                menu.size.height,
                crate::chrome::MAIN_CHROME_HEIGHT - crate::chrome::MAIN_CHROME_TOP_STEP
            );
            assert_eq!(menu.top(), band.top() + crate::chrome::MAIN_CHROME_TOP_STEP);
            assert_eq!(menu.left(), card.left());
            assert_eq!(menu.right(), card.right());
            assert_eq!(menu.size.width, card.size.width);
            assert_eq!(
                card.top() - menu.bottom(),
                minipi_ui::theme::spacing::SM,
                "the panes' gutter separates the two drawer cards"
            );
            assert_eq!(
                card.top(),
                crate::chrome::main_chrome_strip_height() + super::PANE_CARD_INSET
            );
            assert_eq!(
                card.size.height,
                workspace.size.height - super::PANE_CARD_INSET * 2.
            );
        });
    }

    #[gpui_kit::test]
    fn drawer_menu_switches_the_content_without_replacing_retained_views(cx: &mut TestAppContext) {
        let (view, cx) = bare_shell(cx);
        let browser = cx.update(|_, cx| cx.new(|_| Child));
        let browser = browser.into();
        view.update(cx, |view, cx| {
            view.set_subagents_drawer(Some(browser), cx);
        });
        let files = view.read_with(cx, |view, _| {
            view.slots.workspace.as_ref().map(|view| view.entity_id())
        });
        let identity = view.read_with(cx, |view, _| {
            view.subagents_drawer.as_ref().map(|view| view.entity_id())
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, cx| {
            assert_eq!(window.find("drawer-menu-files").label(), Some("Files"));
            assert_eq!(
                window.find("drawer-menu-subagents").label(),
                Some("Subagents")
            );
            window.click("drawer-menu-files", cx);
        });
        cx.update(|window, cx| window.render_frame(cx));
        view.read_with(cx, |view, _| {
            assert_eq!(view.drawer_pane(), super::DrawerPane::Files);
            assert_eq!(
                view.slots.workspace.as_ref().map(|view| view.entity_id()),
                files
            );
            assert_eq!(
                view.subagents_drawer.as_ref().map(|view| view.entity_id()),
                identity
            );
        });
        cx.update(|window, cx| window.click("drawer-menu-subagents", cx));
        cx.update(|window, cx| window.render_frame(cx));
        view.read_with(cx, |view, _| {
            assert_eq!(view.drawer_pane(), super::DrawerPane::Subagents);
            assert_eq!(
                view.subagents_drawer.as_ref().map(|view| view.entity_id()),
                identity,
                "switching panes never rebuilds the retained browser"
            );
        });
    }

    #[gpui_kit::test]
    fn restoring_drawer_choice_preserves_content_without_emitting_placement(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = bare_shell(cx);
        let browser = cx.update(|_, cx| cx.new(|_| Child));
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, action: &ShellAction, _| {
                sink.borrow_mut().push(action.clone())
            })
        });
        view.update(cx, |view, cx| {
            view.set_subagents_drawer(Some(browser.clone().into()), cx);
            view.restore_drawer(super::DrawerPane::Files, cx);
        });
        view.read_with(cx, |view, _| {
            assert_eq!(view.drawer_pane(), super::DrawerPane::Files);
            assert_eq!(
                view.subagents_drawer.as_ref().unwrap().entity_id(),
                browser.entity_id()
            );
        });
        view.update(cx, |view, cx| {
            view.restore_drawer(super::DrawerPane::Subagents, cx)
        });
        assert!(
            events.borrow().is_empty(),
            "passive workspace restore must not issue a new host command"
        );
        view.update(cx, |view, cx| {
            view.select_drawer(super::DrawerPane::Files, cx)
        });
        assert!(matches!(
            &events.borrow()[..],
            [ShellAction::SelectDrawer(super::DrawerPane::Files)]
        ));
    }

    #[gpui_kit::test]
    fn the_band_actions_emit_the_hosts_own_requests(cx: &mut TestAppContext) {
        let (view, cx) = bare_shell(cx);
        let browser = cx.update(|_, cx| cx.new(|_| Child));
        view.update(cx, |view, cx| {
            view.set_subagents_drawer(Some(browser.into()), cx)
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, action: &ShellAction, _| {
                sink.borrow_mut().push(action.clone())
            })
        });
        cx.update(|window, cx| window.render_frame(cx));
        for (id, expected) in [
            ("open-settings", "OpenSettings"),
            ("toggle-sessions", "ToggleSessions"),
            ("drawer-menu-files", "SelectDrawer(Files)"),
            ("drawer-menu-subagents", "SelectDrawer(Subagents)"),
            // Last: this one closes the drawer the two segments live in.
            ("toggle-workspace-files", "ToggleWorkspace"),
        ] {
            events.borrow_mut().clear();
            cx.update(|window, cx| window.click(id, cx));
            let seen = format!("{:?}", events.borrow());
            assert!(
                seen.contains(expected),
                "clicking {id} must report {expected}: {seen}"
            );
        }
    }

    #[gpui_kit::test]
    fn workspace_toggle_and_navigator_footer_keep_their_owners(cx: &mut TestAppContext) {
        let (view, cx) = bare_shell(cx);
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(900.)));
        for (visible, files_visible) in [(true, true), (false, true), (true, false), (false, false)]
        {
            view.update(cx, |view, cx| {
                let mut preferences = view.panel_preferences();
                preferences.session_visible = visible;
                preferences.workspace_visible = files_visible;
                preferences.workspace_width = 360.;
                view.adopt_panel_preferences(preferences, cx);
            });
            cx.update(|window, cx| window.render_frame(cx));
            cx.update(|window, cx| window.render_frame(cx));
            cx.update(|window, _| {
                assert!(window.try_find("create-session").is_none());
                let toggle = window.find("toggle-sessions").bounds();
                let workspace = window.find("workspace-window").bounds();
                assert_eq!(
                    toggle.top(),
                    window.find("toggle-workspace-files").bounds().top()
                );
                assert!(
                    toggle.left() >= workspace.left(),
                    "visible={visible}: toggle={toggle:?}, workspace={workspace:?}"
                );
                assert!(toggle.right() < workspace.right());
                assert_eq!(window.try_find("open-settings").is_some(), visible);
                if visible {
                    let footer = window.find("navigator-footer").bounds();
                    let settings = window.find("open-settings").bounds();
                    let navigator = window.find("sessions-pane").bounds();
                    assert_eq!(footer.bottom(), navigator.bottom());
                    assert!(settings.top() >= footer.top());
                }
            });
        }
    }

    #[cfg(target_os = "macos")]
    #[gpui_kit::test]
    fn fullscreen_reclaims_only_the_navigator_titlebar_space(cx: &mut TestAppContext) {
        let (_, cx) = bare_shell(cx);
        cx.update(|window, cx| window.render_frame(cx));
        let normal = cx.update(|window, _| window.find("sessions-pane").bounds());
        for fullscreen in [true, false] {
            cx.update(|window, cx| {
                window.toggle_fullscreen();
                assert_eq!(window.is_fullscreen(), fullscreen);
                window.render_frame(cx);
            });
            cx.update(|window, _| {
                let navigator = window.find("sessions-pane").bounds();
                assert_eq!(navigator.bottom(), normal.bottom());
                assert_eq!(
                    navigator.top(),
                    normal.top()
                        - if fullscreen {
                            crate::chrome::MAIN_CHROME_HEIGHT
                        } else {
                            gpui_kit::px(0.)
                        }
                );
                assert_eq!(window.find("workspace-window").bounds().top(), normal.top());
            });
        }
    }

    #[gpui_kit::test]
    fn subagents_menu_stays_inside_the_drawer_without_a_duplicate_chrome_launcher(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = shell(
            cx,
            Some(SubagentsLauncher {
                label: "Subagents".into(),
                count: 2,
                running: true,
                open: false,
            }),
        );
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, action: &ShellAction, _| {
                sink.borrow_mut().push(action.clone())
            })
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("toggle-workspace-files", cx);
            window.render_frame(cx);
        });
        cx.update(|window, _| {
            assert!(window.try_find("open-subagents").is_none());
            assert!(window.try_find("open-subagents-count").is_none());
            let menu = window.find("drawer-menu").bounds();
            let segment = window.find("drawer-menu-subagents").bounds();
            assert!(segment.left() >= menu.left() && segment.right() <= menu.right());
            assert!(segment.top() >= menu.top() && segment.bottom() <= menu.bottom());
        });
        cx.update(|window, cx| window.click("drawer-menu-subagents", cx));
        assert!(
            events.borrow().iter().any(|action| matches!(
                action,
                ShellAction::SelectDrawer(super::DrawerPane::Subagents)
            )),
            "the menu forwards the host's drawer request: {:?}",
            events.borrow()
        );
    }

    #[gpui_kit::test]
    fn retained_slots_survive_drawer_toggle(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            minipi_ui::theme::register_themes(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let navigator = cx.new(|_| Child).into();
            let center = cx.new(|_| Child).into();
            ShellView::new(
                ShellSlots {
                    navigator,
                    center,
                    workspace: None,
                },
                ShellLabels {
                    sessions: "Sessions".into(),
                    files: "Files".into(),
                    settings: "Settings".into(),
                    dismiss: "Dismiss".into(),
                    new_session: "New session".into(),
                    subagents: "Subagents".into(),
                },
                cx,
            )
        });
        let identity = view.read_with(cx, |v, _| v.slots.navigator.entity_id());
        view.update(cx, |v, cx| {
            let layout = v.layout.entity_id();
            let focus = v.focus.clone();
            v.hydrate_slots(v.slots.clone(), cx);
            v.hydrate_labels(v.labels.clone(), cx);
            v.adopt_panel_preferences(v.panel_preferences(), cx);
            v.show_notice(crate::NoticeKind::Info, "temporary".into(), cx);
            let temporary = v.notices.notices[0].id;
            v.dismiss_notice(temporary, cx);
            v.clear_notices(cx);
            // Original toast IDs below remain an independent fresh fixture.
            v.notices = Default::default();
            assert_eq!(v.layout.entity_id(), layout);
            assert_eq!(v.focus, focus);
            assert_eq!(v.slots.navigator.entity_id(), identity);
        });
        view.update(cx, |v, cx| {
            v.notices.push_banner("first failure".into());
            v.notices.push_banner("second failure".into());
            cx.notify();
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, cx| window.click("toggle-sessions", cx));
        cx.update(|window, cx| window.render_frame(cx));
        view.read_with(cx, |v, _| {
            assert!(!v.panels.session_visible);
            assert_eq!(v.slots.navigator.entity_id(), identity);
        });
        cx.update(|window, cx| window.click(("shell-toast-close", 1usize), cx));
        cx.update(|window, cx| window.render_frame(cx));
        view.read_with(cx, |v, _| {
            assert_eq!(v.notices.notices.len(), 1);
            assert_eq!(v.notices.latest_banner(), Some("second failure"));
            assert_eq!(v.slots.navigator.entity_id(), identity);
        });
        cx.update(|window, cx| window.click(("shell-toast-close", 2usize), cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("shell-toasts").is_none(),
                "empty overlay must not intercept pane input"
            );
        });
        view.read_with(cx, |v, _| assert!(v.notices.latest_banner().is_none()));
    }
}
