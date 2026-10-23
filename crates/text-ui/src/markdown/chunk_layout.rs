//! Layout-versioned geometry for the windowed Markdown document.
//!
//! A large document renders as a stack of top-level block chunks. Each chunk's
//! height comes from laying its real content out against a [`LayoutKey`]: the
//! actual content width plus the resolved typography, mono family and block
//! geometry that feed the text style. Offscreen chunks do not lay their content
//! out; they reserve either a height measured under the current key or a stale
//! *estimate* carried from an earlier key.
//!
//! The previous cache keyed heights by width alone. On a width change it cleared
//! every height, and each chunk's probe then wrote its own wrapper height back
//! as a fresh measurement. A wrapper that was still holding an old spacer
//! therefore registered that spacer's height as a new-width measurement, and
//! the wrong height stuck for every offscreen chunk.
//!
//! This module keeps the two apart. A measurement is stamped with the key that
//! produced it ([`ChunkLayout::is_current`]); adopting a new key retires the
//! measurement to an estimate without losing the height; and only a wrapper
//! that laid out real content commits a height. A spacer records visibility
//! alone, so an old spacer can never re-enter as a measurement.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash as _, Hasher};

use gpui_kit::{Pixels, SharedString, px};

use crate::theme;

/// Typography and block metrics that determine a chunk's laid-out height. The
/// values are the ones the production text style and block builders resolve;
/// colour is deliberately absent, so a colour-only theme change keeps the same
/// key and reuses every measurement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextMetrics {
    pub(crate) body_size: Pixels,
    pub(crate) body_line_height: Pixels,
    pub(crate) heading_sizes: [Pixels; 6],
    pub(crate) heading_line_heights: [Pixels; 6],
    pub(crate) code_size: Pixels,
    pub(crate) code_line_height: Pixels,
    pub(crate) rem_size: Pixels,
    pub(crate) paragraph_gap_rems: f32,
    pub(crate) code_padding: Pixels,
    pub(crate) list_gap: Pixels,
}

impl TextMetrics {
    /// Metrics the current theme resolves for `rem_size`. `rem_size` comes from
    /// the window, since the paragraph gap and the chunk stack gap are
    /// rem-relative.
    #[cfg(test)]
    pub(crate) fn theme(rem_size: Pixels) -> Self {
        Self::for_body(rem_size, super::BODY_TYPOGRAPHY)
    }

    pub(crate) fn for_body(rem_size: Pixels, body: theme::TypeToken) -> Self {
        let headings = [1, 2, 3, 4, 5, 6].map(|level| super::heading_typography(body, level));
        let code = super::code_typography(body);
        Self {
            body_size: body.size,
            body_line_height: body.line_height,
            heading_sizes: headings.map(|heading| heading.size),
            heading_line_heights: headings.map(|heading| heading.line_height),
            code_size: code.size,
            code_line_height: code.line_height,
            rem_size,
            paragraph_gap_rems: super::PARAGRAPH_GAP_REMS,
            code_padding: theme::spacing::SM,
            list_gap: theme::spacing::XS,
        }
    }
}

fn bits(value: Pixels) -> u32 {
    f32::from(value).to_bits()
}

/// Geometry inputs for one measured chunk. Two layout passes with equal keys
/// reuse measured heights; a width, typography, mono or block change produces a
/// different key and retires those heights to estimates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LayoutKey {
    width_bits: u32,
    body_size_bits: u32,
    body_line_height_bits: u32,
    heading_size_bits: [u32; 6],
    heading_line_height_bits: [u32; 6],
    code_size_bits: u32,
    code_line_height_bits: u32,
    rem_bits: u32,
    paragraph_gap_bits: u32,
    code_padding_bits: u32,
    list_gap_bits: u32,
    mono_hash: u64,
    body_font_hash: u64,
}

impl std::hash::Hash for LayoutKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.width_bits.hash(state);
        self.body_size_bits.hash(state);
        self.body_line_height_bits.hash(state);
        self.heading_size_bits.hash(state);
        self.heading_line_height_bits.hash(state);
        self.code_size_bits.hash(state);
        self.code_line_height_bits.hash(state);
        self.rem_bits.hash(state);
        self.paragraph_gap_bits.hash(state);
        self.code_padding_bits.hash(state);
        self.list_gap_bits.hash(state);
        self.mono_hash.hash(state);
        self.body_font_hash.hash(state);
    }
}

impl LayoutKey {
    /// The key for a chunk laid out at `width` with the given mono family and
    /// resolved metrics.
    pub(crate) fn for_render(width: Pixels, mono: &SharedString, metrics: TextMetrics) -> Self {
        let mut hasher = DefaultHasher::new();
        mono.as_ref().hash(&mut hasher);
        Self {
            width_bits: bits(width),
            body_size_bits: bits(metrics.body_size),
            body_line_height_bits: bits(metrics.body_line_height),
            heading_size_bits: metrics.heading_sizes.map(bits),
            heading_line_height_bits: metrics.heading_line_heights.map(bits),
            code_size_bits: bits(metrics.code_size),
            code_line_height_bits: bits(metrics.code_line_height),
            rem_bits: bits(metrics.rem_size),
            paragraph_gap_bits: metrics.paragraph_gap_rems.to_bits(),
            code_padding_bits: bits(metrics.code_padding),
            list_gap_bits: bits(metrics.list_gap),
            mono_hash: hasher.finish(),
            body_font_hash: 0,
        }
    }

    pub(crate) fn with_body_font(mut self, family: &str) -> Self {
        let mut hasher = DefaultHasher::new();
        family.hash(&mut hasher);
        self.body_font_hash = hasher.finish();
        self
    }

    /// The content width the key was built for. Logical pixels.
    #[allow(dead_code)]
    pub(crate) fn width(self) -> Pixels {
        px(f32::from_bits(self.width_bits))
    }

    /// Stable fingerprint of every key field, for test observation of layout
    /// version changes.
    #[allow(dead_code)]
    pub(crate) fn fingerprint(self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    /// Height to reserve for this chunk, whether measured or an estimate.
    height: Option<Pixels>,
    /// True only while `height` was produced by laying out real content under
    /// the layout's current key.
    current: bool,
    /// Whether the chunk last intersected the viewport plus overscan.
    visible: bool,
}

impl Entry {
    const EMPTY: Self = Self {
        height: None,
        current: false,
        visible: false,
    };
}

/// What a probe observed, split so the caller notifies only for a real geometry
/// change and not merely for a visibility change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ObserveOutcome {
    /// The layout key advanced; measurements were retired to estimates.
    pub(crate) version_changed: bool,
    /// A committed height or a visibility flag changed the stored geometry.
    pub(crate) value_changed: bool,
}

/// Per-chunk geometry for one windowed document.
#[derive(Clone)]
pub(crate) struct ChunkLayout {
    key: Option<LayoutKey>,
    entries: Vec<Entry>,
}

impl ChunkLayout {
    pub(crate) fn new() -> Self {
        Self {
            key: None,
            entries: Vec::new(),
        }
    }

    /// Drop every measurement and the layout version. Used when the source
    /// change replaces the chunk plan.
    pub(crate) fn reset(&mut self, count: usize) {
        self.key = None;
        self.entries.clear();
        self.entries.resize(count, Entry::EMPTY);
    }

    /// Number of chunks tracked. Equals the chunk count after [`Self::reset`].
    #[allow(dead_code)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    #[allow(dead_code)]
    pub(crate) fn key(&self) -> Option<LayoutKey> {
        self.key
    }

    /// Height to reserve now: a measurement under the current key or a stale
    /// estimate. `None` means the chunk has never laid out.
    pub(crate) fn height(&self, index: usize) -> Option<Pixels> {
        self.entries.get(index).and_then(|entry| entry.height)
    }

    /// The stored height was produced by laying out real content under the
    /// current key. A stale estimate reports `false`.
    #[allow(dead_code)]
    pub(crate) fn is_current(&self, index: usize) -> bool {
        self.entries.get(index).is_some_and(|entry| entry.current)
    }

    pub(crate) fn is_visible(&self, index: usize) -> bool {
        self.entries.get(index).is_some_and(|entry| entry.visible)
    }

    /// A chunk lays out real content when it is near the viewport, or when it
    /// has no height at all to stand in for it. Everything else renders a
    /// spacer from its stored estimate.
    pub(crate) fn needs_layout(&self, index: usize) -> bool {
        self.is_visible(index) || self.height(index).is_none()
    }

    /// Adopt the key for the current layout pass. A different key retires every
    /// measurement to an estimate: the height survives to size a spacer, but no
    /// longer counts as a measurement for the new pass. Resolving this before
    /// any commit is what stops an old spacer height being adopted as current.
    pub(crate) fn adopt_key(&mut self, key: LayoutKey) -> bool {
        if self.key == Some(key) {
            return false;
        }
        for entry in &mut self.entries {
            entry.current = false;
        }
        self.key = Some(key);
        true
    }

    /// Record one probe result. `measurement` is `Some` only when the wrapper
    /// laid out real content; a spacer passes `None` and can only update
    /// visibility, so a stale spacer height never re-enters as a measurement.
    pub(crate) fn observe(
        &mut self,
        index: usize,
        key: LayoutKey,
        measurement: Option<Pixels>,
        visible: bool,
    ) -> ObserveOutcome {
        if index >= self.entries.len() {
            return ObserveOutcome::default();
        }
        let version_changed = self.adopt_key(key);
        let entry = &mut self.entries[index];
        let mut value_changed = false;
        if let Some(height) = measurement
            && (entry.height != Some(height) || !entry.current)
        {
            entry.height = Some(height);
            entry.current = true;
            value_changed = true;
        }
        if entry.visible != visible {
            entry.visible = visible;
            value_changed = true;
        }
        ObserveOutcome {
            version_changed,
            value_changed,
        }
    }
}

impl Default for ChunkLayout {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod font_tests {
    use super::*;

    #[test]
    fn body_font_change_retires_existing_chunk_measurements() {
        let key = LayoutKey::for_render(px(600.), &"Mono".into(), TextMetrics::theme(px(16.)));
        let first = key.with_body_font("First");
        let second = key.with_body_font("Second");
        let mut layout = ChunkLayout::new();
        layout.reset(2);
        layout.observe(0, first, Some(px(100.)), true);
        layout.observe(1, first, Some(px(200.)), false);
        assert!(layout.is_current(1));
        assert!(
            layout
                .observe(0, second, Some(px(120.)), true)
                .version_changed
        );
        assert!(!layout.is_current(1));
        assert_eq!(layout.height(1), Some(px(200.)));
        assert!(!layout.observe(1, second, None, true).version_changed);
        assert!(layout.needs_layout(1));
    }
}
