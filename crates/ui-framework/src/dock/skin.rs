//! Material appearance over Kit's engine; all creation actions are injected.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{
    Anchor, AnyElement, AnyView, App, AppContext as _, Axis, Context, Div, Empty,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, WeakEntity,
    Window,
    base::{InteractiveElementExt as _, ResizeHandleContext},
    component::{
        Icon, IconName, Selectable as _, Sizable as _, StyledExt as _,
        button::ButtonVariants as _,
        dock::{
            AnyDrag, BasePanelView, DockArea, DockAreaRenderer, DockContext, DockPlacement,
            DockSkin, DragPanel, DropIndicator, NodeId, PaneRef, PanelHandle, PanelId, PanelState,
            TabGroupContext, TabGroupRenderer,
        },
        menu::{PopupMenu, PopupMenuItem},
    },
    div,
    prelude::FluentBuilder as _,
    px, size,
};
use octarium_component::menu::{ContextMenuExt as _, DropdownMenu as _};
use octarium_ui_theme::{self as theme, MaterialTokens};

type Action = dyn Fn(NodeId, &mut Window, &mut App);

/// The callback captures its original owner/scope. A NodeId is a UI insertion
/// target, never resource authority or a substitute for the owner's validation.
#[derive(Clone)]
pub struct DockAction {
    id: SharedString,
    label: SharedString,
    icon: IconName,
    icon_data: Option<&'static [u8]>,
    invoke: Rc<Action>,
    shortcut: Option<octarium_component::shortcuts::Shortcut>,
}
impl DockAction {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: IconName,
        invoke: impl Fn(NodeId, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon,
            icon_data: None,
            invoke: Rc::new(invoke),
            shortcut: None,
        }
    }

    pub fn with_shortcut(mut self, shortcut: octarium_component::shortcuts::Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// Use an embedded product mark instead of the outline icon family.
    pub fn with_icon_data(mut self, data: &'static [u8]) -> Self {
        self.icon_data = Some(data);
        self
    }

    fn icon_element(&self) -> Icon {
        match self.icon_data {
            Some(data) => Icon::default().data(data),
            None => Icon::new(self.icon.clone()),
        }
    }

    fn menu_item(&self, target: NodeId) -> PopupMenuItem {
        let invoke = self.invoke.clone();
        octarium_component::menu::command_item_with_icon(
            format!("dock-command-{}", self.id),
            self.label.clone(),
            self.icon_element(),
            self.shortcut,
        )
        .on_click(move |_, window, cx| invoke(target, window, cx))
    }
}
struct Actions {
    empty_title: SharedString,
    primary: Option<DockAction>,
    menu: Vec<DockAction>,
    options: SharedString,
    zoom_in: SharedString,
    zoom_out: SharedString,
}
impl Default for Actions {
    fn default() -> Self {
        Self {
            empty_title: "Start in this workspace".into(),
            primary: None,
            menu: vec![],
            options: "Panel options".into(),
            zoom_in: "Zoom in".into(),
            zoom_out: "Zoom out".into(),
        }
    }
}
/// Shared retained header configuration. Replace caller-owned localized labels
/// and actions, then invalidate the host presentation; content is not rebuilt.
#[derive(Clone, Default)]
pub struct DockActions(Rc<RefCell<Actions>>);
impl DockActions {
    pub fn set_empty_title(&self, title: impl Into<SharedString>) {
        self.0.borrow_mut().empty_title = title.into();
    }
    pub(super) fn render_empty(&self, target: NodeId, cx: &App) -> Div {
        let (title, actions) = {
            let actions = self.0.borrow();
            (
                actions.empty_title.clone(),
                actions
                    .primary
                    .iter()
                    .chain(actions.menu.iter())
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        };
        let tokens = MaterialTokens::current(cx);
        super::center_placeholder_card(
            title,
            div()
                .v_flex()
                .gap(theme::spacing::XS)
                .children(actions.into_iter().map(|action| {
                    let id = action.id.clone();
                    let label = action.label.clone();
                    let icon = action.icon_element();
                    let invoke = action.invoke.clone();
                    octarium_component::controls::content_button(format!("workspace-empty-{id}"))
                        .accessibility_label(label.clone())
                        .w_full()
                        .h(px(48.))
                        .px(theme::spacing::SM)
                        .rounded(theme::shape::CONTROL)
                        .bg(tokens.surface_container_low)
                        .text_color(tokens.on_surface)
                        .hover(move |style| style.bg(tokens.hover))
                        .on_click(move |_, window, cx| invoke(target, window, cx))
                        .child(
                            div()
                                .h_flex()
                                .w_full()
                                .items_center()
                                .gap(theme::spacing::SM)
                                .child(icon.size(px(16.)))
                                .child(div().flex_1().child(label))
                                .child(
                                    gpui_kit::component::Icon::new(IconName::ChevronRight)
                                        .size(px(14.))
                                        .text_color(tokens.on_surface_variant),
                                ),
                        )
                })),
            cx,
        )
    }
    pub fn new(primary: Option<DockAction>, menu: Vec<DockAction>) -> Self {
        Self(Rc::new(RefCell::new(Actions {
            primary,
            menu,
            ..Actions::default()
        })))
    }
    pub fn set_actions(&self, primary: Option<DockAction>, menu: Vec<DockAction>) {
        let mut actions = self.0.borrow_mut();
        actions.primary = primary;
        actions.menu = menu;
    }
    pub fn set_labels(
        &self,
        options: impl Into<SharedString>,
        zoom_in: impl Into<SharedString>,
        zoom_out: impl Into<SharedString>,
    ) {
        let mut actions = self.0.borrow_mut();
        actions.options = options.into();
        actions.zoom_in = zoom_in.into();
        actions.zoom_out = zoom_out.into();
    }
}

/// Whether the host draws one group's tab row itself, outside the dock.
///
/// Only the center region's root group is eligible, and only once the host has
/// installed a strip for it; a split keeps every pane's own row. The dock then
/// paints no row at all for that one group, so the shell's top band and the
/// dock never show two copies of it.
#[derive(Clone, Default)]
pub(crate) struct HostedTabRow(Rc<Cell<bool>>);
impl HostedTabRow {
    pub(crate) fn install(&self) {
        self.0.set(true);
    }
    fn is_installed(&self) -> bool {
        self.0.get()
    }
}

pub struct MaterialDockSkin {
    stock: Rc<DockSkin>,
    actions: DockActions,
    area: Option<WeakEntity<DockArea>>,
    hosted: HostedTabRow,
}
impl MaterialDockSkin {
    pub fn new(actions: DockActions, cx: &mut Context<DockArea>) -> Rc<Self> {
        Self::hosting(actions, HostedTabRow::default(), cx)
    }
    pub(crate) fn hosting(
        actions: DockActions,
        hosted: HostedTabRow,
        cx: &mut Context<DockArea>,
    ) -> Rc<Self> {
        Rc::new(Self {
            stock: DockSkin::new(cx),
            actions,
            area: Some(cx.weak_entity()),
            hosted,
        })
    }
}
impl DockAreaRenderer for MaterialDockSkin {
    fn split_frame(&self, node: NodeId, _: Axis, _: &mut Window, cx: &mut App) -> Stateful<Div> {
        div()
            .id(("dock-split-frame", node.as_u64()))
            .bg(MaterialTokens::current(cx).surface)
    }
    fn render_split_handle(
        &self,
        handle: &ResizeHandleContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let tokens = MaterialTokens::current(cx);
        Some(
            div()
                .bg(if handle.is_active() {
                    tokens.focus
                } else {
                    tokens.outline_variant
                })
                .map(|line| match handle.axis() {
                    Axis::Horizontal => line.w(px(1.)).h_full(),
                    Axis::Vertical => line.h(px(1.)).w_full(),
                })
                .into_any_element(),
        )
    }
    fn render_dock(
        &self,
        dock: &DockContext,
        content: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.stock.render_dock(dock, content, window, cx)
    }
    fn build_placeholder(
        &self,
        state: &PanelState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<dyn BasePanelView>> {
        self.stock.build_placeholder(state, window, cx)
    }
    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(MaterialTabs {
            stock: self.stock.tab_group_renderer(),
            bar: TabBar::new(self.actions.clone()).with_area(self.area.clone()),
            area: self.area.clone(),
            hosted: self.hosted.clone(),
        })
    }
}
struct MaterialTabs {
    stock: Rc<dyn TabGroupRenderer>,
    bar: TabBar,
    area: Option<WeakEntity<DockArea>>,
    hosted: HostedTabRow,
}
impl MaterialTabs {
    /// The host already draws this exact row, so the dock paints none of it.
    fn hosts_row(&self, group: &TabGroupContext, cx: &App) -> bool {
        if !self.hosted.is_installed() {
            return false;
        }
        let Some(area) = self.area.as_ref().and_then(WeakEntity::upgrade) else {
            return false;
        };
        center_tabs_node(area.read(cx)) == Some(group.node())
    }
}
impl TabGroupRenderer for MaterialTabs {
    fn frame(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.stock
            .frame(group, window, cx)
            .p_0()
            .bg(MaterialTokens::current(cx).surface)
    }
    fn content_frame(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.stock
            .content_frame(group, window, cx)
            .pt_0()
            .rounded(px(0.))
            .overflow_hidden()
            .bg(MaterialTokens::current(cx).surface)
    }
    fn render_tab_bar(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if self.hosts_row(group, cx) {
            return Empty.into_any_element();
        }
        self.bar.render(group, TabBarStyle::Pane, window, cx)
    }
    fn render_active_panel(
        &self,
        panel: AnyView,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.stock.render_active_panel(panel, group, window, cx)
    }
    fn render_drop_indicator(
        &self,
        indicator: DropIndicator,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.stock.render_drop_indicator(indicator, window, cx)
    }
}

/// How much of the row's container a tab bar draws itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabBarStyle {
    /// Rendered inside a pane: the row carries the pane's gutter padding and
    /// container fill, so it reads as the pane's own heading.
    Pane,
    /// Rendered inside a card the host already owns — the window's top band —
    /// which supplies the fill and the inset, so the row paints neither.
    Chrome,
}

/// One tab row's presentation, shared by the in-dock bar and a host strip.
///
/// Behaviour stays with the [`TabGroupContext`] it is handed: those callbacks
/// belong to the group, so a row drawn elsewhere selects, drags, drops and
/// closes exactly as the dock's own copy would.
pub(crate) struct TabBar {
    area: Option<WeakEntity<DockArea>>,
    actions: DockActions,
    scroll: ScrollHandle,
    displayed: Cell<Option<PanelId>>,
}
impl TabBar {
    pub(crate) fn new(actions: DockActions) -> Self {
        Self {
            actions,
            area: None,
            scroll: ScrollHandle::new(),
            displayed: Cell::new(None),
        }
    }
    fn with_area(mut self, area: Option<WeakEntity<DockArea>>) -> Self {
        self.area = area;
        self
    }
    pub(crate) fn render(
        &self,
        group: &TabGroupContext,
        style: TabBarStyle,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let tokens = MaterialTokens::current(cx);
        let displayed = group.active_panel().map(|panel| panel.panel_id(cx));
        let visible: Vec<_> = group
            .panels()
            .iter()
            .enumerate()
            .filter(|(_, panel)| panel.visible(cx))
            .collect();
        if visible.is_empty() {
            self.displayed.set(None);
            return Empty.into_any_element();
        }
        let group = Rc::new(group.clone());
        if self.displayed.replace(displayed) != displayed
            && let Some(ix) = visible
                .iter()
                .position(|(_, panel)| Some(panel.panel_id(cx)) == displayed)
        {
            self.scroll.scroll_to_item(ix);
        }
        let tabs = visible
            .iter()
            .enumerate()
            .map(|(visible_ix, (ix, panel))| {
                let ix = *ix;
                let selected = !group.is_collapsed() && Some(panel.panel_id(cx)) == displayed;
                let tab = octarium_component::pane_tabs::themed_dock_tab(
                    visible_ix, selected, false, &tokens, cx,
                );
                tab.group(octarium_component::pane_tabs::dock_hover_group(
                    panel.view().entity_id(),
                ))
                .set_position(visible_ix + 1, visible.len())
                .child(panel_title(panel, window, cx))
                .on_click({
                    let group = group.clone();
                    move |_, window, cx| group.select_tab(ix, window, cx)
                })
                .when(!group.is_collapsed() && group.is_draggable(), |tab| {
                    tab.when_some(group.drag_panel(ix, cx), |tab, drag| {
                        let panel = (*panel).clone();
                        tab.cursor_grab()
                            .on_drag(drag, move |drag, offset, window, cx| {
                                cx.stop_propagation();
                                drag.set_drag_offset(offset);
                                drag.set_preview_size(size(
                                    gpui_kit::rems(15.).to_pixels(window.rem_size()),
                                    octarium_component::pane_tabs::PANE_ITEM_HEIGHT
                                        .to_pixels(window.rem_size()),
                                ));
                                cx.new(|_| TabDragPreview {
                                    panel: panel.clone(),
                                })
                            })
                    })
                })
                .when(!group.is_collapsed() && group.is_droppable(), |tab| {
                    tab.drag_over::<DragPanel>(|style, _, _, cx| {
                        style
                            .border_l_2()
                            .border_color(MaterialTokens::current(cx).focus)
                    })
                    .on_drop({
                        let group = group.clone();
                        move |drag: &DragPanel, window, cx| {
                            group.drop_panel(drag.clone(), Some(ix), true, window, cx);
                        }
                    })
                    .drag_over::<AnyDrag>(|style, _, _, cx| {
                        style.bg(MaterialTokens::current(cx).primary_container)
                    })
                    .on_drop({
                        let group = group.clone();
                        move |item: &AnyDrag, window, cx| {
                            group.drop_item(item.clone(), None, window, cx);
                        }
                    })
                })
                .context_menu({
                    let panel = (*panel).clone();
                    let group = group.clone();
                    let area = self.area.clone();
                    move |menu, window, cx| {
                        let menu = if let Some(handle) = PanelHandle::of(&panel) {
                            handle.panel().dropdown_menu(menu, window, cx)
                        } else {
                            menu
                        };
                        let menu = split_menu(
                            menu,
                            area.clone(),
                            panel.clone(),
                            group.node(),
                            group.panels().len() > 1,
                            cx,
                        );
                        if let Some(close) = crate::panel::close_control(&panel, cx) {
                            menu.separator().item(
                                PopupMenuItem::new(close.label)
                                    .icon(IconName::Close)
                                    .on_click(move |_, window, cx| (close.invoke)(window, cx)),
                            )
                        } else {
                            menu
                        }
                    }
                })
                .into_any_element()
            })
            .collect::<Vec<_>>();
        let empty_space = div()
            .id("tab-bar-empty-space")
            .test_support()
            .flex_1()
            .min_w_0()
            .h(octarium_component::pane_tabs::PANE_CONTROL_HEIGHT)
            .rounded(theme::shape::CONTROL)
            .when(!group.is_collapsed() && group.is_droppable(), |space| {
                space
                    .drag_over::<DragPanel>(|style, _, _, cx| {
                        style.bg(MaterialTokens::current(cx).primary_container)
                    })
                    .on_drop({
                        let group = group.clone();
                        move |drag: &DragPanel, window, cx| {
                            let ix = (drag.source() == group.node())
                                .then(|| group.panels().len().saturating_sub(1));
                            group.drop_panel(drag.clone(), ix, false, window, cx);
                        }
                    })
                    .drag_over::<AnyDrag>(|style, _, _, cx| {
                        style.bg(MaterialTokens::current(cx).primary_container)
                    })
                    .on_drop({
                        let group = group.clone();
                        move |item: &AnyDrag, window, cx| {
                            group.drop_item(item.clone(), None, window, cx);
                        }
                    })
            });
        let bar = octarium_component::pane_tabs::dock_tabs("tab-bar")
            .w_full()
            .min_w_0()
            .child(
                div()
                    .id("tabs")
                    .test_support()
                    .flex_shrink_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("tabs-inner")
                            .h_flex()
                            .gap(theme::spacing::XS)
                            .overflow_x_scroll()
                            .lock_scroll_axis()
                            .track_scroll(&self.scroll)
                            .children(tabs)
                            .test_support(),
                    ),
            )
            .when(!group.is_collapsed(), |bar| {
                bar.children(primary_action(&group, &self.actions))
            })
            // Only unused band space grows: the primary stays next to the
            // final fitting tab, while the remaining tools own the far edge.
            .child(empty_space);
        let band = match style {
            TabBarStyle::Pane => octarium_component::pane_tabs::pane_band("framework-tab-band", cx),
            // Hosted chrome supplies the outer inset and separator exactly once.
            TabBarStyle::Chrome => {
                octarium_component::pane_tabs::pane_control_tier("framework-tab-band")
            }
        };
        band.test_support()
            .w_full()
            .min_w_0()
            .child(bar.when(!group.is_collapsed(), |bar| {
                bar.child(toolbar(&group, &self.actions, window, cx))
            }))
            .into_any_element()
    }
}

/// The center region's root tab group, when the center is a single group.
///
/// A center installed from one described layout is a split wrapping that one
/// group, so single-child splits are transparent here: the group still fills
/// the whole region and its row is the region's one row. A center with a real
/// split has no such row — every pane keeps its own — and answers `None`.
pub(crate) fn center_tabs_node(area: &DockArea) -> Option<NodeId> {
    let mut node = area.layout(DockPlacement::Center)?.root();
    loop {
        match node.kind() {
            PaneRef::Tabs { .. } => return Some(node.id()),
            PaneRef::Split { children, .. } => match children {
                [only] => node = only,
                _ => return None,
            },
        }
    }
}
fn panel_title(panel: &Arc<dyn BasePanelView>, window: &mut Window, cx: &mut App) -> AnyElement {
    PanelHandle::of(panel)
        .map(|handle| handle.title(window, cx))
        .unwrap_or_else(|| panel.panel_name(cx).into_any_element())
}
/// The group's primary command belongs beside its tabs, not in the trailing tools.
fn primary_action(group: &Rc<TabGroupContext>, actions: &DockActions) -> Option<AnyElement> {
    let (action, menu_actions) = {
        let actions = actions.0.borrow();
        (actions.primary.clone()?, actions.menu.clone())
    };
    let target = group.node();
    let button = octarium_component::controls::chrome_icon_action(
        action.id.clone(),
        action.icon.clone(),
        action.label.clone(),
    )
    .size(octarium_component::pane_tabs::PANE_ITEM_HEIGHT)
    .flex_shrink_0();
    if action.id.as_ref() != "new-session" {
        return Some(
            button
                .on_click(move |_, window, cx| (action.invoke)(target, window, cx))
                .into_any_element(),
        );
    }
    let create_actions = menu_actions
        .into_iter()
        .filter(|action| {
            action.id.as_ref() == "new-terminal" || action.id.starts_with("new-terminal-")
        })
        .collect::<Vec<_>>();
    Some(
        button
            .dropdown_menu(move |menu, window, _| {
                let mut menu = octarium_component::menu::command_menu(menu, window)
                    .item(action.menu_item(target));
                for action in &create_actions {
                    menu = menu.item(action.menu_item(target));
                }
                menu
            })
            .into_any_element(),
    )
}

fn toolbar(
    group: &Rc<TabGroupContext>,
    actions: &DockActions,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let handle = group.active_panel().and_then(PanelHandle::of);
    let control = group
        .active_panel()
        .filter(|panel| panel.zoomable(cx))
        .and_then(PanelHandle::of)
        .and_then(|handle| handle.zoom_control(cx));
    let zoomed = group.is_zoomed();
    let toolbar_zoom = control.is_some_and(|control| control.toolbar_visible());
    let menu_zoom = control.is_some_and(|control| control.menu_visible());
    let panel = group
        .active_panel()
        .filter(|panel| crate::panel::has_group_menu(panel))
        .and_then(PanelHandle::of)
        .map(|handle| handle.panel());
    // Drop the configuration borrow before invoking any owner or panel callback.
    let (primary, menu_actions, options, zoom_label) = {
        let actions = actions.0.borrow();
        (
            actions.primary.clone(),
            actions.menu.clone(),
            actions.options.clone(),
            if zoomed {
                actions.zoom_out.clone()
            } else {
                actions.zoom_in.clone()
            },
        )
    };
    let menu_zoom_label = zoom_label.clone();
    octarium_component::pane_tabs::pane_control_tier(("framework-tab-group", group.node().as_u64()))
        .test_support()
        .gap(theme::spacing::XS)
        .occlude()
        .when_some(
            handle.and_then(|handle| handle.title_suffix(window, cx)),
            |bar, suffix| bar.child(suffix),
        )
        .when_some(
            handle.and_then(|handle| handle.toolbar_buttons(window, cx)),
            |bar, buttons| {
                bar.children(buttons.into_iter().map(|button| {
                    button
                        .with_size(gpui_kit::component::Size::Medium)
                        .size(octarium_component::pane_tabs::PANE_ITEM_HEIGHT)
                        .ghost()
                        .tab_stop(false)
                }))
            },
        )
        .when(zoomed || toolbar_zoom, |bar| {
            bar.child(
                octarium_component::controls::chrome_icon_action(
                    "zoom",
                    if zoomed {
                        IconName::Minimize
                    } else {
                        IconName::Maximize
                    },
                    zoom_label.clone(),
                )
                .size(octarium_component::pane_tabs::PANE_ITEM_HEIGHT)
                .tab_stop(false)
                .selected(zoomed)
                .on_click({
                    let group = group.clone();
                    move |_, window, cx| group.toggle_zoom(window, cx)
                }),
            )
        })
        .child(
            octarium_component::controls::chrome_icon_action(
                "framework-panel-menu",
                IconName::Ellipsis,
                options.clone(),
            )
            .size(octarium_component::pane_tabs::PANE_ITEM_HEIGHT)
            .dropdown_menu_with_anchor(Anchor::TopRight, {
                let target = group.node();
                let group = group.clone();
                move |menu, window, cx| {
                    let mut menu = octarium_component::menu::command_menu(menu, window);
                    for action in primary
                        .iter()
                        .filter(|action| action.id.as_ref() == "new-session")
                        .chain(menu_actions.iter())
                    {
                        menu = menu.item(action.menu_item(target));
                    }
                    // Each feature decides whether its commands belong here.
                    // Sessions keep Rename in the tab context menu only.
                    menu.when_some(panel.clone(), |menu, panel| {
                        panel.dropdown_menu(menu, window, cx)
                    })
                    .separator()
                    .item(
                        octarium_component::menu::command_item(
                            "dock-command-zoom",
                            menu_zoom_label.clone(),
                            if zoomed {
                                IconName::Minimize
                            } else {
                                IconName::Maximize
                            },
                            None,
                        )
                        .disabled(!menu_zoom)
                        .on_click({
                            let group = group.clone();
                            move |_, window, cx| {
                                if menu_zoom {
                                    group.toggle_zoom(window, cx);
                                }
                            }
                        }),
                    )
                }
            }),
        )
}
struct TabDragPreview {
    panel: Arc<dyn BasePanelView>,
}
impl Render for TabDragPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        div()
            .w(gpui_kit::rems(15.))
            .h(octarium_component::pane_tabs::PANE_ITEM_HEIGHT)
            .h_flex()
            .items_center()
            .px(theme::spacing::SM)
            .rounded(theme::shape::CONTROL)
            .overflow_hidden()
            .bg(tokens.primary_container)
            .text_color(tokens.on_primary_container)
            .text_size(theme::typography::DOCK_TITLE.size)
            .line_height(theme::typography::DOCK_TITLE.line_height)
            .opacity(0.9)
            .child(panel_title(&self.panel, window, cx))
    }
}

fn split_menu(
    mut menu: PopupMenu,
    area: Option<WeakEntity<DockArea>>,
    panel: Arc<dyn BasePanelView>,
    node: NodeId,
    enabled: bool,
    cx: &App,
) -> PopupMenu {
    let _ = cx;
    for (label, placement) in [
        ("Split right", gpui_kit::component::Placement::Right),
        ("Split below", gpui_kit::component::Placement::Bottom),
    ] {
        let area = area.clone();
        let panel = panel.clone();
        let label = if enabled {
            label.to_owned()
        } else {
            format!("{label} (requires another tab)")
        };
        let icon = if placement == gpui_kit::component::Placement::Right {
            gpui_kit::assets::IconName::Columns2
        } else {
            gpui_kit::assets::IconName::Rows2
        };
        menu = menu.item(
            PopupMenuItem::new(label)
                .icon(icon)
                .disabled(!enabled)
                .on_click(move |_, window, cx| {
                    let Some(area) = area.as_ref().and_then(WeakEntity::upgrade) else {
                        return;
                    };
                    split_registered(&area, &panel, node, placement, window, cx);
                }),
        );
    }
    menu
}

fn split_registered(
    area: &gpui_kit::Entity<DockArea>,
    panel: &Arc<dyn BasePanelView>,
    node: NodeId,
    placement: gpui_kit::component::Placement,
    window: &mut Window,
    cx: &mut App,
) {
    let panel_id = panel.panel_id(cx);
    let valid = area.read(cx).panel(panel_id).is_some_and(|current| Arc::ptr_eq(current, panel))
        && area.read(cx).layout(DockPlacement::Center).is_some_and(|tree| {
            tree.find_panel_node(panel_id) == Some(node)
                && tree.find_node(node).is_some_and(|node| matches!(node.kind(), PaneRef::Tabs { panels, .. } if panels.len() > 1))
        });
    if valid {
        area.update(cx, |area, cx| {
            area.split_at(node, panel_id, placement, window, cx)
        });
    }
}

#[cfg(test)]
mod tests;
