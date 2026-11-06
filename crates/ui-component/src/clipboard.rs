//! Shared source Copy and one-second, element-local confirmation.
use std::time::Duration;

use gpui_kit::{
    AbsoluteLength, App, ClipboardItem, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, SharedString, Styled as _, Task, TestSupportExt as _, Window,
    component::{Icon, IconName},
    div,
    prelude::FluentBuilder as _,
};
use octarium_ui_theme::{MaterialTokens, shape, typography};

#[derive(Default)]
struct Confirmation {
    confirmed: bool,
    reset: Option<Task<()>>,
}

/// Window-keyed confirmation for Copy commands, including transient menus.
/// Dropping the mounted owner cancels its timer. Each successful write restarts
/// the full second; unrelated Copy controls never share confirmation state.
#[derive(Clone)]
pub struct CopyFeedback(Entity<Confirmation>);

impl CopyFeedback {
    pub fn new(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Self {
        Self(window.use_keyed_state(id, cx, |_, _| Confirmation::default()))
    }

    pub fn is_confirmed(&self, cx: &App) -> bool {
        self.0.read(cx).confirmed
    }

    pub fn icon(&self, cx: &App) -> IconName {
        if self.is_confirmed(cx) {
            IconName::Check
        } else {
            IconName::Copy
        }
    }

    /// GPUI's clipboard write is synchronous and has no platform success result.
    /// Confirm only after submitting the actual source, never for a missing value.
    pub fn copy(&self, source: &str, cx: &mut App) {
        cx.write_to_clipboard(ClipboardItem::new_string(source.to_owned()));
        self.0.update(cx, |state, cx| {
            state.confirmed = true;
            state.reset = Some(cx.spawn(async move |state, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let _ = state.update(cx, |state, cx| {
                    state.confirmed = false;
                    state.reset = None;
                    cx.notify();
                });
            }));
            cx.notify();
        });
    }
}

/// Quiet Copy control. Callers supply the original source and localized name;
/// `None` disables activation, while an empty source remains a valid Copy.
#[derive(IntoElement)]
pub struct CopyButton {
    id: ElementId,
    source: Option<SharedString>,
    name: SharedString,
    caption: Option<SharedString>,
    size: Option<AbsoluteLength>,
    icon_size: Option<AbsoluteLength>,
}

impl CopyButton {
    pub fn new(
        id: impl Into<ElementId>,
        source: Option<SharedString>,
        name: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            source,
            name: name.into(),
            caption: None,
            size: None,
            icon_size: None,
        }
    }

    pub fn size(mut self, size: impl Into<AbsoluteLength>) -> Self {
        self.size = Some(size.into());
        self
    }
    pub fn icon_size(mut self, size: impl Into<AbsoluteLength>) -> Self {
        self.icon_size = Some(size.into());
        self
    }
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }
}

impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let feedback = CopyFeedback::new(self.id.clone(), window, cx);
        let size = self
            .size
            .unwrap_or_else(|| typography::INTERFACE_CONTROL_HEIGHT.into())
            .to_pixels(window.rem_size());
        let icon_size = self
            .icon_size
            .unwrap_or_else(|| typography::INTERFACE_ICON.into())
            .to_pixels(window.rem_size());
        let confirmed = self.source.is_some() && feedback.is_confirmed(cx);
        let tokens = MaterialTokens::current(cx);
        let icon = Icon::new(if confirmed {
            IconName::Check
        } else {
            IconName::Copy
        })
        .size(icon_size)
        .text_color(if confirmed {
            tokens.success
        } else {
            tokens.on_surface_variant
        });
        crate::controls::content_button(self.id)
            .accessibility_label(self.name)
            .disabled(self.source.is_none())
            .h(size)
            .when(self.caption.is_none(), |button| button.w(size))
            .when(self.caption.is_some(), |button| button.px_2().gap_1())
            .flex()
            .items_center()
            .justify_center()
            .rounded(shape::BADGE)
            .border_1()
            .border_color(tokens.focus.alpha(0.))
            .text_color(tokens.on_surface_variant)
            .when(self.source.is_some(), |button| {
                button
                    .hover(|style| style.bg(tokens.hover))
                    .focus_visible(|style| style.border_color(tokens.focus))
            })
            .on_click(move |_, _, cx| {
                if let Some(source) = &self.source {
                    feedback.copy(source, cx);
                }
            })
            .child(
                div()
                    .id(if confirmed {
                        "copy-confirmation"
                    } else {
                        "copy-icon"
                    })
                    .test_support()
                    .child(icon),
            )
            .children(self.caption)
    }
}

#[cfg(test)]
mod tests;
