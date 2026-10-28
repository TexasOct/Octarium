//! Retained content; only the framework needs Kit's Panel mechanics.
mod handle;
mod presentation;
use std::sync::Arc;

use gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    IntoElement, Render, Window,
    component::dock::{BasePanel, BasePanelView, Panel, PanelEvent, PanelState},
};
pub use presentation::PanelPresentation;

use crate::{
    PanelKey,
    close::{CloseProtocol, Target},
};

#[derive(Clone)]
pub struct PanelRegistration {
    pub(crate) key: PanelKey,
    pub(crate) view: Arc<dyn BasePanelView>,
    presentation: PanelPresentation,
}

impl PanelRegistration {
    /// Adapt an existing Kit panel without replacing its retained entity.
    pub fn from_panel<P: Panel>(key: PanelKey, panel: Entity<P>) -> Self {
        Self::from_panel_with_presentation(key, panel, PanelPresentation::default())
    }

    pub fn from_panel_with_presentation<P: Panel>(
        key: PanelKey,
        panel: Entity<P>,
        presentation: PanelPresentation,
    ) -> Self {
        let view = handle::build(panel, Some(key.clone()), presentation.clone(), false);
        Self {
            key,
            view,
            presentation,
        }
    }

    /// Wrap the existing content entity; no page-local state is copied.
    pub fn new<P: Render + Focusable>(
        key: PanelKey,
        state: PanelState,
        content: Entity<P>,
        presentation: PanelPresentation,
        cx: &mut App,
    ) -> Self {
        let focused = content.clone();
        let focus: Arc<Focus> = Arc::new(move |cx| focused.read(cx).focus_handle(cx));
        let panel = cx.new(|_| Content {
            content: content.into(),
            state,
            focus,
        });
        Self::from_panel_with_presentation(key, panel, presentation)
    }

    pub fn presentation(&self) -> &PanelPresentation {
        &self.presentation
    }

    /// Exact retained registration equality, independent of its logical key.
    pub fn same_instance(&self, other: &Self) -> bool {
        self.key == other.key && Arc::ptr_eq(&self.view, &other.view)
    }

    pub fn key(&self) -> &PanelKey {
        &self.key
    }
}

type Focus = dyn Fn(&App) -> FocusHandle + Send + Sync;

struct Content {
    content: AnyView,
    state: PanelState,
    focus: Arc<Focus>,
}
impl EventEmitter<PanelEvent> for Content {}
impl Focusable for Content {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        (self.focus)(cx)
    }
}
impl Render for Content {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.content.clone()
    }
}
impl BasePanel for Content {
    fn panel_name(&self) -> &'static str {
        "FrameworkPanel"
    }
    fn dump(&self, _: &App) -> PanelState {
        self.state.clone()
    }
}
impl Panel for Content {}

pub(crate) fn bind(
    view: &Arc<dyn BasePanelView>,
    protocol: &Arc<CloseProtocol>,
    cx: &App,
) -> Result<(), String> {
    handle::bind(view, protocol, cx)
}

/// The group a framework panel currently sits in, for a host that draws that
/// group's tab row outside the dock.
pub(crate) fn group(
    view: &Arc<dyn BasePanelView>,
) -> Option<gpui_kit::WeakEntity<gpui_kit::component::dock::TabGroup>> {
    handle::group(view)
}

pub(crate) fn target(view: &Arc<dyn BasePanelView>, cx: &App) -> Option<Target> {
    handle::target(view, cx)
}

pub(crate) fn has_group_menu(view: &Arc<dyn BasePanelView>) -> bool {
    handle::has_group_menu(view)
}

pub(crate) fn close_control(
    view: &Arc<dyn BasePanelView>,
    cx: &App,
) -> Option<crate::close::CloseControl> {
    handle::close_control(view, cx)
}

pub(crate) fn unavailable(
    panel: Entity<crate::UnavailablePanel>,
    key: Option<PanelKey>,
    presentation: PanelPresentation,
    protocol: &Arc<CloseProtocol>,
    cx: &App,
) -> Arc<dyn BasePanelView> {
    let view = handle::build(panel, key, presentation, true);
    handle::bind(&view, protocol, cx).expect("new placeholder belongs to its host");
    view
}
