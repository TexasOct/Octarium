//! Shared floating-surface presentation over Kit's retained overlay behavior.
//! Framed popovers and explicit tooltips remove controllable shadows. No-context
//! factories retain Kit's ring/shadow; implicit tooltips and menu/select surfaces
//! remain Kit-owned.
use gpui_kit::{
    App, ElementId, IntoElement, Styled as _, Window,
    component::{
        ActiveTheme as _, hover_card::HoverCard, popover::Popover, text::Text, tooltip::Tooltip,
    },
};
use octarium_ui_theme::shape;

/// Text tooltip using Kit's themed popup surface and Octarium's overlay radius.
#[inline]
pub fn tooltip(text: impl Into<Text>) -> Tooltip {
    Tooltip::new(text).rounded(shape::OVERLAY).shadow_none()
}

/// Rich tooltip; the caller supplies content, not another popup surface.
#[inline]
pub fn tooltip_element<E: IntoElement>(
    content: impl Fn(&mut Window, &mut App) -> E + 'static,
) -> Tooltip {
    Tooltip::element(content)
        .rounded(shape::OVERLAY)
        .shadow_none()
}

/// Hover preview. Kit retains delays, hover continuity and dismissal behavior.
/// Its private ring/shadow cannot be separated without a theme context.
#[inline]
pub fn hover_card(id: impl Into<ElementId>) -> HoverCard {
    HoverCard::new(id).rounded(shape::OVERLAY)
}

/// Compatible anchored surface, including the unframed `appearance(false)` path.
/// Without theme context, keep Kit's ring/shadow rather than deleting its edge.
#[inline]
pub fn popover(id: impl Into<ElementId>) -> Popover {
    Popover::new(id).rounded(shape::OVERLAY)
}

/// Quiet framed popup: a real themed hairline replaces Kit's ring and shadow.
/// Raw content with its own menu surface should use `popover().appearance(false)`.
#[inline]
pub fn framed_popover(id: impl Into<ElementId>, cx: &App) -> Popover {
    popover(id)
        .border_1()
        .border_color(cx.theme().border)
        .shadow_none()
}
