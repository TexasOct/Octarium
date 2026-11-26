//! Shared Dock splitter with pointer, keyboard and accessibility interaction.
use std::rc::Rc;

use nsh_base::resize_handle;
use nsh_core::{AccessibilityActionDef, AccessibilityValue, geometry::Axis, prelude::*};
use octarium_ui_theme::style::{self, ColorRole, dimension};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitterLayout {
    /// Grip bounds in the Dock frame: x, y, width, height.
    pub bounds: [f32; 4],
    /// Displayed ratio, after any host layout constraints.
    pub ratio: f32,
    /// Split's parent extent along its axis, excluding the divider gap.
    pub available: f32,
}

/// Mount in a stable keyed scope for one split. The host owns admission and
/// applying the proposed ratio to its layout; the axis stays fixed per key.
pub fn splitter(
    axis: Axis,
    layout: Memo<SplitterLayout>,
    blocked: Memo<bool>,
    label: impl Fn() -> String + 'static,
    resize: impl Fn(f32) + 'static,
) -> impl IntoElement {
    build_splitter(axis, layout, blocked, label, resize, false)
}

/// The same interactive grip with a one-point resting divider.
pub fn hairline_splitter(
    axis: Axis,
    layout: Memo<SplitterLayout>,
    blocked: Memo<bool>,
    label: impl Fn() -> String + 'static,
    resize: impl Fn(f32) + 'static,
) -> impl IntoElement {
    build_splitter(axis, layout, blocked, label, resize, true)
}

fn build_splitter(
    axis: Axis,
    layout: Memo<SplitterLayout>,
    blocked: Memo<bool>,
    label: impl Fn() -> String + 'static,
    resize: impl Fn(f32) + 'static,
    hairline: bool,
) -> impl IntoElement {
    let gesture = signal(Gesture::default());
    let resize = Rc::new(resize);
    let drag_resize = resize.clone();
    let start = move || {
        if !blocked.get_untracked() {
            let current = layout.get_untracked();
            gesture.update(|g| g.begin(current.ratio, current.available));
        }
    };
    let update = move |offset: f32, finish: bool| {
        let mut current = gesture.get_untracked();
        let value = if finish {
            current.finish(offset, !blocked.get_untracked())
        } else {
            current.moved(offset, !blocked.get_untracked())
        };
        gesture.set(current);
        if let Some(value) = value {
            drag_resize(value);
        }
    };
    let drag_move = update.clone();
    let step = move |delta: f32| {
        if !blocked.get_untracked() {
            resize(layout.get_untracked().ratio + delta);
        }
    };
    let focus = element_ref();
    let focused = signal(false);
    focus.on_focus_in(move || focused.set(true));
    focus.on_focus_out(move || focused.set(false));
    let key_step = step.clone();
    effect(move || {
        if focused.get() && !blocked.get() {
            for (key, delta) in match axis {
                Axis::Horizontal => [
                    ("left", -dimension::TILE_RATIO_STEP),
                    ("right", dimension::TILE_RATIO_STEP),
                ],
                Axis::Vertical => [
                    ("up", -dimension::TILE_RATIO_STEP),
                    ("down", dimension::TILE_RATIO_STEP),
                ],
            } {
                let step = key_step.clone();
                nsh_core::element::on_key_with(
                    key,
                    nsh_core::element::KeyOptions {
                        // Native focus changes before the engine can
                        // retire this binding on Blur. Never steal the
                        // editor's caret/selection keys in that gap.
                        when: nsh_core::keymap::When::NotEditing,
                        repeat: true,
                        ..Default::default()
                    },
                    move |_| step(delta),
                );
            }
        }
    });
    style::resize_grip()
        // Layout inhibition protects the input, not the divider’s appearance.
        .disabled_style(|s| s.opacity(1.0))
        .element_ref(&focus)
        .absolute()
        .left(move || px(layout.get().bounds[0]))
        .top(move || px(layout.get().bounds[1]))
        .w(move || px(layout.get().bounds[2]))
        .h(move || px(layout.get().bounds[3]))
        .style_when(
            move || !hairline,
            |s| s.bg(style::color(ColorRole::SoftBorder)),
        )
        .child(when(
            move || hairline,
            move || {
                let extent = move || layout.get().bounds;
                let horizontal = axis == Axis::Vertical;
                view()
                    .absolute()
                    .left(move || {
                        px(if horizontal {
                            0.0
                        } else {
                            (extent()[2] - dimension::BORDER).max(0.0) / 2.0
                        })
                    })
                    .top(move || {
                        px(if horizontal {
                            (extent()[3] - dimension::BORDER).max(0.0) / 2.0
                        } else {
                            0.0
                        })
                    })
                    .w(move || {
                        px(if horizontal {
                            extent()[2]
                        } else {
                            dimension::BORDER
                        })
                    })
                    .h(move || {
                        px(if horizontal {
                            dimension::BORDER
                        } else {
                            extent()[3]
                        })
                    })
                    .pointer_events(nsh_core::PointerEvents::None)
                    .bg(style::color(ColorRole::SoftBorder))
            },
        ))
        .z_index(4)
        .focusable(true)
        .disabled(move || blocked.get())
        .optional_label(move || Some(label().into()))
        .accessibility_value(move || {
            Some(AccessibilityValue {
                min: Some(0.0),
                max: Some(100.0),
                now: Some(layout.get().ratio * 100.0),
                ..Default::default()
            })
        })
        .accessibility_actions(vec![
            AccessibilityActionDef {
                name: "increment".into(),
                label: None,
            },
            AccessibilityActionDef {
                name: "decrement".into(),
                label: None,
            },
        ])
        .on_accessibility_action(move |action: &str| match action {
            "increment" => step(dimension::TILE_RATIO_STEP),
            "decrement" => step(-dimension::TILE_RATIO_STEP),
            _ => {}
        })
        .child(
            // NSH's default band straddles this leading edge by 4pt;
            // only the stroke is thin, never the native drag target.
            resize_handle()
                .element_ref(&octarium_ui_theme::occlusion::region(move || {
                    !blocked.get()
                }))
                .axis(axis)
                .disabled(move || blocked.get())
                .on_drag_start(start)
                .on_drag_move(move |offset: &Points| drag_move(offset.0, false))
                .on_drag_end(move |offset: &Points| update(offset.0, true)),
        )
}

/// Offset is native total movement from press, never accumulated per move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Gesture {
    origin: Option<(f32, f32)>,
    admitted: Option<f32>,
}

impl Gesture {
    fn begin(&mut self, ratio: f32, available: f32) {
        if available.is_finite() && available > 0.0 {
            self.origin = Some((ratio, available));
            self.admitted = Some(ratio);
        }
    }
    fn moved(&mut self, offset: f32, allowed: bool) -> Option<f32> {
        // Once marked text interrupts this drag, later unmarking must not resume
        // a stale native gesture with its original offset.
        if !allowed {
            self.origin = None;
        }
        if allowed
            && offset.is_finite()
            && let Some((ratio, extent)) = self.origin
        {
            self.admitted = Some((ratio + offset / extent).clamp(0.0, 1.0));
        }
        self.admitted
    }
    fn finish(&mut self, offset: f32, allowed: bool) -> Option<f32> {
        let value = self.moved(offset, allowed);
        self.origin = None;
        self.admitted = None;
        value
    }
}
