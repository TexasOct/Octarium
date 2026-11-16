//! Flat retained tile projection and native BSP boundary handles.
use nsh_base::resize_handle;
use nsh_core::{AccessibilityActionDef, AccessibilityValue, prelude::*};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, dimension};

use crate::nsh::{
    ui::dock::tree::{Axis, Gesture, Projection, Rect},
    window::ViewState,
};

/// Window resize is a projection, but must not hide/reparent any marked host.
/// Cache only the last admitted rectangles; the desktop tree is never rewritten.
pub(crate) fn projection(
    state: ViewState,
    size: Signal<(f32, f32)>,
    gap: Memo<f32>,
    minimum: f32,
) -> Memo<Projection> {
    let admitted = std::cell::RefCell::new(None::<Projection>);
    computed(move || {
        let blocked = state.navigation_blocked();
        let next = state.topology.with(|tree| {
            let (width, height) = size.get();
            tree.display(width, height, gap.get(), minimum)
        });
        let mut previous = admitted.borrow_mut();
        if blocked && let Some(previous) = previous.as_ref() {
            return previous.clone();
        }
        *previous = Some(next.clone());
        next
    })
}

pub(crate) fn rectangle(
    projection: Memo<Projection>,
    id: crate::nsh::ui::dock::tree::LeafId,
) -> Memo<Option<Rect>> {
    computed(move || {
        projection.with(|p| {
            p.leaves
                .iter()
                .find(|(leaf, _)| *leaf == id)
                .map(|(_, rect)| *rect)
        })
    })
}

/// Native bodies fill square tiles; only the shared workspace frame clips corners.
pub(crate) fn terminal_body_bounds(rect: Rect) -> Rect {
    Rect {
        x: rect.x,
        y: rect.y + dimension::PANE_HEADER,
        width: rect.width.max(0.0),
        height: (rect.height - dimension::PANE_HEADER).max(0.0),
    }
}

/// A single flat keyed list, shared by the App and the mounted regression.
/// Retiring a leaf hides it; only window teardown disposes its native custody.
pub(crate) fn retained(
    state: ViewState,
    projection: Memo<Projection>,
    body: impl Fn(ViewState) -> AnyElement + 'static,
) -> impl IntoElement {
    let registry = state.clone();
    each(
        move || registry.retained_leaf_ids(),
        |id| *id,
        move |id, _| {
            let id = id.get_untracked();
            let rect = rectangle(projection, id);
            view()
                .absolute()
                .left(move || px(rect.get().unwrap_or_default().x))
                .top(move || px(rect.get().unwrap_or_default().y))
                .w(move || px(rect.get().unwrap_or_default().width))
                .h(move || px(rect.get().unwrap_or_default().height))
                .style_when(move || rect.get().is_none(), |s| s.hidden())
                .child(body(state.for_leaf(id.0)))
        },
    )
}

pub(crate) fn handles(
    state: ViewState,
    projection: Memo<Projection>,
    gap: Memo<f32>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    each(
        move || projection.get().boundaries,
        |boundary| boundary.id,
        move |boundary, _| {
            let gesture = signal(Gesture::default());
            let axis = boundary.get_untracked().axis;
            let tree = state.topology;
            let guard = state.clone();
            let blocked = computed(move || guard.navigation_blocked());
            let start = move || {
                if !blocked.get_untracked() {
                    gesture.update(|g| g.begin(boundary.get_untracked(), gap.get_untracked()));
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
                    tree.update(|tree| tree.resize(boundary.get_untracked().id, value));
                }
            };
            let step = move |delta: f32| {
                if !blocked.get_untracked() {
                    let b = boundary.get_untracked();
                    tree.update(|tree| tree.resize(b.id, b.ratio + delta));
                }
            };
            let focus = element_ref();
            let focused = signal(false);
            focus.on_focus_in(move || focused.set(true));
            focus.on_focus_out(move || focused.set(false));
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
                        nsh_core::element::on_key_with(
                            key,
                            nsh_core::element::KeyOptions {
                                // Native focus changes before the engine can
                                // retire this binding on Blur. Never steal the
                                // editor's caret/selection keys in that gap.
                                when: nsh_core::keymap::When::NotEditing,
                                repeat: true,
                                pass_through: false,
                            },
                            move |_| step(delta),
                        );
                    }
                }
            });
            style::resize_grip()
                .element_ref(&focus)
                .absolute()
                .left(move || px(boundary.get().rect.x))
                .top(move || px(boundary.get().rect.y))
                .w(move || px(boundary.get().rect.width))
                .h(move || px(boundary.get().rect.height))
                .bg(style::color(ColorRole::SoftBorder))
                .z_index(4)
                .focusable(true)
                .disabled(move || blocked.get())
                .optional_label(move || {
                    Some(
                        copy.with(|i18n| i18n.borrow_mut().tr(MessageId::WorkspaceResizePane, &[]))
                            .into(),
                    )
                })
                .accessibility_value(move || {
                    Some(AccessibilityValue {
                        min: Some(0.0),
                        max: Some(100.0),
                        now: Some(boundary.get().ratio * 100.0),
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
                        .axis(match axis {
                            Axis::Horizontal => nsh_core::geometry::Axis::Horizontal,
                            Axis::Vertical => nsh_core::geometry::Axis::Vertical,
                        })
                        .disabled(move || blocked.get())
                        .on_drag_start(start)
                        .on_drag_move(move |offset: &Points| update(offset.0, false))
                        .on_drag_end(move |offset: &Points| update(offset.0, true)),
                )
        },
    )
}

#[cfg(test)]
mod tests;
