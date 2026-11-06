//! Complete public text geometry with current-mask glyph painting.
//!
//! The measured callback only shapes text. Complete StyledText layout is
//! established in prepaint, after the outer layout engine has returned.
mod index;
#[cfg(test)]
pub(crate) mod metrics;
#[cfg(test)]
mod tests;

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui_kit::{
    App, AvailableSpace, Bounds, Element, GlobalElementId, HighlightStyle, Hitbox, HitboxBehavior,
    Hsla, InspectorElementId, LayoutId, Pixels, SharedString, StyledText, TextAlign, TextLayout,
    TextStyle, WhiteSpace, Window,
    base::{
        SelectableText, TextSelection, TextSelectionHandle, TextSelectionRegistration,
        TextSelectionRun,
    },
};
use index::Prepared;

#[cfg(test)]
pub(crate) static COLORED_PAINT: std::sync::Mutex<Vec<(usize, Hsla)>> =
    std::sync::Mutex::new(Vec::new());
#[cfg(test)]
fn record_glyph(byte: usize, color: Hsla) {
    let mut paint = COLORED_PAINT.lock().unwrap();
    if paint.len() > 100_000 {
        paint.clear();
    }
    paint.push((byte, color));
}
#[cfg(test)]
pub(crate) static COLORED_FALLBACKS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Layout asks both intrinsic and definite-width questions on each frame.
/// Keep the intrinsic answer and one actual wrapped constraint independently
/// so those probes cannot evict each other during stable wheel movement.
#[derive(Default)]
struct Measurements {
    intrinsic: Option<Prepared>,
    wrapped: Option<Prepared>,
    active_wrapped: bool,
}

impl Measurements {
    fn current(&self) -> &Prepared {
        if self.active_wrapped {
            &self.wrapped
        } else {
            &self.intrinsic
        }
        .as_ref()
        .expect("full body measured before prepaint")
    }
    fn for_width(&mut self, width: Option<Pixels>) -> &mut Option<Prepared> {
        self.active_wrapped = width.is_some();
        if self.active_wrapped {
            &mut self.wrapped
        } else {
            &mut self.intrinsic
        }
    }
}

pub(super) struct Payload {
    key: String,
    source: SharedString,
    style: TextStyle,
    styled: StyledText,
    fallback: SelectableText,
    prepared: Rc<RefCell<Measurements>>,
    supported: bool,
    font_size: Pixels,
    line_height: Pixels,
    verified: Option<(Option<Pixels>, bool)>,
    selected_background: Option<(Hsla, StyledText)>,
    highlights: octarium_ui_syntax::ForegroundHighlights,
    colored: Option<StyledText>,
}

pub(crate) struct Frame {
    pub(super) fallback: bool,
    hitbox: Hitbox,
    rows: Range<usize>,
}

impl Payload {
    pub(super) fn new(
        key: String,
        handle: TextSelectionHandle,
        source: SharedString,
        style: TextStyle,
        window: &Window,
    ) -> Self {
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = window.pixel_snap(
            style
                .line_height
                .to_pixels(font_size.into(), window.rem_size()),
        );
        let supported = style.text_align == TextAlign::Left
            && style.underline.is_none()
            && style.strikethrough.is_none()
            && style.background_color.is_none()
            && style.text_overflow.is_none()
            && style.line_clamp.is_none()
            && line_height > Pixels::ZERO;
        Self {
            styled: StyledText::new(source.clone()),
            fallback: SelectableText::with_handle(key.clone(), handle, source.clone()),
            key,
            source,
            style,
            prepared: Rc::default(),
            supported,
            font_size,
            line_height,
            verified: None,
            selected_background: None,
            highlights: std::sync::Arc::from([]),
            colored: None,
        }
    }

    /// Colors never invalidate the measured/indexed geometry or Copy handle.
    pub(super) fn set_highlights(&mut self, highlights: octarium_ui_syntax::ForegroundHighlights) {
        if std::sync::Arc::ptr_eq(&self.highlights, &highlights) || self.highlights == highlights {
            return;
        }
        self.colored = (!highlights.is_empty()).then(|| {
            StyledText::new(self.source.clone()).with_highlights(highlights.iter().cloned())
        });
        self.highlights = highlights;
    }

    pub(super) fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> LayoutId {
        if !self.supported {
            return self.fallback.request_layout(id, inspector, window, cx).0;
        }
        let prepared = self.prepared.clone();
        let source = self.source.clone();
        let style = self.style.clone();
        let font_size = self.font_size;
        let line_height = self.line_height;
        window.request_measured_layout(Default::default(), move |known, available, window, cx| {
            let wrap_width = if style.white_space == WhiteSpace::Normal {
                known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    _ => None,
                })
            } else {
                None
            };
            let mut cache = prepared.borrow_mut();
            let cache = cache.for_width(wrap_width);
            if let Some(cache) = cache.as_ref()
                && cache.wrap_width == wrap_width
            {
                #[cfg(test)]
                metrics::add(metrics::Kind::MeasurementReuse, 1);
                return cache.size;
            }
            let result = Prepared::new(
                &source,
                &style,
                font_size,
                line_height,
                wrap_width,
                window,
                cx,
            );
            let full_size = result.size;
            *cache = Some(result);
            full_size
        })
    }

    pub(super) fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut TextSelectionHandle,
        window: &mut Window,
        cx: &mut App,
    ) -> Frame {
        let mut fallback = !self.supported;
        if self.supported {
            let prepared = self.prepared.borrow();
            let prepared = prepared.current();
            let available = prepared.available();
            // Public TextLayout may answer an intrinsic probe with its last
            // wrapped size. Retire that geometry when returning to intrinsic
            // measurement, including the independently retained fallback.
            if prepared.wrap_width.is_none()
                && self.verified.is_some_and(|(width, _)| width.is_some())
            {
                self.styled = StyledText::new(self.source.clone());
                self.fallback = SelectableText::with_handle(
                    self.key.clone(),
                    handle.clone(),
                    self.source.clone(),
                );
            }
            let (layout, ()) = self.styled.request_layout(id, inspector, window, cx);
            window.compute_layout(layout, available, cx);
            let measured = window.layout_bounds(layout).size;
            // Ask the public layout engine to round the prepared measured
            // root too. Its measured-leaf rounding can differ from nearest
            // pixel snapping at fractional scale/line heights.
            let full_size = prepared.size;
            let expected_layout =
                window.request_measured_layout(Default::default(), move |_, _, _, _| full_size);
            window.compute_layout(expected_layout, available, cx);
            let expected = window.layout_bounds(expected_layout).size;
            // Taffy fills a definite-width root. Compare intrinsic full text
            // geometry separately on constraint invalidation, using only the
            // public complete line layouts. Stable frames do not clone/walk
            // that collection again.
            if self
                .verified
                .as_ref()
                .is_none_or(|(width, _)| *width != prepared.wrap_width)
            {
                let mut full_size: gpui_kit::Size<Pixels> = gpui_kit::Size::default();
                let lines = self.styled.layout().line_layouts();
                #[cfg(test)]
                metrics::add(metrics::Kind::VerificationLines, lines.len());
                for line in lines {
                    let extent = line.size(self.styled.layout().line_height());
                    full_size.height += extent.height;
                    full_size.width = full_size.width.max(extent.width).ceil();
                }
                self.verified = Some((prepared.wrap_width, full_size == prepared.size));
            }
            // Compare full extents, including scale snapping. Preserve the
            // already returned outer size if public measurements disagree.
            let mismatch = measured != expected || !self.verified.unwrap().1;
            #[cfg(test)]
            if mismatch {
                metrics::add(metrics::Kind::MismatchFallback, 1);
            }
            fallback = mismatch || !prepared.monotone;
            #[cfg(test)]
            if !prepared.monotone {
                metrics::add(metrics::Kind::GeometryFallback, 1);
            }
            self.styled
                .prepaint(id, inspector, bounds, &mut (), window, cx);
        }
        let local_selection = handle.has_local_selection(cx);
        let selected = local_selection || TextSelection::has_selection(window, cx);
        if !self.supported {
            // Fallback still owns measurement and drawing. This complete
            // public layout supplies the current copy coordinates.
            let (layout, ()) = self.styled.request_layout(id, inspector, window, cx);
            window.compute_layout(layout, complete_available(bounds), cx);
            self.styled
                .prepaint(id, inspector, bounds, &mut (), window, cx);
        }
        if local_selection {
            let color = gpui_kit::base::Theme::global(cx).tokens.colors.selection;
            if self
                .selected_background
                .as_ref()
                .is_none_or(|(previous, _)| *previous != color)
            {
                let highlight = HighlightStyle {
                    background_color: Some(color),
                    ..Default::default()
                };
                self.selected_background = Some((
                    color,
                    StyledText::new(self.source.clone())
                        .with_highlights([(0..self.source.len(), highlight)]),
                ));
            }
            let (_, background) = self
                .selected_background
                .as_mut()
                .expect("selection background initialized");
            let (layout, ()) = background.request_layout(id, inspector, window, cx);
            window.compute_layout(layout, complete_available(bounds), cx);
            background.prepaint(id, inspector, bounds, &mut (), window, cx);
        }
        // The complete highlighted painter is independent of the plain public
        // geometry, so colors do not split shaping or change source positions.
        if let Some(colored) = &mut self.colored {
            let (layout, ()) = colored.request_layout(id, inspector, window, cx);
            window.compute_layout(layout, complete_available(bounds), cx);
            colored.prepaint(id, inspector, bounds, &mut (), window, cx);
        }
        fallback |= selected;
        #[cfg(test)]
        if selected {
            metrics::add(metrics::Kind::SelectionFallback, 1);
        }
        #[cfg(test)]
        if !self.supported {
            metrics::add(metrics::Kind::StyleFallback, 1);
        }
        if fallback {
            if self.supported {
                let available = self.prepared.borrow().current().available();
                let (layout, _) = self.fallback.request_layout(id, inspector, window, cx);
                window.compute_layout(layout, available, cx);
            }
            let hitbox = self
                .fallback
                .prepaint(id, inspector, bounds, handle, window, cx);
            return Frame {
                fallback,
                hitbox,
                rows: 0..0,
            };
        }
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        handle.register(
            TextSelectionRegistration::new(hitbox.clone(), bounds)
                .with_text_bounds(vec![bounds])
                .with_rendered_element(handle, window, cx),
            window,
            cx,
        );
        let rows = self
            .prepared
            .borrow()
            .current()
            .visible_rows(bounds, window.content_mask().bounds);
        Frame {
            fallback,
            hitbox,
            rows,
        }
    }

    pub(super) fn paint(
        &mut self,
        ids: (Option<&GlobalElementId>, Option<&InspectorElementId>),
        bounds: Bounds<Pixels>,
        handle: &mut TextSelectionHandle,
        frame: &mut Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        if frame.fallback {
            if handle.has_local_selection(cx) {
                self.selected_background
                    .as_ref()
                    .expect("selection background prepainted")
                    .1
                    .layout()
                    .paint_background(window, cx)
                    .expect("complete public selection background is laid out");
            }
            #[cfg(test)]
            metrics::add(metrics::Kind::FallbackPaint, 1);
            if let Some(colored) = &mut self.colored {
                // Base 0.7 SelectableText has no highlights setter. Its
                // prepaint still owns registration; use the same public run
                // projection and selection fills, then paint colored glyphs
                // once (including emoji), never overlay monochrome ink.
                let before = TextSelection::selected_text(window, cx);
                let layout = self.styled.layout().clone();
                let projection = handle.update_runs(
                    &[TextSelectionRun::new(
                        self.source.clone(),
                        layout.clone(),
                        bounds,
                    )],
                    cx,
                );
                if before != TextSelection::selected_text(window, cx) {
                    window.refresh();
                }
                let color = gpui_kit::base::Theme::global(cx).tokens.colors.selection;
                for range in projection.ranges().iter().flatten().cloned() {
                    paint_selection(&layout, range, color, window);
                }
                #[cfg(test)]
                COLORED_FALLBACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                colored.paint(ids.0, ids.1, bounds, &mut (), &mut (), window, cx);
            } else {
                self.fallback
                    .paint(ids.0, ids.1, bounds, handle, &mut frame.hitbox, window, cx);
            }
            return;
        }
        // A complete run universe is required for offscreen endpoints,
        // multi-click, touch selection and exact original-source Copy.
        handle.update_runs(
            &[TextSelectionRun::new(
                self.source.clone(),
                self.styled.layout().clone(),
                bounds,
            )],
            cx,
        );
        let cache = self.prepared.borrow();
        let cache = cache.current();
        // Paint uses the current mask too; prepaint may have been retried.
        let current = cache.visible_rows(bounds, window.content_mask().bounds);
        let start = frame.rows.start.max(current.start);
        let end = frame.rows.end.min(current.end).max(start);
        let rows = start..end;
        cache.paint(
            rows,
            bounds.origin,
            self.style.color,
            &self.highlights,
            window,
        );
    }

    pub(super) fn copy_layout(&self) -> TextLayout {
        self.styled.layout().clone()
    }

    #[cfg(test)]
    pub(super) fn physical_visits(&self, frame: &Frame) -> usize {
        self.prepared
            .borrow()
            .current()
            .physical_visits(frame.rows.clone())
    }
}

// Matches the locked public SelectableText selection projection geometry.
// The handle, not syntax colors, decides all selected byte ranges.
fn paint_selection(layout: &TextLayout, range: Range<usize>, color: Hsla, window: &mut Window) {
    let (Some(start), Some(end)) = (
        layout.position_for_index(range.start),
        layout.position_for_index(range.end),
    ) else {
        return;
    };
    let bounds = layout.bounds();
    let height = layout.line_height();
    let mut quads = Vec::new();
    if start.y == end.y {
        quads.push(Bounds::from_corners(
            start,
            gpui_kit::point(end.x, end.y + height),
        ));
    } else {
        quads.push(Bounds::from_corners(
            start,
            gpui_kit::point(bounds.right(), start.y + height),
        ));
        if end.y > start.y + height {
            quads.push(Bounds::from_corners(
                gpui_kit::point(bounds.left(), start.y + height),
                gpui_kit::point(bounds.right(), end.y),
            ));
        }
        quads.push(Bounds::from_corners(
            gpui_kit::point(bounds.left(), end.y),
            gpui_kit::point(end.x, end.y + height),
        ));
    }
    for bounds in quads {
        window.paint_quad(gpui_kit::PaintQuad {
            bounds,
            background: color.into(),
            corner_radii: Default::default(),
            border_widths: Default::default(),
            border_color: gpui_kit::transparent_black(),
            border_style: Default::default(),
        });
    }
}

fn complete_available(bounds: Bounds<Pixels>) -> gpui_kit::Size<AvailableSpace> {
    gpui_kit::size(
        AvailableSpace::Definite(bounds.size.width),
        AvailableSpace::MinContent,
    )
}
