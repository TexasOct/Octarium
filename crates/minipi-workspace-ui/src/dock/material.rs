//! Workspace appearance over the stock dock's layout and interaction engine.

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui_kit::base::{InteractiveElementExt as _, ResizeHandleContext, Tab, Tabs};
use gpui_kit::component::{
    IconName, Selectable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    dock::{
        AnyDrag, BasePanelView, ClosePanel, DockArea, DockAreaRenderer, DockContext, DockSkin,
        DragPanel, DropIndicator, NodeId, PanelHandle, PanelId, PanelState, TabGroupContext,
        TabGroupRenderer, ToggleZoom,
    },
    menu::DropdownMenu as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, AnyElement, AnyView, App, AppContext as _, Axis, Context, Div, Empty, Entity,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, Stateful,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px, size,
};

use crate::domain::settings::locale::SupportedLocale;
use crate::i18n::{I18n, message::MessageId};
use crate::theme::{self, MaterialTokens};
use minipi_domain::workspace::DOCK_STATE_VERSION;

#[derive(Clone)]
pub enum MaterialIntent {
    NewSession { target: NodeId },
    NewTerminal { target: NodeId },
}

/// Bind this sink once per retained workspace; the closure captures its scope.
#[derive(Clone)]
pub struct MaterialCallbacks(pub Rc<MaterialIntentSink>);
pub type MaterialIntentSink = dyn Fn(MaterialIntent, &mut Window, &mut App);

pub fn material_area<C: gpui_kit::AppContext>(
    callbacks: MaterialCallbacks,
    window: &mut Window,
    cx: &mut C,
) -> Entity<DockArea> {
    material_area_with_close_targets(
        callbacks,
        super::presentation::MaterialCloseTargets::default(),
        window,
        cx,
    )
}

pub fn material_area_with_close_targets<C: gpui_kit::AppContext>(
    callbacks: MaterialCallbacks,
    close_targets: super::presentation::MaterialCloseTargets,
    window: &mut Window,
    cx: &mut C,
) -> Entity<DockArea> {
    cx.new(|cx| {
        let stock = DockSkin::new(cx);
        DockArea::new("workspace-center", Some(DOCK_STATE_VERSION), window, cx).with_renderer(
            Rc::new(MaterialDockSkin {
                stock,
                owner: callbacks,
                close_targets,
            }),
        )
    })
}

struct MaterialDockSkin {
    stock: Rc<DockSkin>,
    owner: MaterialCallbacks,
    close_targets: super::presentation::MaterialCloseTargets,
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
        let color = if handle.is_active() {
            tokens.focus
        } else {
            tokens.outer_canvas
        };
        Some(
            div()
                .bg(color)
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
        Rc::new(MaterialTabGroup {
            stock: self.stock.tab_group_renderer(),
            owner: self.owner.clone(),
            scroll: ScrollHandle::new(),
            displayed: Cell::new(None),
            close_targets: self.close_targets.clone(),
        })
    }
}

struct MaterialTabGroup {
    stock: Rc<dyn TabGroupRenderer>,
    owner: MaterialCallbacks,
    scroll: ScrollHandle,
    displayed: Cell<Option<PanelId>>,
    close_targets: super::presentation::MaterialCloseTargets,
}

impl TabGroupRenderer for MaterialTabGroup {
    fn frame(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        // Insets belong inside each resizable slot; saved split sizes and the
        // engine's absolute resize hit areas keep their existing geometry.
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
            .rounded_b(theme::shape::PANEL)
            .overflow_hidden()
            .bg(MaterialTokens::current(cx).surface)
    }

    fn render_tab_bar(
        &self,
        group: &TabGroupContext,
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
        // Share one owned snapshot across the per-tab callbacks instead of
        // deep-copying the panel list into every closure.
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
                let title = panel_title(panel, window, cx);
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
                    .child(title)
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

        Tabs::new("tab-bar")
            .h_flex()
            .items_center()
            .gap(theme::spacing::XS)
            .p(theme::spacing::SM)
            .rounded_t(theme::shape::PANEL)
            .bg(tokens.surface_container_low)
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
            )
            .when(!group.is_collapsed(), |bar| {
                bar.child(toolbar(
                    &group,
                    window,
                    cx,
                    &self.owner,
                    &self.close_targets,
                ))
            })
            .into_any_element()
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

fn panel_title(panel: &Arc<dyn BasePanelView>, window: &mut Window, cx: &mut App) -> AnyElement {
    PanelHandle::of(panel)
        .map(|handle| handle.title(window, cx))
        .unwrap_or_else(|| panel.panel_name(cx).into_any_element())
}

fn toolbar(
    group: &Rc<TabGroupContext>,
    window: &mut Window,
    cx: &mut App,
    owner: &MaterialCallbacks,
    close_targets: &super::presentation::MaterialCloseTargets,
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
    let closable = group.is_closable();
    let typed_close = group
        .active_panel()
        .and_then(|panel| close_targets.action(panel.panel_id(cx), group.node(), cx));
    let panel = handle.map(|handle| handle.panel());
    let locale = SupportedLocale::from_candidate(&gpui_kit::component::locale())
        .unwrap_or(SupportedLocale::EnUs);
    let mut i18n = I18n::new(locale);
    let zoom_label = i18n.tr(
        if zoomed {
            MessageId::WorkspaceZoomOut
        } else {
            MessageId::WorkspaceZoomIn
        },
        &[],
    );
    let options_label = i18n.tr(MessageId::WorkspacePanelOptions, &[]);
    let close_label = i18n.tr(MessageId::WorkspaceCloseTab, &[]);
    let new_session_label = i18n.tr(MessageId::SessionNew, &[]);
    let new_terminal_label = i18n.tr(MessageId::TerminalNew, &[]);
    let menu_zoom_label = zoom_label.clone();

    div()
        .id(("workspace-tab-group", group.node().as_u64()))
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
        .child(
            // One session affordance per tab group, immediately left of the menu.
            Button::new("new-session")
                .primary()
                .compact()
                .icon(IconName::Plus)
                .tooltip(new_session_label.clone())
                .accessibility_label(new_session_label)
                .on_click({
                    let owner = owner.clone();
                    let target = group.node();
                    move |_, window, cx| {
                        (owner.0)(MaterialIntent::NewSession { target }, window, cx);
                    }
                }),
        )
        .child(
            Button::new("menu")
                .xsmall()
                .ghost()
                .tab_stop(false)
                .icon(IconName::Ellipsis)
                .tooltip(options_label.clone())
                .accessibility_label(options_label)
                .dropdown_menu({
                    let owner = owner.clone();
                    let target = group.node();
                    move |menu, window, cx| {
                        menu.item(
                            gpui_kit::component::menu::PopupMenuItem::new(
                                new_terminal_label.clone(),
                            )
                            .on_click({
                                let owner = owner.clone();
                                move |_, window, cx| {
                                    (owner.0)(MaterialIntent::NewTerminal { target }, window, cx);
                                }
                            }),
                        )
                        .separator()
                        .when_some(panel.clone(), |menu, panel| {
                            panel.dropdown_menu(menu, window, cx)
                        })
                        .separator()
                        .menu_with_disabled(
                            menu_zoom_label.clone(),
                            Box::new(ToggleZoom),
                            !menu_zoom,
                        )
                        .when(closable, |menu| {
                            menu.separator()
                                .menu(close_label.clone(), Box::new(ClosePanel))
                        })
                        .when_some(typed_close.clone(), |menu, close| {
                            menu.separator().item(
                                gpui_kit::component::menu::PopupMenuItem::new(close_label.clone())
                                    .on_click(move |_, window, cx| close(window, cx)),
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
