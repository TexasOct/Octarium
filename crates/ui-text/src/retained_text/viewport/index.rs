//! Original-byte physical lines and public shaped visual-row glyph spans.
use std::{collections::HashMap, ops::Range};

use gpui_kit::{
    App, AvailableSpace, Bounds, FontId, GlyphId, Hsla, Pixels, Point, SharedString, Size,
    TextStyle, Window, WrappedLine, point, px, size,
};
#[cfg(test)]
mod tests;

struct Glyph {
    origin: Point<Pixels>,
    font: FontId,
    id: GlyphId,
    size: Pixels,
    emoji: bool,
    byte: usize,
}

struct Row {
    top: Pixels,
    bottom: Pixels,
    physical: usize,
    glyphs: Range<usize>,
}

struct Physical {
    source: Range<usize>,
    top: Pixels,
    bottom: Pixels,
}

pub(super) struct Prepared {
    logger: Option<octarium_logging::Logger>,
    pub(super) wrap_width: Option<Pixels>,
    pub(super) size: Size<Pixels>,
    pub(super) monotone: bool,
    // Retain complete public decorated lines, independently of the row index.
    lines: Vec<WrappedLine>,
    physical: Vec<Physical>,
    rows: Vec<Row>,
    glyphs: Vec<Glyph>,
    overhang: Pixels,
    overhang_x: Pixels,
}

fn glyph_color(
    byte: usize,
    default: Hsla,
    highlights: &octarium_ui_syntax::ForegroundHighlights,
) -> Hsla {
    let ix = highlights.partition_point(|(range, _)| range.end <= byte);
    highlights
        .get(ix)
        .filter(|(range, _)| range.contains(&byte))
        .and_then(|(_, style)| style.color)
        .unwrap_or(default)
}

impl Prepared {
    pub(super) fn new(
        source: &SharedString,
        style: &TextStyle,
        font_size: Pixels,
        line_height: Pixels,
        wrap_width: Option<Pixels>,
        window: &Window,
        cx: &App,
    ) -> Self {
        #[cfg(test)]
        {
            super::metrics::add(super::metrics::Kind::Preparation, 1);
            super::metrics::add(super::metrics::Kind::SourceBytes, source.len());
        }
        let lines = window
            .text_system()
            .shape_text(
                source.clone(),
                font_size,
                &[style.to_run(source.len())],
                wrap_width,
                None,
            )
            .map(|lines| lines.into_vec())
            .unwrap_or_default();
        let mut prepared = Self {
            logger: cx
                .try_global::<crate::instrumentation::TextDiagnostics>()
                .and_then(|d| d.0.clone()),
            wrap_width,
            size: Size::default(),
            monotone: !lines.is_empty(),
            lines,
            physical: Vec::new(),
            rows: Vec::new(),
            glyphs: Vec::new(),
            overhang: px(1.),
            overhang_x: px(1.),
        };
        // Controls and RTL scripts take the complete painter even if a
        // platform happens to emit monotone positions for a particular string.
        prepared.monotone &= !source.chars().any(|ch| {
            matches!(ch as u32,
            0x0590..=0x08ff | 0x200e..=0x200f | 0x202a..=0x202e |
            0x2066..=0x2069 | 0xfb1d..=0xfdff | 0xfe70..=0xfeff)
        });
        let mut byte_start = 0;
        let mut font_bounds = HashMap::new();
        for (physical_ix, (text, line)) in source.split('\n').zip(&prepared.lines).enumerate() {
            let top = prepared.size.height;
            let extent = line.size(line_height);
            prepared.size.height += extent.height;
            prepared.size.width = prepared.size.width.max(extent.width).ceil();
            prepared.physical.push(Physical {
                source: byte_start..byte_start + text.len(),
                top,
                bottom: prepared.size.height,
            });
            let physical_start = byte_start;
            byte_start += text.len() + 1;
            prepared.monotone &= line.len() == text.len();
            let baseline = (line_height - line.ascent() - line.descent()) / 2. + line.ascent();
            let mut boundaries = line.wrap_boundaries.iter().peekable();
            let mut row_top = top;
            let mut glyph_start = prepared.glyphs.len();
            let mut reset_x = Pixels::ZERO;
            let mut previous_x = Pixels::ZERO;
            let mut previous_byte = 0;
            for (run_ix, run) in line.runs().iter().enumerate() {
                let font_box = *font_bounds.entry(run.font_id).or_insert_with(|| {
                    cx.text_system().bounding_box(run.font_id, line.font_size())
                });
                prepared.overhang_x = prepared
                    .overhang_x
                    .max(font_box.origin.x.abs() + font_box.size.width + px(1.));
                for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                    prepared.monotone &= glyph.position.x >= previous_x
                        && glyph.index >= previous_byte
                        && glyph.index <= text.len()
                        && text.is_char_boundary(glyph.index)
                        && f32::from(glyph.position.x).is_finite()
                        && f32::from(glyph.position.y).is_finite();
                    previous_x = glyph.position.x;
                    previous_byte = glyph.index;
                    if boundaries.peek().is_some_and(|boundary| {
                        boundary.run_ix == run_ix && boundary.glyph_ix == glyph_ix
                    }) {
                        boundaries.next();
                        prepared.rows.push(Row {
                            top: row_top,
                            bottom: row_top + line_height,
                            physical: physical_ix,
                            glyphs: glyph_start..prepared.glyphs.len(),
                        });
                        glyph_start = prepared.glyphs.len();
                        row_top += line_height;
                        reset_x = glyph.position.x;
                    }
                    // Public font bounds and the baseline conservatively
                    // cover ink reaching outside the logical visual row.
                    let ink = font_box.origin.y.abs()
                        + font_box.size.height
                        + baseline.abs()
                        + glyph.position.y.abs()
                        + px(1.);
                    prepared.overhang = prepared.overhang.max(ink);
                    prepared.glyphs.push(Glyph {
                        origin: point(
                            glyph.position.x - reset_x,
                            row_top + baseline + glyph.position.y,
                        ),
                        font: run.font_id,
                        id: glyph.id,
                        size: line.font_size(),
                        emoji: glyph.is_emoji,
                        byte: physical_start + glyph.index,
                    });
                }
            }
            prepared.monotone &= boundaries.next().is_none();
            prepared.rows.push(Row {
                top: row_top,
                bottom: row_top + line_height,
                physical: physical_ix,
                glyphs: glyph_start..prepared.glyphs.len(),
            });
            prepared.monotone &= row_top + line_height == prepared.size.height;
        }
        prepared.monotone &= prepared.physical.len() == prepared.lines.len()
            && f32::from(prepared.size.height).is_finite();
        prepared
    }

    pub(super) fn available(&self) -> Size<AvailableSpace> {
        size(
            self.wrap_width
                .map_or(AvailableSpace::MaxContent, AvailableSpace::Definite),
            AvailableSpace::MaxContent,
        )
    }

    pub(super) fn visible_rows(
        &self,
        bounds: Bounds<Pixels>,
        mask: Bounds<Pixels>,
    ) -> Range<usize> {
        let top = bounds.top().max(mask.top());
        let bottom = bounds.bottom().min(mask.bottom());
        if bottom <= top || bounds.right() <= mask.left() || mask.right() <= bounds.left() {
            return 0..0;
        }
        let local_top = top - bounds.top() - self.overhang;
        let local_bottom = bottom - bounds.top() + self.overhang;
        self.rows.partition_point(|row| {
            #[cfg(test)]
            super::metrics::add(super::metrics::Kind::RowSearchSteps, 1);
            row.bottom < local_top
        })..self.rows.partition_point(|row| {
            #[cfg(test)]
            super::metrics::add(super::metrics::Kind::RowSearchSteps, 1);
            row.top <= local_bottom
        })
    }

    pub(super) fn paint(
        &self,
        rows: Range<usize>,
        origin: Point<Pixels>,
        color: Hsla,
        highlights: &octarium_ui_syntax::ForegroundHighlights,
        window: &mut Window,
    ) {
        #[cfg(test)]
        {
            super::metrics::add(super::metrics::Kind::VisualRows, rows.len());
            super::metrics::add(
                super::metrics::Kind::PhysicalLines,
                self.physical_visits(rows.clone()),
            );
        }
        let mut glyph_failures = 0u64;
        let mut emoji_failures = 0u64;
        for row in &self.rows[rows] {
            // Full physical extents/bytes remain independent of the clip.
            let physical = &self.physical[row.physical];
            debug_assert!(row.top >= physical.top && row.bottom <= physical.bottom);
            debug_assert!(physical.source.end >= physical.source.start);
            let layer = Bounds::new(
                origin + point(-self.overhang_x, row.top - self.overhang),
                size(
                    self.size.width + self.overhang_x * 2.,
                    row.bottom - row.top + self.overhang * 2.,
                ),
            );
            let mask = window.content_mask().bounds;
            let left = mask.left() - origin.x - self.overhang_x;
            let right = mask.right() - origin.x + self.overhang_x;
            let glyphs = &self.glyphs[row.glyphs.clone()];
            let first = glyphs.partition_point(|glyph| {
                #[cfg(test)]
                super::metrics::add(super::metrics::Kind::GlyphSearchSteps, 1);
                glyph.origin.x < left
            });
            let last = glyphs.partition_point(|glyph| {
                #[cfg(test)]
                super::metrics::add(super::metrics::Kind::GlyphSearchSteps, 1);
                glyph.origin.x <= right
            });
            window.paint_layer(layer, |window| {
                for glyph in &glyphs[first..last] {
                    #[cfg(test)]
                    super::metrics::add(super::metrics::Kind::Glyphs, 1);
                    let color = glyph_color(glyph.byte, color, highlights);
                    #[cfg(test)]
                    if !highlights.is_empty() {
                        super::record_glyph(glyph.byte, color);
                    }
                    let result = if glyph.emoji {
                        window.paint_emoji(origin + glyph.origin, glyph.font, glyph.id, glyph.size)
                    } else {
                        window.paint_glyph(
                            origin + glyph.origin,
                            glyph.font,
                            glyph.id,
                            glyph.size,
                            color,
                        )
                    };
                    if result.is_err() {
                        if glyph.emoji {
                            emoji_failures += 1;
                        } else {
                            glyph_failures += 1;
                        }
                    }
                }
            });
        }
        crate::instrumentation::paint_degraded(
            self.logger.as_ref(),
            glyph_failures,
            emoji_failures,
        );
    }

    #[cfg(test)]
    pub(super) fn physical_visits(&self, rows: Range<usize>) -> usize {
        if rows.is_empty() {
            return 0;
        }
        self.rows[rows.end - 1].physical - self.rows[rows.start].physical + 1
    }
}
