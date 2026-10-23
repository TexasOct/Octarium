//! Material appearance over Kit's engine; all creation actions are injected.
use gpui_kit::base::{InteractiveElementExt as _, ResizeHandleContext, Tab, Tabs};
use gpui_kit::component::{
    IconName, Selectable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    dock::{
        AnyDrag, BasePanelView, DockArea, DockAreaRenderer, DockContext, DockPlacement, DockSkin,
        DragPanel, DropIndicator, NodeId, PaneRef, PanelHandle, PanelId, PanelState,
        TabGroupContext, TabGroupRenderer, ToggleZoom,
    },
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, AnyElement, AnyView, App, AppContext as _, Axis, Context, Div, Empty,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, WeakEntity,
    Window, div, px, size,
};
use minipi_ui::theme::{self, MaterialTokens};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

type Action = dyn Fn(NodeId, &mut Window, &mut App);

/// The callback captures its original owner/scope. A NodeId is a UI insertion
/// target, never resource authority or a substitute for the owner's validation.
#[derive(Clone)]
pub struct DockAction {
    id: SharedString,
    label: SharedString,
    icon: IconName,
    invoke: Rc<Action>,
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
            invoke: Rc::new(invoke),
        }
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
                    gpui_kit::base::Button::new(format!("workspace-empty-{}", action.id))
                        .accessibility_label(action.label.clone())
                        .w_full()
                        .h(px(48.))
                        .px(theme::spacing::SM)
                        .rounded(theme::shape::CONTROL)
                        .bg(tokens.surface_container_low)
                        .text_color(tokens.on_surface)
                        .hover(move |style| style.bg(tokens.hover))
                        .on_click(move |_, window, cx| (action.invoke)(target, window, cx))
                        .child(
                            div()
                                .h_flex()
                                .w_full()
                                .items_center()
                                .gap(theme::spacing::SM)
                                .child(gpui_kit::component::Icon::new(action.icon).size(px(16.)))
                                .child(div().flex_1().child(action.label))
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
            .bg(MaterialTokens::current(cx).outer_canvas)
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
                    tokens.outer_canvas
                })
                .rounded(theme::shape::FULL)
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
            .p(theme::spacing::XS)
            .bg(MaterialTokens::current(cx).outer_canvas)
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
            .rounded_b(theme::shape::APPEARANCE_PANEL)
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
                Tab::new(visible_ix)
                    .selected(selected)
                    .set_position(visible_ix + 1, visible.len())
                    .h_flex()
                    .flex_shrink_0()
                    .min_w_0()
                    .max_w(px(240.))
                    .items_center()
                    .h(px(32.))
                    .px(theme::spacing::SM)
                    .rounded(theme::shape::CONTROL)
                    .text_size(theme::typography::LABEL_MEDIUM.size)
                    .line_height(theme::typography::LABEL_MEDIUM.line_height)
                    .text_color(tokens.on_surface_variant)
                    .styles(|styles| {
                        styles.selected(|style| {
                            style
                                .bg(tokens.primary_container)
                                .text_color(tokens.on_primary_container)
                        })
                    })
                    .hover(move |style| {
                        style.bg(if selected {
                            tokens.primary_container
                        } else {
                            tokens.hover
                        })
                    })
                    .child(panel_title(panel, window, cx))
                    .on_click({
                        let group = group.clone();
                        move |_, window, cx| group.select_tab(ix, window, cx)
                    })
                    .when(!group.is_collapsed() && group.is_draggable(), |tab| {
                        tab.when_some(group.drag_panel(ix, cx), |tab, drag| {
                            let panel = (*panel).clone();
                            tab.cursor_grab().on_drag(drag, move |drag, offset, _, cx| {
                                cx.stop_propagation();
                                drag.set_drag_offset(offset);
                                drag.set_preview_size(size(px(160.), px(32.)));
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
            .min_w(px(32.))
            .h(px(32.))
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
        let bar = Tabs::new("tab-bar")
            .h_flex()
            .items_center()
            .gap(theme::spacing::XS)
            .child(
                div().id("tabs").flex_1().min_w_0().overflow_hidden().child(
                    div()
                        .id("tabs-inner")
                        .h_flex()
                        .gap(theme::spacing::XS)
                        .overflow_x_scroll()
                        .lock_scroll_axis()
                        .track_scroll(&self.scroll)
                        .children(tabs)
                        .child(empty_space),
                ),
            );
        let bar = match style {
            TabBarStyle::Pane => bar
                .p(theme::spacing::SM)
                .rounded_t(theme::shape::APPEARANCE_PANEL)
                .bg(tokens.surface_container_low),
            // The host's card is this row's container: the strip is one row of
            // a card that already carries the fill, the radius and the inset,
            // so it draws only the 32 px control line inside it.
            TabBarStyle::Chrome => bar.h(px(32.)),
        };
        bar.when(!group.is_collapsed(), |bar| {
            bar.child(toolbar(&group, &self.actions, window, cx))
        })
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
    let panel = handle.map(|handle| handle.panel());
    let close = group
        .active_panel()
        .and_then(|panel| crate::panel::close_control(panel, cx));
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
    div()
        .id(("framework-tab-group", group.node().as_u64()))
        .test_support()
        .h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::spacing::XS)
        .occlude()
        .when_some(
            handle.and_then(|handle| handle.title_suffix(window, cx)),
            |bar, suffix| bar.child(suffix),
        )
        .when_some(
            handle.and_then(|handle| handle.toolbar_buttons(window, cx)),
            |bar, buttons| {
                bar.children(
                    buttons
                        .into_iter()
                        .map(|button| button.xsmall().ghost().tab_stop(false)),
                )
            },
        )
        .when(zoomed || toolbar_zoom, |bar| {
            bar.child(
                Button::new("zoom")
                    .xsmall()
                    .ghost()
                    .tab_stop(false)
                    .icon(if zoomed {
                        IconName::Minimize
                    } else {
                        IconName::Maximize
                    })
                    .tooltip(zoom_label.clone())
                    .accessibility_label(zoom_label)
                    .selected(zoomed)
                    .on_click({
                        let group = group.clone();
                        move |_, window, cx| group.toggle_zoom(window, cx)
                    }),
            )
        })
        .when_some(primary.clone(), |bar, action| {
            let target = group.node();
            if action.id.as_ref() != "new-session" {
                return bar.child(
                    Button::new(action.id.clone())
                        .primary()
                        .compact()
                        .icon(action.icon.clone())
                        .tooltip(action.label.clone())
                        .accessibility_label(action.label.clone())
                        .on_click(move |_, window, cx| (action.invoke)(target, window, cx)),
                );
            }
            let create_actions = menu_actions
                .iter()
                .filter(|action| action.id.as_ref() == "new-terminal")
                .cloned()
                .collect::<Vec<_>>();
            bar.child(
                Button::new(action.id.clone())
                    .primary()
                    .compact()
                    .icon(action.icon.clone())
                    .tooltip(action.label.clone())
                    .accessibility_label(action.label.clone())
                    .dropdown_menu(move |menu, _, _| {
                        let invoke = action.invoke.clone();
                        let mut menu = menu.item(
                            PopupMenuItem::new(action.label.clone())
                                .icon(action.icon.clone())
                                .on_click(move |_, window, cx| invoke(target, window, cx)),
                        );
                        for action in &create_actions {
                            let invoke = action.invoke.clone();
                            menu = menu.item(
                                PopupMenuItem::new(action.label.clone())
                                    .icon(action.icon.clone())
                                    .on_click(move |_, window, cx| invoke(target, window, cx)),
                            );
                        }
                        menu
                    }),
            )
        })
        .child(
            Button::new("framework-panel-menu")
                .xsmall()
                .ghost()
                .tab_stop(false)
                .icon(IconName::Ellipsis)
                .tooltip(options.clone())
                .accessibility_label(options)
                .dropdown_menu({
                    let target = group.node();
                    move |mut menu, window, cx| {
                        for action in primary
                            .iter()
                            .filter(|action| action.id.as_ref() == "new-session")
                            .chain(menu_actions.iter())
                        {
                            let invoke = action.invoke.clone();
                            menu = menu.item(
                                PopupMenuItem::new(action.label.clone())
                                    .icon(action.icon.clone())
                                    .on_click(move |_, window, cx| invoke(target, window, cx)),
                            );
                        }
                        menu.when_some(panel.clone(), |menu, panel| {
                            panel.dropdown_menu(menu, window, cx)
                        })
                        .separator()
                        .menu_with_icon_and_disabled(
                            menu_zoom_label.clone(),
                            if zoomed {
                                IconName::Minimize
                            } else {
                                IconName::Maximize
                            },
                            Box::new(ToggleZoom),
                            !menu_zoom,
                        )
                        .when_some(close.clone(), |menu, close| {
                            menu.separator().item(
                                PopupMenuItem::new(close.label)
                                    .icon(IconName::Close)
                                    .on_click(move |_, window, cx| (close.invoke)(window, cx)),
                            )
                        })
                    }
                })
                .anchor(Anchor::TopRight),
        )
}
struct TabDragPreview {
    panel: Arc<dyn BasePanelView>,
}
impl Render for TabDragPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        div()
            .w(px(160.))
            .h(px(32.))
            .h_flex()
            .items_center()
            .px(theme::spacing::SM)
            .rounded(theme::shape::CONTROL)
            .overflow_hidden()
            .bg(tokens.primary_container)
            .text_color(tokens.on_primary_container)
            .text_size(theme::typography::LABEL_MEDIUM.size)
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
mod split_tests {
    use super::*;
    use gpui_kit::component::dock::{BasePanel, DockLayout, Panel, PanelEvent};
    use gpui_kit::{EventEmitter, FocusHandle, Focusable, TestAppContext};
    struct Page(FocusHandle);
    impl EventEmitter<PanelEvent> for Page {}
    impl Focusable for Page {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.0.clone()
        }
    }
    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
    impl BasePanel for Page {
        fn panel_name(&self) -> &'static str {
            "SplitSample"
        }
    }
    impl Panel for Page {}
    #[gpui_kit::test]
    fn splitting_inactive_registration_preserves_identity_and_rejects_singleton_and_stale_group(
        cx: &mut TestAppContext,
    ) {
        cx.update(gpui_kit::init);
        let (area, cx) =
            cx.add_window_view(|window, cx| DockArea::new("split-test", None, window, cx));
        cx.update(|window, cx| {
            for placement in [
                gpui_kit::component::Placement::Right,
                gpui_kit::component::Placement::Bottom,
            ] {
                let first = cx.new(|cx| Page(cx.focus_handle()));
                let second = cx.new(|cx| Page(cx.focus_handle()));
                let view = gpui_kit::component::dock::panel_handle(first.clone());
                let focus = view.focus_handle(cx);
                let id = view.panel_id(cx);
                area.update(cx, |area, cx| {
                    area.set_center(
                        DockLayout::tabs()
                            .panel_view(view.clone(), cx)
                            .panel(second),
                        window,
                        cx,
                    )
                });
                let origin = area
                    .read(cx)
                    .layout(DockPlacement::Center)
                    .unwrap()
                    .find_panel_node(id)
                    .unwrap();
                split_registered(&area, &view, origin, placement, window, cx);
                let destination = area
                    .read(cx)
                    .layout(DockPlacement::Center)
                    .unwrap()
                    .find_panel_node(id)
                    .unwrap();
                assert_ne!(origin, destination);
                assert!(Arc::ptr_eq(area.read(cx).panel(id).unwrap(), &view));
                assert_eq!(view.focus_handle(cx), focus);
                let before = area.read(cx).dump(cx);
                split_registered(&area, &view, origin, placement, window, cx);
                split_registered(&area, &view, destination, placement, window, cx);
                assert_eq!(area.read(cx).dump(cx), before);
            }
        });
    }
}
