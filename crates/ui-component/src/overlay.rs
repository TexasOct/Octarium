//! Shared floating-surface presentation over Kit's retained overlay behavior.
//! Colors, elevation and implicit Button tooltips use the same active Kit theme.
use gpui_kit::component::{hover_card::HoverCard, popover::Popover, text::Text, tooltip::Tooltip};
use gpui_kit::{App, ElementId, IntoElement, Styled as _, Window};
use minipi_ui_theme::shape;

/// Text tooltip using Kit's themed popup surface and MiniPi's overlay radius.
#[inline]
pub fn tooltip(text: impl Into<Text>) -> Tooltip {
    Tooltip::new(text).rounded(shape::OVERLAY)
}

/// Rich tooltip; the caller supplies content, not another popup surface.
#[inline]
pub fn tooltip_element<E: IntoElement>(
    content: impl Fn(&mut Window, &mut App) -> E + 'static,
) -> Tooltip {
    Tooltip::element(content).rounded(shape::OVERLAY)
}

/// Hover preview. Kit retains delays, hover continuity and dismissal behavior.
#[inline]
pub fn hover_card(id: impl Into<ElementId>) -> HoverCard {
    HoverCard::new(id).rounded(shape::OVERLAY)
}

/// Anchored interactive surface. Features keep open state and focus ownership.
#[inline]
pub fn popover(id: impl Into<ElementId>) -> Popover {
    Popover::new(id).rounded(shape::OVERLAY)
}
