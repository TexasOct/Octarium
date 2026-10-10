//! App-owned observation of the width and typography rendered Markdown text
//! actually receives.
//!
//! The pinned Base `TextView` measures an ordinary paragraph with an `Inline`
//! element (a `StyledText`) and mixed ordinary/inline-code content with an
//! `InlineFlow`. Both resolve their wrap width from the layout space their
//! parent hands them and both read the inherited [`TextStyle`], but Base keeps
//! that geometry private per element. Nothing in the app could say whether a
//! text run measured and painted at the real inner content width or at a wider
//! ancestor's width; the earlier investigation could only compare whole column
//! and background wrapper bounds.
//!
//! [`TextRootProbe`] is a transparent element placed around one rendered text
//! root. It returns the child's own layout, hands the child the same space and,
//! at prepaint, records the exact width and resolved typography that reached
//! the text. [`shape_lines`] then wraps a plain-text sample with those same
//! inputs through the public `StyledText`/[`gpui_kit::TextLayout`] API, so a
//! focused test can compare shaped run line extents against the width the
//! production text actually used. This observes the real app-owned seam without
//! touching the maintained AST, the Base renderer or the source mapping.

#[cfg(test)]
use gpui_kit::StyledText;
#[cfg(test)]
use gpui_kit::TextStyle;
#[cfg(test)]
use gpui_kit::TextStyleRefinement;
use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Window,
};
use std::panic::Location;

/// One text root's resolved layout inputs for a frame.
///
/// `content_width` is the width the root's parent handed it in logical pixels,
/// which is the definite wrap width Base passes down to `Inline`/`InlineFlow`.
/// `rem_size` is the window rem scale, and `text_style` is the resolved body
/// typography both element paths read.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct TextRoot {
    pub(crate) content_width: Pixels,
    pub(crate) rem_size: Pixels,
    pub(crate) text_style: TextStyle,
}

#[cfg(test)]
thread_local! {
    static RECORDED: std::cell::RefCell<Vec<TextRoot>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Record one text root, ignoring an exact repeat within the same frame.
#[cfg(test)]
pub(crate) fn record(root: TextRoot) {
    RECORDED.with_borrow_mut(|recorded| {
        let seen = recorded.iter().any(|seen| {
            seen.content_width == root.content_width
                && seen.rem_size == root.rem_size
                && seen.text_style == root.text_style
        });
        if !seen {
            recorded.push(root);
        }
    });
}

/// Every distinct text root recorded since the last [`clear`].
#[cfg(test)]
pub(crate) fn recorded() -> Vec<TextRoot> {
    RECORDED.with_borrow(Clone::clone)
}

/// Drop the recorded text roots before a measurement frame.
#[cfg(test)]
pub(crate) fn clear() {
    RECORDED.with_borrow_mut(Vec::clear);
}

/// The committed shape of a plain-text sample: how many wrapped lines it took
/// and the widest line it committed.
#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) struct ShapedText {
    /// Physical lines the sample wrapped into.
    pub(crate) line_count: usize,
    /// Widest committed line, in logical pixels.
    pub(crate) widest: Pixels,
}

/// Wrap a single plain-text run at `wrap_width` using the recorded typography
/// and report the wrapped line count and the widest committed line.
///
/// The production paragraph path is a `StyledText` measured under exactly these
/// inputs, so shaping the same text the same way exposes the wrap geometry the
/// renderer commits: a line either stays at its natural width or is bounded by
/// the observed content width.
#[cfg(test)]
pub(crate) fn shape_lines(
    text: &str,
    root: &TextRoot,
    wrap_width: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> ShapedText {
    use gpui_kit::AvailableSpace;
    use gpui_kit::Refineable as _;
    use gpui_kit::SharedString;

    let mut styled = StyledText::new(SharedString::from(text.to_owned()));
    window.with_rem_size(Some(root.rem_size), |window| {
        window.with_text_style(
            Some(root.text_style.subtract(&TextStyleRefinement::default())),
            |window| {
                let (layout_id, ()) = styled.request_layout(None, None, window, cx);
                window.compute_layout(
                    layout_id,
                    gpui_kit::size(
                        AvailableSpace::Definite(wrap_width),
                        AvailableSpace::MaxContent,
                    ),
                    cx,
                );
            },
        )
    });
    let mut line_count = 0usize;
    let mut widest = Pixels::ZERO;
    for line in styled.layout().line_layouts().iter() {
        line_count += line.wrap_boundaries().len() + 1;
        widest = widest.max(line.width());
    }
    ShapedText {
        line_count: line_count.max(1),
        widest,
    }
}

/// A transparent element that records the layout handed to its child.
///
/// It adds no style and returns the child's own layout id, so the surrounding
/// view measures and paints byte-for-byte as it did without the probe; only the
/// record at prepaint is new, and that runs under `cfg(test)`.
pub(super) struct TextRootProbe {
    inner: AnyElement,
}

impl TextRootProbe {
    pub(super) fn new(inner: AnyElement) -> Self {
        Self { inner }
    }
}

impl IntoElement for TextRootProbe {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for TextRootProbe {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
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
        _bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        #[cfg(test)]
        record(TextRoot {
            content_width: _bounds.size.width,
            rem_size: window.rem_size(),
            text_style: window.text_style(),
        });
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
    }
}
