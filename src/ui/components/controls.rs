use gpui_kit::component::button::Button;

/// Compact outlined action for notices and decisions.
pub(in crate::ui) fn compact_outline(id: &'static str) -> Button {
    Button::new(id).outline().compact()
}
