//! Shared activity-dot presentation. Features retain status interpretation.
use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, ElementId, Hsla, InteractiveElement as _,
    IntoElement as _, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, rems,
};

/// Localized, non-interactive activity indicator used by Dock titles. The pinned
/// animation respects reduced motion; steady and absent states schedule no frames.
pub fn dot(
    id: impl Into<ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    color: Hsla,
    pulse: bool,
) -> AnyElement {
    let label = label.into();
    let dot = div()
        .id(id)
        .test_support()
        .aria_label(label.clone())
        .size(rems(7. / 16.))
        .flex_shrink_0()
        .rounded_full()
        .bg(color)
        .tooltip(move |window, cx| crate::overlay::tooltip(label.clone()).build(window, cx));
    if pulse {
        dot.with_animation(
            "dock-activity-pulse",
            Animation::new(Duration::from_millis(1400)).repeat_synced(),
            |dot, progress| {
                let wave = (progress * std::f32::consts::TAU).cos();
                dot.opacity(0.7 + wave * 0.3)
            },
        )
        .into_any_element()
    } else {
        dot.into_any_element()
    }
}

#[cfg(test)]
mod tests;
