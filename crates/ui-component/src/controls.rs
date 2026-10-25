use gpui_kit::component::{
    Icon, Selectable as _, Sizable as _,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
};
use gpui_kit::{App, ElementId, SharedString, Styled as _};
use minipi_ui_theme::{MaterialTokens, shape, spacing};

/// Standard MiniPi command. Keep Kit variants, sizes and focus behavior while
/// giving every feature the same product-owned control silhouette.
#[inline]
pub fn button(id: impl Into<ElementId>) -> Button {
    Button::new(id).rounded(shape::CONTROL)
}

/// Neutral small command in a management/resource toolbar. Kit sizes its icon,
/// label, inset and interaction frame together; callers supply content/state.
#[inline]
pub fn action(id: impl Into<ElementId>) -> Button {
    button(id).small()
}

/// Quiet small toolbar command. Exceptional dense contexts may choose xsmall;
/// form commitments and specialized content-shaped controls keep their own role.
#[inline]
pub fn quiet_action(id: impl Into<ElementId>) -> Button {
    action(id).ghost()
}

/// Controlled choice surface for previews/swatches, distinct from a command.
/// The caller retains content, dimensions, labels and preference settlement.
#[inline]
pub fn selection_tile(
    id: impl Into<ElementId>,
    selected: bool,
    tokens: &MaterialTokens,
    cx: &App,
) -> Button {
    button(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(tokens.surface_container)
                .foreground(tokens.on_surface)
                .hover(tokens.hover)
                .active(tokens.surface_container),
        )
        .p(spacing::XS)
        .border_1()
        .border_color(if selected {
            tokens.primary
        } else {
            tokens.outline_variant
        })
        .selected(selected)
        .toggled(selected)
}

/// Content-shaped command for callers that compose their own child layout.
/// Kit Base still owns activation and focus; callers supply the surface/state.
#[inline]
pub fn content_button(id: impl Into<ElementId>) -> gpui_kit::base::Button {
    gpui_kit::base::Button::new(id)
        .cursor_default()
        .rounded(shape::CONTROL)
}

/// Compact outlined action for notices and decisions.
#[inline]
pub fn compact_outline(id: &'static str) -> Button {
    button(id).outline().compact()
}

/// Compact ghost icon action with one localized tooltip and accessible name.
/// Callers own stable identity, state, size overrides and activation callbacks.
#[inline]
pub fn icon_action(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    button(id)
        .ghost()
        .compact()
        .icon(icon.into())
        .tooltip(label.clone())
        .accessibility_label(label)
}

#[cfg(test)]
mod tests;
