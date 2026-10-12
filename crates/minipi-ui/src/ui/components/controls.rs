use gpui_kit::component::{
    Icon,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::{ElementId, SharedString};

/// Compact outlined action for notices and decisions.
pub(in crate::ui) fn compact_outline(id: &'static str) -> Button {
    Button::new(id).outline().compact()
}

/// Compact ghost icon action with one localized tooltip and accessible name.
/// Callers own stable identity, state, size overrides and activation callbacks.
#[allow(dead_code)] // Foundation staged before the user-approved consumer migration.
pub(in crate::ui) fn icon_action(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        .compact()
        .icon(icon.into())
        .tooltip(label.clone())
        .accessibility_label(label)
}

#[cfg(test)]
mod tests;
