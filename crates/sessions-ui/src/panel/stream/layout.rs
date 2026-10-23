//! Shared reading-column geometry for the session stream and its composer.
//!
//! The transcript rows and the composer draw one centered, bounded reading
//! column. Each region applies the outer [`GUTTER`] to its own parent and then
//! places a [`column`] inside it, so the transcript's containing block and the
//! composer's frame share a pair of edges by construction rather than by two
//! expressions that happen to agree.
//!
//! This module owns how the raw tokens in [`crate::theme`] resolve against an
//! actual parent: the column width, its centered origin and the inner text area
//! for a real pane width, plus the one element builder both surfaces compose.
//! The theme keeps colours, spacing, shape and the maximum-width token; the
//! placed-frame rules live here.
//!
//! Units: every value is in logical pixels measured against the pane content
//! origin, unless the name says otherwise. `pane_width` is the width the pane
//! hands to the stream/composer region *before* the region applies [`GUTTER`].

use gpui_kit::{Div, Pixels, px};

use crate::theme;

/// Outer gutter each region applies to its pane content on both sides: the
/// scroller's row wrapper and the composer's spacing wrapper each own this
/// inset for their own region. Logical pixels.
pub(in crate::panel) const GUTTER: Pixels = theme::sizing::CONTENT_GUTTER;

/// Inset from the column edge to the text area on each side. Logical pixels.
pub(in crate::panel) const TEXT_INSET: Pixels = theme::sizing::STREAM_CONTENT_INSET;

/// Hard cap for the full column width. Logical pixels.
///
/// Consumed by the transcript and row layers once they compose against this
/// foundation; the focused tests pin it against the rendered column.
#[allow(dead_code)]
pub(in crate::panel) const MAX_COLUMN_WIDTH: Pixels = theme::sizing::SESSION_CONTENT_MAX_WIDTH;

/// The composer's single outline border, on each side. Logical pixels.
pub(in crate::panel) const COMPOSER_BORDER: Pixels = px(1.0);

/// The control size whose editor padding the composer resolves.
pub(in crate::panel) const COMPOSER_SIZE: gpui_kit::component::Size =
    gpui_kit::component::Size::Medium;

/// Kit 0.7 reserves ten pixels at the end of every soft-wrapped row.
/// Balance that reserve across the two sides without changing source text.
pub(in crate::panel) const COMPOSER_WRAP_RESERVE: Pixels = px(10.);
/// Eleven 20px rows plus Medium's vertical padding fit below the 240px cap.
pub(in crate::panel) const COMPOSER_MAX_ROWS: usize = 11;
pub(in crate::panel) const COMPOSER_MAX_HEIGHT: Pixels = px(240.);

/// Horizontal padding the composer's input frame needs so the draft text starts
/// at [`TEXT_INSET`]. The frame border and the Kit editor padding already cover
/// part of the inset, so only the remainder is added here.
pub(in crate::panel) fn composer_input_padding() -> Pixels {
    (TEXT_INSET - COMPOSER_BORDER - COMPOSER_SIZE.input_px()).max(px(0.))
}

/// Horizontal padding the composer's toolbar row needs so its controls stop at
/// [`TEXT_INSET`] from the frame edge, sharing the body text boundary.
pub(in crate::panel) fn composer_toolbar_padding() -> Pixels {
    (TEXT_INSET - COMPOSER_BORDER).max(px(0.))
}

/// One reading column resolved against an actual parent width, plus the
/// accessors the transcript, row and test layers share.
///
/// The transcript rows and the composer frame both span [`Self::width`]; body
/// text and payload surfaces live inside [`Self::text_width`]. `origin_x` is
/// the column's left edge relative to the pane content origin, matching the
/// `mx_auto` centring the builder relies on. All accessors are logical pixels.
///
/// This foundation ships before its consumers, so an isolated library build
/// sees the pure accessors as unused even though the focused tests exercise
/// them.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::panel) struct ReadingColumn {
    pane_width: Pixels,
}

#[allow(dead_code)]
impl ReadingColumn {
    /// Resolves the column for a parent whose content region is `pane_width`
    /// logical pixels wide. A zero or fractional width clamps like the DOM
    /// layout the builders rely on, so a collapsed pane yields a zero column
    /// rather than a negative one.
    pub(in crate::panel) fn for_pane(pane_width: Pixels) -> Self {
        Self {
            pane_width: pane_width.max(px(0.)),
        }
    }

    /// Width of the pane region this column was resolved against.
    pub(in crate::panel) fn pane_width(self) -> Pixels {
        self.pane_width
    }

    /// Full column width (`C`): the pane region minus both gutters, clamped at
    /// zero and capped at [`MAX_COLUMN_WIDTH`]. This is the frame width the
    /// composer draws and the row spans, not the width available to body text.
    pub(in crate::panel) fn width(self) -> Pixels {
        theme::sizing::session_content_width(self.pane_width)
    }

    /// Width available to body text (`T`) inside the column, after both
    /// [`TEXT_INSET`] insets. Never negative.
    pub(in crate::panel) fn text_width(self) -> Pixels {
        (self.width() - TEXT_INSET * 2.0).max(px(0.))
    }

    /// The inset from the column edge to the text area, on each side.
    pub(in crate::panel) fn text_inset(self) -> Pixels {
        TEXT_INSET
    }

    /// The column's left edge relative to the pane content origin. The builder
    /// centres the column with `mx_auto`; a pane narrower than both gutters
    /// and the cap collapses the column to the gutter, so the origin never
    /// lands left of it.
    pub(in crate::panel) fn origin_x(self) -> Pixels {
        GUTTER.max((self.pane_width - self.width()) / 2.0)
    }

    /// The text area's left edge relative to the pane content origin.
    pub(in crate::panel) fn text_left(self) -> Pixels {
        self.origin_x() + TEXT_INSET
    }

    /// The text area's right edge relative to the pane content origin.
    pub(in crate::panel) fn text_right(self) -> Pixels {
        self.origin_x() + self.width() - TEXT_INSET
    }

    /// Outer width a padded surface must span so its inner text width equals
    /// [`Self::text_width`]. `padding` is the surface's own per-side inset.
    pub(in crate::panel) fn padded_surface_width(self, padding: Pixels) -> Pixels {
        self.text_width() + padding * 2.0
    }

    /// Outer right edge a padded surface must reach so its inner text right
    /// edge aligns with [`Self::text_right`]. `padding` is the surface's own
    /// per-side inset: the surface frame reaches `padding` past the text area,
    /// and its inner text stops exactly at the shared boundary.
    pub(in crate::panel) fn padded_surface_right(self, padding: Pixels) -> Pixels {
        self.text_right() + padding
    }
}

/// The shared column element, composed by the transcript row and the composer
/// frame. Delegates to the theme recipe so the `w_full().max_w(..).mx_auto()`
/// shape and the 880 px cap live in one place instead of a second expression
/// that drifts.
pub(in crate::panel) fn column() -> Div {
    theme::sizing::session_content_box()
}
