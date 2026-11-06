//! Session-private retained full-height selectable text leaf.
//!
//! Each scoped slot retains complete public `StyledText` selection geometry,
//! an indexed current-mask glyph painter and a complete `SelectableText`
//! fallback. Leases return the same concrete payload to their own slot on
//! `Drop`; independently mounted siblings never share mutable layout/handles.
//!
//! Identity is keyed on the stable element key, the source allocation and the
//! effective window typography plus rem scale. Width changes are left to the
//! exact measured-constraint cache; a real source/style change rebuilds once
//! and updates the explicit [`TextSelectionHandle`] fallback Copy text.

mod commands;
mod viewport;

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Element, ElementId, Entity, FocusHandle,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, RenderOnce, SharedString,
    TextStyle, Window, base::TextSelectionHandle,
};
#[cfg(test)]
pub(super) use viewport::metrics;
#[cfg(test)]
pub(crate) use viewport::{COLORED_FALLBACKS, COLORED_PAINT};

#[cfg(test)]
static CONSTRUCTIONS: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
static REUSE: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
static STATE_DROPS: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
static SOURCE_COMPARISONS: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
static PAINT_SOURCE_LINES: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
pub(super) fn paint_source_lines() -> usize {
    PAINT_SOURCE_LINES.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(super) fn source_comparisons() -> usize {
    SOURCE_COMPARISONS.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(super) fn constructions() -> usize {
    CONSTRUCTIONS.load(Ordering::Relaxed)
}
#[cfg(test)]
pub(super) fn reuse() -> usize {
    REUSE.load(Ordering::Relaxed)
}
#[cfg(test)]
pub(super) fn state_drops() -> usize {
    STATE_DROPS.load(Ordering::Relaxed)
}

/// Each simultaneous lease owns its own element, source and selection handle.
struct Slot {
    identity: Option<GlobalElementId>,
    instance: Option<viewport::Payload>,
    leased: bool,
    source: SharedString,
    copy_source: SharedString,
    style: TextStyle,
    rem: Pixels,
    scale: f32,
    handle: TextSelectionHandle,
    focus: FocusHandle,
    copy_geometry: Option<(gpui_kit::TextLayout, gpui_kit::Bounds<Pixels>)>,
    #[cfg(test)]
    source_lines: usize,
}

/// Keyed window state that owns one retained leaf. A stable body reuses the
/// same payload; a source/typography/rem/scale change rebuilds it.
pub(super) struct RetainedTextState {
    key: String,
    slots: Vec<Rc<RefCell<Slot>>>,
}

impl RetainedTextState {
    fn new(key: String, _source: SharedString, _cx: &mut Context<Self>) -> Self {
        Self {
            key,
            slots: Vec::new(),
        }
    }

    /// Reuse the available slot for this scoped mount identity. Active slots
    /// cannot be modified, so an older lease cannot return stale state over a
    /// newer one. Removing a sibling cannot change the surviving handle.
    fn checkout(
        &mut self,
        identity: Option<&GlobalElementId>,
        source: &SharedString,
        highlights: &octarium_ui_syntax::ForegroundHighlights,
        copy_source: &SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> (viewport::Payload, Rc<RefCell<Slot>>) {
        let style = window.text_style();
        let rem = window.rem_size();
        let scale = window.scale_factor();
        let slot = self
            .slots
            .iter()
            .find(|slot| {
                let slot = slot.borrow();
                !slot.leased && slot.identity.as_ref() == identity
            })
            .cloned()
            .unwrap_or_else(|| {
                let handle = TextSelectionHandle::new(source.to_string(), cx);
                let focus = commands::focus_for(&handle, cx);
                let slot = Rc::new(RefCell::new(Slot {
                    identity: identity.cloned(),
                    instance: None,
                    leased: false,
                    source: source.clone(),
                    copy_source: copy_source.clone(),
                    style: style.clone(),
                    rem,
                    scale,
                    handle,
                    focus,
                    copy_geometry: None,
                    #[cfg(test)]
                    source_lines: source.split('\n').count(),
                }));
                commands::install_copy(&slot, cx);
                self.slots.push(slot.clone());
                slot
            });
        let mut retained = slot.borrow_mut();
        let source_changed = if std::ptr::eq(retained.source.as_ptr(), source.as_ptr()) {
            false
        } else {
            #[cfg(test)]
            SOURCE_COMPARISONS.fetch_add(1, Ordering::Relaxed);
            retained.source != *source
        };
        let style_changed =
            retained.style != style || retained.rem != rem || retained.scale != scale;
        if source_changed || style_changed {
            retained.copy_geometry = None;
        }
        if source_changed {
            retained
                .handle
                .set_fallback_copy_text(source.to_string(), cx);
            #[cfg(test)]
            {
                retained.source_lines = source.split('\n').count();
            }
        }
        // Adopt equal-byte allocations too: the next frame compares pointers.
        retained.source = source.clone();
        retained.copy_source = copy_source.clone();
        retained.style = style;
        retained.rem = rem;
        retained.scale = scale;
        let existing = retained
            .instance
            .take()
            .filter(|_| !source_changed && !style_changed);
        let mut selectable = if let Some(selectable) = existing {
            #[cfg(test)]
            REUSE.fetch_add(1, Ordering::Relaxed);
            selectable
        } else {
            #[cfg(test)]
            CONSTRUCTIONS.fetch_add(1, Ordering::Relaxed);
            viewport::Payload::new(
                self.key.clone(),
                retained.handle.clone(),
                source.clone(),
                retained.style.clone(),
                window,
            )
        };
        selectable.set_highlights(highlights.clone());
        retained.leased = true;
        drop(retained);
        (selectable, slot)
    }
}

impl Drop for RetainedTextState {
    fn drop(&mut self) {
        #[cfg(test)]
        STATE_DROPS.fetch_add(1, Ordering::Relaxed);
    }
}

/// Return this frame's leaf to its own slot without borrowing keyed state.
pub(super) struct LeasedText {
    selectable: Option<viewport::Payload>,
    handle: TextSelectionHandle,
    slot: Rc<RefCell<Slot>>,
}

impl Drop for LeasedText {
    fn drop(&mut self) {
        if let Some(selectable) = self.selectable.take() {
            let mut slot = self.slot.borrow_mut();
            slot.instance.replace(selectable);
            slot.leased = false;
        }
    }
}

/// Entry point returned by content and Markdown code/literal renderers.
pub fn render(key: String, source: SharedString) -> RetainedText {
    RetainedText {
        key,
        source,
        highlights: std::sync::Arc::from([]),
    }
}

#[cfg(test)]
pub(super) fn test_state(cx: &mut App) -> Entity<RetainedTextState> {
    cx.new(|cx| RetainedTextState::new("duplicate-state".into(), "".into(), cx))
}

#[cfg(test)]
pub(super) fn test_shared_state(
    key: &str,
    source: SharedString,
    state: Entity<RetainedTextState>,
) -> impl IntoElement {
    RetainedTextElement {
        key: key.into(),
        copy_source: source.clone(),
        source,
        state,
        highlights: std::sync::Arc::from([]),
    }
}

#[derive(IntoElement)]
pub struct RetainedText {
    key: String,
    source: SharedString,
    highlights: octarium_ui_syntax::ForegroundHighlights,
}
impl RetainedText {
    pub(crate) fn with_highlights(
        mut self,
        highlights: octarium_ui_syntax::ForegroundHighlights,
    ) -> Self {
        self.highlights = highlights;
        self
    }
}

impl RenderOnce for RetainedText {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let copy_source = self.source.clone();
        if let Some((visible, colors)) =
            crate::ansi::cached_projection(&self.key, self.source.clone(), window, cx)
        {
            self.source = visible;
            self.highlights = colors;
        }
        let key = self.key.clone();
        let source = self.source.clone();
        let state = window.use_keyed_state(format!("{key}-retained"), cx, move |_, cx| {
            RetainedTextState::new(key.clone(), source.clone(), cx)
        });
        RetainedTextElement {
            key: self.key,
            source: self.source,
            copy_source,
            state,
            highlights: self.highlights,
        }
    }
}

struct RetainedTextElement {
    key: String,
    source: SharedString,
    copy_source: SharedString,
    state: Entity<RetainedTextState>,
    highlights: octarium_ui_syntax::ForegroundHighlights,
}

impl IntoElement for RetainedTextElement {
    type Element = RetainedTextElement;

    fn into_element(self) -> RetainedTextElement {
        self
    }
}

impl Element for RetainedTextElement {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.key.clone().into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let source = self.source.clone();
        let (selectable, handle, focus, slot) = cx.update_entity(&self.state, |state, cx| {
            let (selectable, slot) =
                state.checkout(id, &source, &self.highlights, &self.copy_source, window, cx);
            let (handle, focus) = {
                let retained = slot.borrow();
                (retained.handle.clone(), retained.focus.clone())
            };
            (selectable, handle, focus, slot)
        });
        // The command scope is frame-local; only the concrete full-height
        // payload and participant/focus identities persist in their slot.
        let lease = LeasedText {
            selectable: Some(selectable),
            handle: handle.clone(),
            slot,
        };
        let mut scope = commands::scope(focus, handle, lease).into_any_element();
        let layout = scope.request_layout(window, cx);
        (layout, scope)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
        scope: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        scope.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
        scope: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        scope.paint(window, cx);
    }
}

impl IntoElement for LeasedText {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for LeasedText {
    type RequestLayoutState = ();
    type PrepaintState = viewport::Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let layout = self
            .selectable
            .as_mut()
            .expect("retained selectable is leased for layout")
            .request_layout(id, inspector_id, window, cx);
        (layout, ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> viewport::Frame {
        let payload = self
            .selectable
            .as_mut()
            .expect("retained selectable is leased for prepaint");
        let frame = payload.prepaint(id, inspector_id, bounds, &mut self.handle, window, cx);
        self.slot.borrow_mut().copy_geometry = Some((payload.copy_layout(), bounds));
        frame
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
        _: &mut (),
        prepaint: &mut viewport::Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Counts actual physical lines visited (full coverage on fallback).
        #[cfg(test)]
        PAINT_SOURCE_LINES.fetch_add(
            if prepaint.fallback {
                self.slot.borrow().source_lines
            } else {
                self.selectable.as_ref().unwrap().physical_visits(prepaint)
            },
            Ordering::Relaxed,
        );
        self.selectable
            .as_mut()
            .expect("retained selectable is leased for paint")
            .paint(
                (id, inspector_id),
                bounds,
                &mut self.handle,
                prepaint,
                window,
                cx,
            );
    }
}
