//! Private Kit bridge; controls capture exact wrappers, never reconstructed keys.
use std::{
    any::Any,
    sync::{Arc, Mutex, Weak},
};

use gpui_kit::{
    AnyElement, AnyView, App, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, WeakEntity, Window,
    component::{
        StyledExt as _,
        button::Button,
        dock::{
            BasePanelView, Panel, PanelControl, PanelHandle, PanelId, PanelState, PanelView,
            TabGroup, TitleStyle,
        },
        menu::PopupMenu,
    },
    div,
    prelude::FluentBuilder as _,
};

use super::PanelPresentation;
use crate::{
    PanelKey,
    close::{CloseControl, CloseProtocol, Removal, Target},
};

struct Presented {
    panel: Arc<dyn PanelView>,
    key: Option<PanelKey>,
    presentation: PanelPresentation,
    unavailable: bool,
    remove: Arc<Removal>,
    registered: Mutex<Option<Weak<dyn BasePanelView>>>,
    protocol: Mutex<Weak<CloseProtocol>>,
    active: Mutex<Option<bool>>,
    /// The group this panel was placed in. A host that draws one row outside
    /// the dock recovers the group entity from it, so the row keeps the
    /// group's own callbacks instead of a second copy of the behaviour.
    group: Mutex<Option<WeakEntity<TabGroup>>>,
}

pub(super) fn build<P: Panel>(
    panel: Entity<P>,
    key: Option<PanelKey>,
    presentation: PanelPresentation,
    unavailable: bool,
) -> Arc<dyn BasePanelView> {
    let retained = panel.clone();
    let presented = Arc::new(Presented {
        panel: Arc::new(panel),
        key,
        presentation,
        unavailable,
        remove: Arc::new(move |area, window, cx| {
            area.update(cx, |area, cx| {
                area.remove_panel(retained.clone(), window, cx)
            })
        }),
        registered: Mutex::new(None),
        protocol: Mutex::new(Weak::new()),
        active: Mutex::new(None),
        group: Mutex::new(None),
    });
    let view: Arc<dyn BasePanelView> = Arc::new(PanelHandle::from_view(presented.clone()));
    *presented
        .registered
        .lock()
        .expect("panel registration lock") = Some(Arc::downgrade(&view));
    view
}

pub(super) fn target(view: &Arc<dyn BasePanelView>, cx: &App) -> Option<Target> {
    let panel = PanelHandle::of(view)?.panel();
    panel.as_any().downcast_ref::<Presented>()?.target(cx)
}

pub(super) fn close_control(view: &Arc<dyn BasePanelView>, cx: &App) -> Option<CloseControl> {
    let panel = PanelHandle::of(view)?.panel();
    panel
        .as_any()
        .downcast_ref::<Presented>()?
        .close_control(cx)
}

pub(super) fn has_group_menu(view: &Arc<dyn BasePanelView>) -> bool {
    PanelHandle::of(view)
        .map(|handle| handle.panel())
        .and_then(|panel| {
            panel
                .as_any()
                .downcast_ref::<Presented>()
                .map(|panel| panel.presentation.has_group_menu())
        })
        .unwrap_or(true)
}

/// The group a framework panel was placed in, if the dock placed it in one.
pub(super) fn group(view: &Arc<dyn BasePanelView>) -> Option<WeakEntity<TabGroup>> {
    let panel = PanelHandle::of(view)?.panel();
    panel
        .as_any()
        .downcast_ref::<Presented>()?
        .group
        .lock()
        .expect("panel group lock")
        .clone()
}

pub(super) fn bind(
    view: &Arc<dyn BasePanelView>,
    protocol: &Arc<CloseProtocol>,
    cx: &App,
) -> Result<(), String> {
    let panel = PanelHandle::of(view)
        .ok_or("not a framework registration")?
        .panel();
    let presented = panel
        .as_any()
        .downcast_ref::<Presented>()
        .ok_or("not a framework registration")?;
    if presented
        .key
        .as_ref()
        .is_some_and(|key| key.scope() != protocol.scope)
    {
        return Err("foreign panel scope".into());
    }
    let existing = presented
        .protocol
        .lock()
        .expect("panel close binding lock")
        .upgrade();
    if let Some(existing) = existing
        && !Arc::ptr_eq(&existing, protocol)
        && let Some(area) = existing.area.upgrade()
        && presented
            .target(cx)
            .is_some_and(|target| target.current_in(&area, cx))
    {
        return Err("registration is mounted in another host".into());
    }
    *presented.protocol.lock().expect("panel close binding lock") = Arc::downgrade(protocol);
    Ok(())
}

impl Presented {
    fn close_control(&self, cx: &App) -> Option<CloseControl> {
        let protocol = self
            .protocol
            .lock()
            .expect("panel close binding lock")
            .upgrade()?;
        if !protocol.has_sink() {
            return None;
        }
        let protocol = Arc::downgrade(&protocol);
        let target = self.target(cx)?;
        Some(CloseControl {
            label: self.presentation.close_label(),
            invoke: Arc::new(move |window, cx| {
                if let Some(protocol) = protocol.upgrade() {
                    protocol.emit(target.clone(), window, cx);
                }
            }),
        })
    }
    fn target(&self, cx: &App) -> Option<Target> {
        Some(Target {
            key: self.key.clone(),
            panel: self.panel.panel_id(cx),
            view: self
                .registered
                .lock()
                .expect("panel registration lock")
                .as_ref()?
                .upgrade()?,
            remove: self.remove.clone(),
            unavailable: self.unavailable,
            saved: self.panel.dump(cx),
        })
    }
}

impl BasePanelView for Presented {
    fn panel_name(&self, cx: &App) -> &'static str {
        self.panel.panel_name(cx)
    }
    fn panel_id(&self, cx: &App) -> PanelId {
        self.panel.panel_id(cx)
    }
    // Kit's unconditional removal path must not bypass the owner close policy.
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
        {
            let mut previous = self.active.lock().expect("panel active lock");
            if *previous == Some(active) {
                return;
            }
            *previous = Some(active);
        }
        let panel = self.panel.clone();
        let presentation = self.presentation.clone();
        window.defer(cx, move |window, cx| {
            panel.set_active(active, window, cx);
            presentation.active(active, window, cx);
        });
    }
    fn set_zoomed(&self, zoomed: bool, window: &mut Window, cx: &mut App) {
        let panel = self.panel.clone();
        window.defer(cx, move |window, cx| panel.set_zoomed(zoomed, window, cx));
    }
    fn on_added_to(&self, group: WeakEntity<TabGroup>, window: &mut Window, cx: &mut App) {
        *self.group.lock().expect("panel group lock") = Some(group.clone());
        let panel = self.panel.clone();
        window.defer(cx, move |window, cx| panel.on_added_to(group, window, cx));
    }
    fn on_removed(&self, window: &mut Window, cx: &mut App) {
        // Kit can remove the last group without another tab to activate.
        // Retained pages must still observe their final inactive state once.
        self.set_active(false, window, cx);
        let panel = self.panel.clone();
        let presentation = self.presentation.clone();
        window.defer(cx, move |window, cx| {
            panel.on_removed(window, cx);
            presentation.removed(window, cx);
        });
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

impl PanelView for Presented {
    fn tab_name(&self, cx: &App) -> Option<SharedString> {
        self.panel.tab_name(cx)
    }
    fn title(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let title = self
            .presentation
            .title(cx)
            .map(IntoElement::into_any_element)
            .unwrap_or_else(|| self.panel.title(window, cx));
        // Title hover also works with Kit's stock renderer, which has no
        // product tab group. Keep this state on the retained title identity.
        let hovered = window.use_keyed_state(
            ("framework-title-hover", self.panel.view().entity_id()),
            cx,
            |_, _| false,
        );
        let title_hovered = *hovered.read(cx);
        div()
            .id(("framework-tab-title", self.panel.view().entity_id()))
            .test_support()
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
            .child(div().min_w_0().truncate().child(title))
            .when_some(self.close_control(cx), |title, close| {
                let view = self.panel.view().entity_id();
                let button = octarium_component::pane_tabs::dock_close_button(
                    ("framework-tab-close", view),
                    octarium_component::pane_tabs::dock_hover_group(view),
                    close.label.clone(),
                    title_hovered,
                )
                .flex_shrink_0()
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    (close.invoke)(window, cx);
                });
                title.child(octarium_component::pane_tabs::dock_close_overlay(
                    view,
                    title_hovered,
                    button,
                    window,
                    cx,
                ))
            })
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
