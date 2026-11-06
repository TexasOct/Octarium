use gpui_kit::{
    App, ElementId, IntoElement, ParentElement as _, SharedString, Styled as _,
    component::{
        Disableable as _, Icon, Selectable as _, Sizable as _,
        button::{Button, ButtonCustomVariant, ButtonVariants as _},
    },
    rems,
};
use octarium_ui_theme::{MaterialTokens, shape, spacing};

/// Standard Octarium command. Keep Kit variants, sizes and focus behavior while
/// giving every feature the same product-owned control silhouette.
#[inline]
pub fn button(id: impl Into<ElementId>) -> Button {
    Button::new(id).rounded(shape::CONTROL).shadow_none()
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

/// Quiet title-bar context trigger on the main surface. Callers supply content
/// and popover state; Kit retains activation, keyboard and focus behavior.
#[inline]
pub fn context_trigger(id: impl Into<ElementId>, tokens: &MaterialTokens, cx: &App) -> Button {
    quiet_action(id).custom(
        ButtonCustomVariant::new(cx)
            .color(tokens.surface)
            .foreground(tokens.on_surface_variant)
            .hover(tokens.hover)
            .active(tokens.surface_container_high),
    )
}

/// Neutral choice inside an inset segmented track. The caller owns the selected
/// value, accessible content and activation; Kit retains focus and keyboard input.
#[inline]
pub fn segmented_choice(
    id: impl Into<ElementId>,
    selected: bool,
    tokens: &MaterialTokens,
    cx: &App,
) -> Button {
    let raised = MaterialTokens::raised(cx);
    button(id)
        .small()
        .compact()
        .flex_shrink_1()
        .min_w_0()
        .rounded(shape::SEGMENTED_ITEM)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(if selected {
                    raised
                } else {
                    tokens.surface_container
                })
                .foreground(if selected {
                    tokens.on_surface
                } else {
                    tokens.on_surface_variant
                })
                .hover(if selected { raised } else { tokens.hover })
                .active(raised),
        )
        .selected(selected)
        .toggled(selected)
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
                .active(MaterialTokens::raised(cx)),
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
    action(id).outline().compact()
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
    quiet_action(id)
        .compact()
        .icon(icon.into())
        .tooltip(label.clone())
        .accessibility_label(label)
}

/// Larger icon command for navigation, Dock and inspector chrome. The explicit
/// child keeps its glyph size independent of Kit's automatic Button icon tier.
/// This recipe is opt-in so input and transcript commands keep their density.
#[inline]
pub fn chrome_icon_action(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    let icon: Icon = icon.into();
    quiet_action(id)
        .size(octarium_ui_theme::typography::CHROME_CONTROL_HEIGHT)
        .p_0()
        .child(icon.size(octarium_ui_theme::typography::CHROME_ICON))
        .tooltip(label.clone())
        .accessibility_label(label)
}

/// Trigger chrome for a searchable picker. Selection and availability are
/// controlled by the host; the caller supplies the current value node.
#[allow(clippy::too_many_arguments)]
pub fn setting_trigger(
    id: impl Into<ElementId>,
    tokens: &MaterialTokens,
    cx: &App,
    open: bool,
    accessibility_label: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    disabled: bool,
    value: impl IntoElement,
) -> Button {
    Button::new(id)
        .rounded(shape::CONTROL)
        .shadow_none()
        .small()
        .ghost()
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(tokens.on_surface)
                .hover(tokens.hover)
                .active(MaterialTokens::raised(cx)),
        )
        .h(rems(2.))
        .open(open)
        .dropdown_caret(true)
        .disabled(disabled)
        .tooltip(detail.into())
        .accessibility_label(accessibility_label.into())
        .child(value)
}

/// Translucent badge for an icon action overlaid on arbitrary media. Callers
/// own identity, accessible name, activation and glyph.
#[inline]
pub fn overlay_icon_action(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> gpui_kit::base::Button {
    gpui_kit::base::Button::new(id)
        .cursor_default()
        .absolute()
        .top(gpui_kit::px(2.))
        .right(gpui_kit::px(2.))
        .w(gpui_kit::px(24.))
        .h(gpui_kit::px(24.))
        .rounded(shape::BADGE)
        .bg(gpui_kit::black().alpha(0.65))
        .text_color(gpui_kit::white())
        .accessibility_label(label.into())
}

#[cfg(test)]
mod tests;
