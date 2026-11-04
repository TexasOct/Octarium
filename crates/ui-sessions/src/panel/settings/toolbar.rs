//! One retained settings viewport; keyboard focus reveals the exact trigger.
use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    AnyElement, Context, FocusHandle, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Pixels, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, component::StyledExt as _, div,
};

use super::super::SessionPanel;
use crate::theme;

#[derive(Clone, Copy)]
pub(in crate::panel) enum Control {
    Agent,
    Connect,
    Model,
    Thinking,
    Options,
    Retry,
}

pub(in crate::panel) struct SettingsToolbar {
    scroll: ScrollHandle,
    focus: [FocusHandle; 6],
    indices: Rc<[Cell<Option<usize>>; 6]>,
    layout: Cell<Option<ToolbarLayout>>,
    _subscriptions: Vec<Subscription>,
}

#[derive(Clone, Copy, PartialEq)]
struct ToolbarLayout {
    viewport: Pixels,
    rem: Pixels,
    width: Pixels,
    visible: [bool; 6],
    child_widths: [Option<Pixels>; 6],
    focused: Option<usize>,
}

impl SettingsToolbar {
    pub(in crate::panel) fn new(
        focus: [FocusHandle; 6],
        window: &mut Window,
        cx: &mut Context<SessionPanel>,
    ) -> Self {
        let scroll = ScrollHandle::new();
        let indices: Rc<[Cell<Option<usize>>; 6]> =
            Rc::new(std::array::from_fn(|_| Cell::new(None)));
        let subscriptions = focus
            .iter()
            .enumerate()
            .map(|(slot, focus)| {
                let scroll = scroll.clone();
                let indices = indices.clone();
                cx.on_focus(focus, window, move |_, _, cx| {
                    if let Some(index) = indices[slot].get() {
                        scroll.scroll_to_item(index);
                        cx.notify();
                    }
                })
            })
            .collect();
        Self {
            scroll,
            focus,
            indices,
            layout: Cell::new(None),
            _subscriptions: subscriptions,
        }
    }

    pub(in crate::panel) fn focus(&self, control: Control) -> &FocusHandle {
        &self.focus[control as usize]
    }

    pub(in crate::panel) fn render(
        &self,
        children: Vec<(Option<Control>, AnyElement)>,
        window: &Window,
    ) -> AnyElement {
        for index in self.indices.iter() {
            index.set(None);
        }
        let mut visible = [false; 6];
        for (index, (control, _)) in children.iter().enumerate() {
            if let Some(control) = control {
                self.indices[*control as usize].set(Some(index));
                visible[*control as usize] = true;
            }
        }
        // A resize or capability replacement can clip a still-focused trigger
        // without producing another focus event. Ordinary wheel scrolling does
        // not continually snap back to that trigger.
        let layout = ToolbarLayout {
            viewport: window.viewport_size().width,
            rem: window.rem_size(),
            width: self.scroll.bounds().size.width,
            visible,
            child_widths: std::array::from_fn(|slot| {
                self.indices[slot]
                    .get()
                    .and_then(|index| self.scroll.bounds_for_item(index))
                    .map(|bounds| bounds.size.width)
            }),
            focused: self.focus.iter().position(|focus| focus.is_focused(window)),
        };
        if self.layout.replace(Some(layout)) != Some(layout) {
            for (slot, focus) in self.focus.iter().enumerate() {
                if focus.is_focused(window)
                    && let Some(index) = self.indices[slot].get()
                {
                    self.scroll.scroll_to_item(index);
                }
            }
        }
        div()
            .id("session-composer-settings")
            .test_support()
            .h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(theme::spacing::XS)
            .overflow_x_scroll()
            .track_scroll(&self.scroll)
            .children(children.into_iter().map(|(_, child)| child))
            .into_any_element()
    }
}
