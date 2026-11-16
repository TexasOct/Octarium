//! Native move claims feed the same transaction as explicit split commands.
#[cfg(test)]
mod tests;
use std::{cell::RefCell, rc::Rc};

use nsh_core::{keymap::When, prelude::*};
use octarium_ui_theme::style::{self, ColorRole, dimension, shape};

use crate::nsh::{
    ui::dock::{
        pane::PaneItem,
        tree::{Edge, LeafId, Projection, Rect, Tiling},
    },
    window::drag::{Capture, ViewState},
};

#[derive(Clone, Copy)]
struct Surface {
    root: ElementRef,
    projection: Memo<Projection>,
    gap: Memo<f32>,
    size: ReadSignal<(f32, f32)>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Geometry {
    projection: Projection,
    size: (f32, f32),
    gap: f32,
}

impl Geometry {
    pub(super) fn admits(&self, before: &Tiling, candidate: &Tiling) -> bool {
        let (width, height) = self.size;
        let minimum = dimension::SPLIT_PANE_MIN;
        width.is_finite()
            && height.is_finite()
            && self.gap.is_finite()
            && width > 0.0
            && height > 0.0
            && self.gap >= 0.0
            && self.projection.leaves.len() == before.leaves().len()
            && before.display(width, height, self.gap, minimum) == self.projection
            && candidate
                .project(width, height, self.gap, minimum)
                .leaves
                .iter()
                .all(|(_, rect)| rect.width >= minimum && rect.height >= minimum)
    }

    fn preview(&self, capture: &Capture, target: LeafId, edge: Edge) -> Option<Preview> {
        let (candidate, moved) = capture.proposal(target, edge)?;
        let projection = candidate.project(
            self.size.0,
            self.size.1,
            self.gap,
            dimension::SPLIT_PANE_MIN,
        );
        let rect = projection
            .leaves
            .into_iter()
            .find(|(leaf, _)| *leaf == moved)?
            .1;
        Some(Preview {
            target,
            edge: Some(edge),
            index: None,
            rect,
        })
    }
}

struct Flight {
    nonce: u64,
    capture: Capture,
    at: (f32, f32),
    origin: Option<(f32, f32)>,
    projection: Projection,
    released: bool,
    tabs: Vec<(LeafId, PaneItem, Rect)>,
}

#[derive(Clone, Copy, PartialEq)]
struct Preview {
    target: LeafId,
    edge: Option<Edge>,
    index: Option<usize>,
    rect: Rect,
}

#[derive(Clone)]
pub(crate) struct Coordinator {
    surface: Rc<RefCell<Option<Surface>>>,
    flight: Rc<RefCell<Option<Flight>>>,
    task: Rc<RefCell<Option<Spawned<()>>>>,
    sequence: Rc<std::cell::Cell<u64>>,
    tabs: Rc<RefCell<Vec<(LeafId, PaneItem, ElementRef)>>>,
    preview: Signal<Option<Preview>>,
    active: Signal<bool>,
}

impl Coordinator {
    pub(crate) fn new() -> Self {
        Self {
            surface: Rc::default(),
            flight: Rc::default(),
            task: Rc::default(),
            sequence: Rc::default(),
            tabs: Rc::default(),
            preview: signal(None),
            active: signal(false),
        }
    }

    pub(crate) fn register_tab(&self, leaf: LeafId, item: PaneItem, element: ElementRef) {
        self.tabs.borrow_mut().push((leaf, item.clone(), element));
        let tabs = self.tabs.clone();
        cleanup(move || {
            tabs.borrow_mut()
                .retain(|(id, key, _)| *id != leaf || key != &item)
        });
    }

    pub(super) fn geometry(&self) -> Option<Geometry> {
        let surface = (*self.surface.borrow())?;
        Some(Geometry {
            projection: surface.projection.get_untracked(),
            size: surface.size.get_untracked(),
            gap: surface.gap.get_untracked(),
        })
    }

    pub(crate) fn cancel(&self) {
        self.flight.borrow_mut().take();
        self.preview.set(None);
        self.active.set(false);
        // Keeping the single bounded task until completion lets an outstanding
        // measurement resolve safely. Its nonce can no longer publish anything.
    }

    fn start(&self, state: ViewState, item: Option<PaneItem>, at: Point<Points>) {
        self.cancel();
        let capture = match item {
            Some(item) => state.capture_tab_drag(item),
            None => state.capture_pane_drag(),
        };
        let Some(capture) = capture else {
            return;
        };
        let Some(surface) = *self.surface.borrow() else {
            return;
        };
        let Some(nonce) = self.sequence.get().checked_add(1) else {
            return;
        };
        self.sequence.set(nonce);
        let projection = surface.projection.get_untracked();
        if !projection
            .leaves
            .iter()
            .any(|(id, _)| *id == capture.source)
        {
            return;
        }
        *self.flight.borrow_mut() = Some(Flight {
            nonce,
            capture,
            at: (at.x.0, at.y.0),
            origin: None,
            projection,
            released: false,
            tabs: Vec::new(),
        });
        self.active.set(true);
        // Ask before awaiting. Never infer a root origin from a tab's local x/y.
        let measured = surface.root.measure();
        let tabs: Vec<_> = self
            .tabs
            .borrow()
            .iter()
            .map(|(leaf, item, element)| (*leaf, item.clone(), element.measure()))
            .collect();
        let coordinator = self.clone();
        *self.task.borrow_mut() = Some(spawn(async move {
            let Some(measurement) = measured.await else {
                if coordinator
                    .flight
                    .borrow()
                    .as_ref()
                    .is_some_and(|f| f.nonce == nonce)
                {
                    coordinator.cancel();
                }
                return;
            };
            let mut bounds = Vec::new();
            for (leaf, item, measured) in tabs {
                if let Some(tab) = measured.await {
                    bounds.push((
                        leaf,
                        item,
                        Rect {
                            x: tab.page.x.0 - measurement.page.x.0,
                            y: tab.page.y.0 - measurement.page.y.0,
                            width: tab.frame.size.width.0,
                            height: tab.frame.size.height.0,
                        },
                    ));
                }
            }
            {
                let mut current = coordinator.flight.borrow_mut();
                let Some(flight) = current.as_mut().filter(|f| f.nonce == nonce) else {
                    return;
                };
                flight.origin = Some((measurement.page.x.0, measurement.page.y.0));
                flight.tabs = bounds;
            }
            coordinator.update(&state);
        }));
    }

    fn moved(&self, state: &ViewState, at: Point<Points>, released: bool) {
        if let Some(flight) = self.flight.borrow_mut().as_mut() {
            flight.at = (at.x.0, at.y.0);
            flight.released = released;
        }
        self.update(state);
    }

    fn update(&self, state: &ViewState) {
        let Some(surface) = *self.surface.borrow() else {
            self.cancel();
            return;
        };
        let outcome = {
            let flight = self.flight.borrow();
            let Some(flight) = flight.as_ref() else {
                return;
            };
            if !state.drag_fresh(&flight.capture)
                || surface.projection.get_untracked() != flight.projection
            {
                // The RefCell guard ends with this block, before cancellation.
                None
            } else if let Some(origin) = flight.origin {
                let point = (flight.at.0 - origin.0, flight.at.1 - origin.1);
                let preview = target_at(&flight.capture, point, &flight.tabs);
                Some((flight.capture.clone(), flight.released, preview))
            } else {
                return;
            }
        };
        let Some((capture, released, preview)) = outcome else {
            self.cancel();
            return;
        };
        self.preview.set(preview);
        if released {
            self.cancel();
            if let Some(preview) = preview {
                state.drop_tab_to(&capture, preview.target, preview.edge, preview.index);
            }
        }
    }
}

/// Edges split; the centre merges. Header drops insert in tab order.
/// Outside drops cancel. All edge previews share the commit size admission.
fn target_at(
    capture: &Capture,
    at: (f32, f32),
    bounds: &[(LeafId, PaneItem, Rect)],
) -> Option<Preview> {
    let geometry = capture.geometry.as_ref()?;
    for (target, rect) in &geometry.projection.leaves {
        if at.0 < rect.x
            || at.0 > rect.x + rect.width
            || at.1 < rect.y
            || at.1 > rect.y + rect.height
        {
            continue;
        }
        if at.1 < rect.y + dimension::PANE_HEADER {
            let items = &capture
                .placements
                .destinations
                .get(&(capture.workspace.clone(), *target))?
                .items;
            capture.item.as_ref()?;
            // Native measurements include real title widths and scroll offsets.
            // Never guess slots by dividing the available header width.
            let mut hit = None;
            for (index, item) in items.iter().enumerate() {
                let Some((_, _, tab)) = bounds
                    .iter()
                    .find(|(id, key, _)| id == target && key == item)
                else {
                    continue;
                };
                if at.0 >= tab.x && at.0 <= tab.x + tab.width {
                    let after = at.0 >= tab.x + tab.width * 0.5;
                    hit = Some((
                        index + usize::from(after),
                        if after { tab.x + tab.width } else { tab.x },
                    ));
                    break;
                }
            }
            let (index, marker) = hit?;
            return Some(Preview {
                target: *target,
                edge: None,
                index: Some(index.min(items.len())),
                rect: Rect {
                    x: marker,
                    y: rect.y + dimension::TAB_INSET_Y,
                    width: 2.0,
                    height: dimension::PANE_HEADER - 2.0 * dimension::TAB_INSET_Y,
                },
            });
        }
        let content = Rect {
            y: rect.y + dimension::PANE_HEADER,
            height: (rect.height - dimension::PANE_HEADER).max(0.0),
            ..*rect
        };
        let (x, y) = (at.0 - content.x, at.1 - content.y);
        if x < 0.0
            || y < 0.0
            || x > content.width
            || y > content.height
            || content.width <= 0.0
            || content.height <= 0.0
        {
            continue;
        }
        let distances = [
            (x / content.width, Edge::Left),
            ((content.width - x) / content.width, Edge::Right),
            (y / content.height, Edge::Top),
            ((content.height - y) / content.height, Edge::Bottom),
        ];
        let (distance, edge) = distances.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        if distance > 0.25 {
            return (capture.item.is_some() && *target != capture.source).then_some(Preview {
                target: *target,
                edge: None,
                index: None,
                rect: content,
            });
        }
        return geometry.preview(capture, *target, edge);
    }
    None
}

/// The close button is a sibling; it never inherits this move claim.
pub(crate) fn tab(
    state: ViewState,
    item: impl Fn() -> PaneItem + 'static,
    button: nsh_base::ButtonElement,
) -> impl IntoElement {
    claimed(state, move || Some(item()), button)
        .min_w(px(0.0))
        .flex_shrink(1.0)
}

pub(crate) fn pane_grip(state: ViewState, button: nsh_base::ButtonElement) -> impl IntoElement {
    claimed(state, || None, button)
}

fn claimed(
    state: ViewState,
    item: impl Fn() -> Option<PaneItem> + 'static,
    button: nsh_base::ButtonElement,
) -> nsh_core::element::View {
    let claim = state.clone();
    let start = state.clone();
    let moving = state.clone();
    let release = state.clone();
    let cancel = state;
    view()
        .flex_none()
        .child(button)
        .claim_touches(TouchClaim::on_move().ask(move |request: &ClaimRequest| {
            let moved = request.event.gesture.delta;
            if !claim.navigation_blocked()
                && claim.closes.with_untracked(|q| q.requests.is_empty())
                && moved.x.0.hypot(moved.y.0) >= 4.0
            {
                request.claim();
            }
        }))
        .keep_touches(true)
        .on_responder_grant(move |event: &ResponderEvent| {
            start.dock_drag.start(start.clone(), item(), event.page);
        })
        .on_responder_move(move |event: &ResponderEvent| {
            moving.dock_drag.moved(&moving, event.page, false)
        })
        .on_responder_release(move |event: &ResponderEvent| {
            release.dock_drag.moved(&release, event.page, true)
        })
        .on_responder_terminate(move |_: &ResponderEvent| cancel.dock_drag.cancel())
}

pub(crate) fn overlay(
    state: ViewState,
    root: ElementRef,
    projection: Memo<Projection>,
    gap: Memo<f32>,
    size: ReadSignal<(f32, f32)>,
) -> impl IntoElement {
    *state.dock_drag.surface.borrow_mut() = Some(Surface {
        root,
        projection,
        gap,
        size,
    });
    let released = state.dock_drag.clone();
    cleanup(move || {
        released.cancel();
        released.surface.borrow_mut().take();
    });
    let guarded = state.clone();
    effect(move || {
        // Subscribe to invalidating facts, including begin-and-cancel close
        // decisions and composition that ends before pointer release.
        guarded.topology.get();
        guarded.placements.get();
        guarded.closes.get();
        guarded
            .model
            .with(|m| (m.request, m.service.clone(), m.selected.clone()));
        guarded.navigation_blocked();
        projection.get();
        gap.get();
        size.get();
        guarded.dock_drag.update(&guarded);
    });
    let escape = state.dock_drag.clone();
    effect(move || {
        if escape.active.get() {
            let cancel = escape.clone();
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    ..Default::default()
                },
                move |_| cancel.cancel(),
            );
        }
    });
    let preview = state.dock_drag.preview;
    view()
        .absolute()
        .inset(px(0.0))
        .z_index(6)
        .pointer_events(nsh_core::PointerEvents::None)
        .child(when(
            move || preview.get().is_some(),
            move || {
                view()
                    .element_ref(&octarium_ui_theme::occlusion::region(|| true))
                    .absolute()
                    .left(move || px(preview.get().map_or(0.0, |p| p.rect.x)))
                    .top(move || px(preview.get().map_or(0.0, |p| p.rect.y)))
                    .w(move || px(preview.get().map_or(0.0, |p| p.rect.width)))
                    .h(move || px(preview.get().map_or(0.0, |p| p.rect.height)))
                    .rounded(px(shape::TAB))
                    .bg(style::color(ColorRole::Raised))
                    .opacity(0.65)
                    .border(px(1.0))
                    .border_color(style::color(ColorRole::Accent))
            },
        ))
}
