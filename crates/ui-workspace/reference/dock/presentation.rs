//! Resource-neutral tab presentation with captured close identity.
use std::{any::Any, sync::Arc};

use gpui_kit::{
    AnyElement, AnyView, App, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    WeakEntity, Window,
    component::{
        StyledExt as _,
        button::Button,
        dock::{
            BasePanelView, NodeId, Panel, PanelControl, PanelHandle, PanelId, PanelState,
            PanelView, TabGroup, TitleStyle,
        },
        menu::PopupMenu,
    },
    div,
    prelude::FluentBuilder as _,
};
use octarium_domain::workspace::WorkspaceTabKey;

/// Menu associations retain no resources. Entries refer to the exact wrapper
/// registration, and clicks revalidate both that registration and its host.
#[derive(Clone, Default)]
pub struct MaterialCloseTargets(
    Arc<std::sync::Mutex<std::collections::HashMap<PanelId, std::sync::Weak<Presentation>>>>,
);
impl MaterialCloseTargets {
    pub(crate) fn action(
        &self,
        panel: PanelId,
        group: NodeId,
        cx: &App,
    ) -> Option<Arc<MenuCloseAction>> {
        let registration = self
            .0
            .lock()
            .expect("close targets lock")
            .get(&panel)?
            .upgrade()?;
        if !registration.panel.closable(cx)
            || *registration.group.lock().expect("panel group lock") != Some(group)
        {
            return None;
        }
        let targets = self.clone();
        let request = CloseRequest {
            key: registration.key.clone(),
            panel,
            group: Some(group),
            registered: registration
                .registered
                .lock()
                .expect("registration lock")
                .as_ref()?
                .upgrade()?,
            unavailable: registration.unavailable.clone(),
            saved_slot_key: registration.saved_slot_key.clone(),
            remove_registered: registration.remove_registered.clone(),
        };
        Some(Arc::new(move |window, cx| {
            let current = targets
                .0
                .lock()
                .expect("close targets lock")
                .get(&panel)
                .and_then(std::sync::Weak::upgrade);
            if !current
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &registration))
                || *registration.group.lock().expect("panel group lock") != Some(group)
                || !registration.panel.closable(cx)
            {
                return;
            }
            (registration.sink)(request.clone(), window, cx);
        }))
    }
}
pub(crate) type MenuCloseAction = dyn Fn(&mut Window, &mut App) + Send + Sync;

/// Retained, finite presentation values. Updating labels never replaces the
/// registered panel or changes its focus or resource identity.
#[derive(Clone)]
pub struct PresentationLabels(Arc<std::sync::Mutex<Labels>>);
struct Labels {
    close: SharedString,
    unavailable: Option<SharedString>,
    formatter: Option<Arc<UnavailableTitleFormatter>>,
}
pub type UnavailableTitleFormatter = dyn Fn(&str) -> SharedString + Send + Sync;
impl PresentationLabels {
    pub fn new(close: SharedString, unavailable: Option<SharedString>) -> Self {
        Self(Arc::new(std::sync::Mutex::new(Labels {
            close,
            unavailable,
            formatter: None,
        })))
    }
    /// The host invalidates its mounted Dock after resolving locale changes.
    pub fn update(&self, close: SharedString, unavailable: Option<SharedString>) {
        *self.0.lock().expect("presentation labels lock") = Labels {
            close,
            unavailable,
            formatter: None,
        };
    }
    /// Display-only name formatting, resolved by the host's current locale.
    /// The host invalidates the mounted Dock after this update.
    pub fn update_formatter(&self, close: SharedString, formatter: Arc<UnavailableTitleFormatter>) {
        *self.0.lock().expect("presentation labels lock") = Labels {
            close,
            unavailable: None,
            formatter: Some(formatter),
        };
    }
}

#[derive(Clone)]
pub struct CloseRequest {
    pub key: Option<WorkspaceTabKey>,
    pub panel: PanelId,
    pub group: Option<NodeId>,
    registered: Arc<dyn BasePanelView>,
    unavailable: Option<Entity<crate::registration::placeholder::PlaceholderPanel>>,
    saved_slot_key: Option<WorkspaceTabKey>,
    remove_registered: Arc<RegisteredRemoval>,
}
type RegisteredRemoval =
    dyn Fn(&Entity<gpui_kit::component::dock::DockArea>, &mut Window, &mut App) + Send + Sync;
impl CloseRequest {
    pub(crate) fn remove_registered_from(
        &self,
        area: &Entity<gpui_kit::component::dock::DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.key.is_none() || !self.is_current_in(area, cx) {
            return false;
        }
        (self.remove_registered)(area, window, cx);
        true
    }
    pub(crate) fn is_current_in(
        &self,
        area: &Entity<gpui_kit::component::dock::DockArea>,
        cx: &App,
    ) -> bool {
        area.read(cx)
            .panel(self.panel)
            .is_some_and(|view| self.matches(view))
    }
    pub fn is_unavailable(&self) -> bool {
        self.unavailable.is_some()
    }
    /// Captured from the existing saved-leaf decoder, never inferred from a
    /// future payload. This does not authorize pending-work cancellation.
    pub fn unavailable_saved_key(&self) -> Option<&WorkspaceTabKey> {
        self.saved_slot_key.as_ref()
    }
    pub(crate) fn remove_unavailable_from(
        &self,
        area: &Entity<gpui_kit::component::dock::DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(panel) = &self.unavailable else {
            return false;
        };
        if self.key.is_some()
            || self.panel != panel.entity_id().into()
            || !self.is_current_in(area, cx)
        {
            return false;
        }
        area.update(cx, |area, cx| area.remove_panel(panel.clone(), window, cx));
        true
    }
    pub(crate) fn matches(&self, view: &Arc<dyn BasePanelView>) -> bool {
        Arc::ptr_eq(&self.registered, view)
    }
}
pub type CloseSink = dyn Fn(CloseRequest, &mut Window, &mut App) + Send + Sync;

/// Set before the first saved restoration; existing live views are never
/// recreated to retrofit presentation. The host owns locale resolution and
/// invalidates its Dock after updating the retained labels.
#[derive(Clone)]
pub struct PlaceholderPresentation {
    pub labels: PresentationLabels,
    pub sink: Arc<CloseSink>,
    pub close_targets: MaterialCloseTargets,
}

pub(crate) fn unavailable_view(
    panel: Entity<crate::registration::placeholder::PlaceholderPanel>,
    saved_slot_key: Option<WorkspaceTabKey>,
    config: &PlaceholderPresentation,
) -> Arc<dyn BasePanelView> {
    build(
        panel.clone(),
        None,
        config.labels.clone(),
        config.sink.clone(),
        Some(&config.close_targets),
        Some(panel),
        saved_slot_key,
    )
}

struct Presentation {
    panel: Arc<dyn PanelView>,
    key: Option<WorkspaceTabKey>,
    labels: PresentationLabels,
    sink: Arc<CloseSink>,
    group: Arc<std::sync::Mutex<Option<NodeId>>>,
    registered: std::sync::Mutex<Option<std::sync::Weak<dyn BasePanelView>>>,
    unavailable: Option<Entity<crate::registration::placeholder::PlaceholderPanel>>,
    saved_slot_key: Option<WorkspaceTabKey>,
    remove_registered: Arc<RegisteredRemoval>,
}

/// The sink is bound once to the original workspace/acquisition scope.
pub fn panel_view<P: Panel>(
    panel: Entity<P>,
    key: Option<WorkspaceTabKey>,
    close_label: SharedString,
    sink: Arc<CloseSink>,
) -> Arc<dyn BasePanelView> {
    panel_view_with_labels(panel, key, PresentationLabels::new(close_label, None), sink)
}

/// `key == None` associates an unavailable slot by its exact mounted PanelId.
/// The sink remains bound to the original workspace/acquisition scope.
pub fn panel_view_with_labels<P: Panel>(
    panel: Entity<P>,
    key: Option<WorkspaceTabKey>,
    labels: PresentationLabels,
    sink: Arc<CloseSink>,
) -> Arc<dyn BasePanelView> {
    build(panel, key, labels, sink, None, None, None)
}

pub fn panel_view_with_menu<P: Panel>(
    panel: Entity<P>,
    key: Option<WorkspaceTabKey>,
    labels: PresentationLabels,
    sink: Arc<CloseSink>,
    targets: &MaterialCloseTargets,
) -> Arc<dyn BasePanelView> {
    build(panel, key, labels, sink, Some(targets), None, None)
}

fn build<P: Panel>(
    panel: Entity<P>,
    key: Option<WorkspaceTabKey>,
    labels: PresentationLabels,
    sink: Arc<CloseSink>,
    targets: Option<&MaterialCloseTargets>,
    unavailable: Option<Entity<crate::registration::placeholder::PlaceholderPanel>>,
    saved_slot_key: Option<WorkspaceTabKey>,
) -> Arc<dyn BasePanelView> {
    let id = panel.entity_id().into();
    let removal_panel = panel.clone();
    let presentation = Arc::new(Presentation {
        remove_registered: Arc::new(move |area, window, cx| {
            area.update(cx, |area, cx| {
                area.remove_panel(removal_panel.clone(), window, cx)
            })
        }),
        panel: Arc::new(panel),
        key,
        labels,
        sink,
        group: Arc::new(std::sync::Mutex::new(None)),
        registered: std::sync::Mutex::new(None),
        unavailable,
        saved_slot_key,
    });
    if let Some(targets) = targets {
        targets
            .0
            .lock()
            .expect("close targets lock")
            .insert(id, Arc::downgrade(&presentation));
    }
    let view: Arc<dyn BasePanelView> = Arc::new(PanelHandle::from_view(presentation.clone()));
    *presentation.registered.lock().expect("registration lock") = Some(Arc::downgrade(&view));
    view
}

impl BasePanelView for Presentation {
    fn panel_name(&self, cx: &App) -> &'static str {
        self.panel.panel_name(cx)
    }
    fn panel_id(&self, cx: &App) -> PanelId {
        self.panel.panel_id(cx)
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
    fn zoomable(&self, cx: &App) -> bool {
        self.panel.zoomable(cx)
    }
    fn visible(&self, cx: &App) -> bool {
        self.panel.visible(cx)
    }
    fn set_active(&self, active: bool, window: &mut Window, cx: &mut App) {
        self.panel.set_active(active, window, cx);
    }
    fn set_zoomed(&self, zoomed: bool, window: &mut Window, cx: &mut App) {
        self.panel.set_zoomed(zoomed, window, cx);
    }
    fn on_added_to(&self, group: WeakEntity<TabGroup>, window: &mut Window, cx: &mut App) {
        // Kit calls this hook while updating TabGroup itself. Resolve its node
        // after the effect scope ends instead of reentering that entity lease.
        let captured = self.group.clone();
        let added = group.clone();
        cx.defer(move |cx| {
            *captured.lock().expect("panel group lock") =
                added.upgrade().map(|group| group.read(cx).node());
        });
        self.panel.on_added_to(group, window, cx);
    }
    fn on_removed(&self, window: &mut Window, cx: &mut App) {
        *self.group.lock().expect("panel group lock") = None;
        self.panel.on_removed(window, cx);
    }
    fn view(&self) -> AnyView {
        self.panel.view()
    }
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.panel.focus_handle(cx)
    }
    fn dump(&self, cx: &App) -> PanelState {
        self.panel.dump(cx)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
impl PanelView for Presentation {
    fn tab_name(&self, _: &App) -> Option<SharedString> {
        None
    }
    fn title(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let request = CloseRequest {
            key: self.key.clone(),
            panel: self.panel.panel_id(cx),
            group: *self.group.lock().expect("panel group lock"),
            registered: self
                .registered
                .lock()
                .expect("registration lock")
                .as_ref()
                .and_then(std::sync::Weak::upgrade)
                .expect("mounted presentation registration"),
            unavailable: self.unavailable.clone(),
            saved_slot_key: self.saved_slot_key.clone(),
            remove_registered: self.remove_registered.clone(),
        };
        let sink = self.sink.clone();
        let (close_label, unavailable, formatter) = {
            let labels = self.labels.0.lock().expect("presentation labels lock");
            (
                labels.close.clone(),
                labels.unavailable.clone(),
                labels.formatter.clone(),
            )
        };
        let unavailable = formatter
            .map(|format| format(&self.panel.dump(cx).panel_name))
            .or(unavailable);
        let title = unavailable
            .clone()
            .map(IntoElement::into_any_element)
            .unwrap_or_else(|| self.panel.title(window, cx));
        let hovered = window.use_keyed_state(
            ("workspace-title-hover", self.panel.view().entity_id()),
            cx,
            |_, _| false,
        );
        let title_hovered = *hovered.read(cx);
        div()
            .id(("workspace-tab-title", self.panel.view().entity_id()))
            .relative()
            .h_flex()
            .flex_auto()
            .min_w(octarium_component::pane_tabs::PANE_ITEM_HEIGHT)
            .h(octarium_component::pane_tabs::PANE_ITEM_HEIGHT)
            .items_center()
            .on_hover(move |value, window, cx| {
                let changed = hovered.update(cx, |hovered, _| {
                    let changed = *hovered != *value;
                    *hovered = *value;
                    changed
                });
                if changed {
                    window.refresh();
                }
            })
            .child(
                div()
                    .id(("workspace-unavailable-title", self.panel.view().entity_id()))
                    .test_support()
                    .min_w_0()
                    .truncate()
                    .when_some(unavailable, |title, label| {
                        title.role(gpui_kit::Role::Label).aria_value(label)
                    })
                    .child(title),
            )
            .child(octarium_component::pane_tabs::dock_close_overlay(
                self.panel.view().entity_id(),
                title_hovered,
                octarium_component::pane_tabs::dock_close_button(
                    ("workspace-tab-close", self.panel.view().entity_id()),
                    octarium_component::pane_tabs::dock_hover_group(self.panel.view().entity_id()),
                    close_label.clone(),
                    title_hovered,
                )
                .flex_shrink_0()
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    sink(request.clone(), window, cx);
                }),
                window,
                cx,
            ))
            .into_any_element()
    }
    fn title_style(&self, cx: &App) -> Option<TitleStyle> {
        self.panel.title_style(cx)
    }
    fn title_suffix(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.panel.title_suffix(window, cx)
    }
    fn toolbar_buttons(&self, window: &mut Window, cx: &mut App) -> Option<Vec<Button>> {
        self.panel.toolbar_buttons(window, cx)
    }
    fn dropdown_menu(&self, menu: PopupMenu, window: &mut Window, cx: &mut App) -> PopupMenu {
        self.panel.dropdown_menu(menu, window, cx)
    }
    fn zoom_control(&self, cx: &App) -> Option<PanelControl> {
        self.panel.zoom_control(cx)
    }
    fn inner_padding(&self, cx: &App) -> bool {
        self.panel.inner_padding(cx)
    }
    fn title_bar(&self, cx: &App) -> bool {
        self.panel.title_bar(cx)
    }
}
