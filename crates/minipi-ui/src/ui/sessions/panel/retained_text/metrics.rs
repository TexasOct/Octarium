//! Test-only work counters; no timing or native frame-rate inference.
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Preparation,
    SourceBytes,
    MeasurementReuse,
    VisualRows,
    PhysicalLines,
    Glyphs,
    SelectionFallback,
    StyleFallback,
    GeometryFallback,
    MismatchFallback,
    FallbackPaint,
    VerificationLines,
    RowSearchSteps,
    GlyphSearchSteps,
}
const COUNT: usize = 14;
pub(crate) type Counts = [usize; COUNT];
static COUNTERS: [AtomicUsize; COUNT] = [const { AtomicUsize::new(0) }; COUNT];

pub(crate) fn add(kind: Kind, count: usize) {
    COUNTERS[kind as usize].fetch_add(count, Ordering::Relaxed);
}
pub(crate) fn snapshot() -> Counts {
    std::array::from_fn(|i| COUNTERS[i].load(Ordering::Relaxed))
}
pub(crate) fn delta(before: Counts) -> Counts {
    let now = snapshot();
    std::array::from_fn(|i| now[i] - before[i])
}
