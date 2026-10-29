//! Paint-only selection inheritance for independently retained list fragments.
//!
//! Base limits a drag whose endpoints share one TextView to that participant.
//! Application list fragments still belong to the enclosing source interval;
//! highlight wholly covered fragments without enrolling extra Copy participants.
use std::ops::Range;

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, Entity, GlobalElementId, Hsla, InspectorElementId,
    IntoElement, LayoutId, Pixels, WeakEntity, Window,
    base::{RangeHighlight, RenderedText, TextSelectionHandle, TextViewState},
};

#[derive(Clone)]
pub(super) struct SelectionOwner {
    pub(super) view: WeakEntity<TextViewState>,
    pub(super) document_all: Option<TextSelectionHandle>,
}
impl SelectionOwner {
    fn covers(&self, range: &Range<usize>, cx: &App) -> bool {
        self.document_all
            .as_ref()
            .is_some_and(|handle| handle.has_local_selection(cx))
            || self
                .view
                .upgrade()
                .and_then(|view| view.read(cx).selected_source_range())
                .is_some_and(|selected| selected.start <= range.start && selected.end >= range.end)
    }
}

pub(super) struct Bridge {
    inner: AnyElement,
    owner: Option<SelectionOwner>,
    range: Range<usize>,
    view: Entity<TextViewState>,
    applied: Entity<Option<(RenderedText, Hsla)>>,
    color: Hsla,
}
impl Bridge {
    pub(super) fn new(
        inner: impl IntoElement,
        owner: Option<SelectionOwner>,
        range: Range<usize>,
        view: Entity<TextViewState>,
        applied: Entity<Option<(RenderedText, Hsla)>>,
        color: Hsla,
    ) -> Self {
        Self {
            inner: inner.into_any_element(),
            owner,
            range,
            view,
            applied,
            color,
        }
    }
}
impl IntoElement for Bridge {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for Bridge {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.inner.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner.prepaint(window, cx);
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner.paint(window, cx);
        let Some(owner) = self.owner.clone() else {
            return;
        };
        let range = self.range.clone();
        let view = self.view.downgrade();
        let applied = self.applied.downgrade();
        let color = self.color;
        // Source endpoints are committed during paint. Read them after the
        // enclosing TextView has finished, and request at most one new frame.
        window.defer(cx, move |window, cx| {
            let (Some(view), Some(applied)) = (view.upgrade(), applied.upgrade()) else {
                return;
            };
            let text = view.read(cx).rendered_text();
            let selected_here = view.read(cx).selected_source_range().is_some();
            let next = (owner.covers(&range, cx) && !selected_here && !text.is_empty())
                .then_some((text, color));
            if *applied.read(cx) == next {
                return;
            }
            let accepted = view.update(cx, |view, cx| {
                if let Some((text, color)) = &next {
                    view.set_range_highlights([RangeHighlight::new(0..text.len(), *color)], cx)
                        .is_ok()
                } else {
                    view.clear_range_highlights(cx);
                    true
                }
            });
            if accepted {
                applied.update(cx, |applied, _| *applied = next);
                window.refresh();
            }
        });
    }
}
