//! The center region's tab row, drawn by the host instead of the dock.
//!
//! The window's top band is one card, and the center pane's tabs belong in it
//! rather than under it. [`DockTabStrip`] is that row: it borrows the live
//! [`TabGroup`] of the center region's root group and renders the same
//! presentation the dock would have drawn, with the same callbacks — selecting,
//! dragging, dropping, closing and zooming all still go through the group.
//!
//! Only the root group of the center region is hosted. A split center keeps
//! every pane's own row inside the dock, unchanged.
use super::skin::{TabBar, TabBarStyle, center_tabs_node};
use crate::DockActions;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::dock::{DockArea, DockPlacement, PaneRef, TabGroup};
use gpui_kit::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, TestSupportExt as _, Window, div,
};
use std::cell::RefCell;

/// The center root group's tab row, for a host that draws it in its own chrome.
pub struct DockTabStrip {
    area: Entity<DockArea>,
    bar: TabBar,
    hosted: RefCell<Option<Hosted>>,
    _area: Subscription,
}

/// The group this strip currently draws, with the subscription that keeps the
/// strip repainting when that group's own state changes.
struct Hosted {
    group: Entity<TabGroup>,
    _observe: Subscription,
}

impl DockTabStrip {
    pub fn new(area: Entity<DockArea>, actions: DockActions, cx: &mut Context<Self>) -> Self {
        let _area = cx.observe(&area, |_, _, cx| cx.notify());
        Self {
            area,
            bar: TabBar::new(actions),
            hosted: RefCell::new(None),
            _area,
        }
    }

    /// The group whose row this strip draws, re-subscribing whenever the center
    /// region's root group changes identity.
    fn group(&self, cx: &mut Context<Self>) -> Option<Entity<TabGroup>> {
        let node = center_tabs_node(self.area.read(cx));
        let current = self.hosted.borrow().as_ref().and_then(|hosted| {
            (Some(hosted.group.read(cx).node()) == node).then(|| hosted.group.clone())
        });
        if current.is_some() {
            return current;
        }
        let adopted = node.and_then(|node| self.find_group(node, cx));
        *self.hosted.borrow_mut() = adopted.as_ref().map(|group| Hosted {
            group: group.clone(),
            _observe: cx.observe(group, |_, _, cx| cx.notify()),
        });
        adopted
    }

    /// The group entity behind the root tabs node, recovered from a panel it
    /// holds: the dock tells a panel which group it was placed in.
    fn find_group(
        &self,
        node: gpui_kit::component::dock::NodeId,
        cx: &App,
    ) -> Option<Entity<TabGroup>> {
        let area = self.area.read(cx);
        let tree = area.layout(DockPlacement::Center)?;
        let PaneRef::Tabs { panels, .. } = tree.find_node(node)?.kind() else {
            return None;
        };
        panels.iter().find_map(|id| {
            let group = crate::panel::group(area.panel(*id)?)?.upgrade()?;
            (group.read(cx).node() == node).then_some(group)
        })
    }
}

impl Render for DockTabStrip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = div()
            .id("dock-tab-strip")
            .test_support()
            .h_flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .h_full();
        let Some(group) = self.group(cx) else {
            return row;
        };
        let context = group.read(cx).context(cx);
        row.child(self.bar.render(&context, TabBarStyle::Chrome, window, cx))
    }
}

#[cfg(test)]
mod tests;
