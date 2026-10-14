//! Full-size image overlay opened from an expanded payload thumbnail.
//!
//! The panel owns the opened image, so the overlay participates in the panel's
//! own render tree: locale changes reformat its title and close label in place,
//! and closing the session drops the overlay with the panel instead of leaving a
//! window-level dialog behind.
use super::locale::SessionLocale;
use crate::i18n::message::MessageId;
use crate::theme;
use gpui_kit::component::button::Button;
use gpui_kit::component::{IconName, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, TestSupportExt as _, Window,
    div,
};
use std::rc::Rc;
use std::sync::Arc;

/// One image opened from a payload thumbnail, with the text representation it
/// replaced so the overlay can keep an accessible description.
#[derive(Clone)]
pub(super) struct ViewerImage {
    pub(super) image: Arc<gpui_kit::Image>,
    pub(super) text: SharedString,
    /// The muted line under the title: dimensions, size and format.
    pub(super) meta: SharedString,
    /// Width over height, when the retained bytes allow a header probe. The
    /// overlay uses it to take the picture's shape instead of a fixed box.
    pub(super) aspect: Option<f32>,
}

/// Height the picture area keeps when its own dimensions cannot be read, so an
/// unreadable payload's text fallback still has a readable box.
const VIEWER_UNKNOWN_PICTURE_HEIGHT: gpui_kit::Pixels = gpui_kit::px(240.);

/// The viewer's metadata line, plus the picture's aspect ratio when the header
/// can be read. The prototype prints `{width} × {height} · {size} · {mime}`;
/// Pi's image block carries only a mime type and base64 data, so no filename
/// exists to print. The probe is a header read over bytes already in memory,
/// run once when the overlay opens instead of during row paint.
pub(super) fn metadata(image: &gpui_kit::Image) -> (SharedString, Option<f32>) {
    let dimensions = image::ImageReader::new(std::io::Cursor::new(image.bytes()))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok());
    let mut parts: Vec<String> = Vec::new();
    if let Some((width, height)) = dimensions {
        parts.push(format!("{width} × {height}"));
    }
    parts.push(file_size(image.bytes().len()));
    parts.push(image.format().mime_type().to_owned());
    let aspect = dimensions.and_then(|(width, height)| {
        (width > 0 && height > 0).then(|| width as f32 / height as f32)
    });
    (SharedString::from(parts.join(" · ")), aspect)
}

/// The prototype's size formatting: whole kilobytes below one mebibyte, one
/// decimal above it.
fn file_size(bytes: usize) -> String {
    const KIB: f64 = 1024.;
    const MIB: f64 = KIB * 1024.;
    let bytes = bytes as f64;
    if bytes < MIB {
        format!("{} KB", (bytes / KIB).ceil() as u64)
    } else {
        format!("{:.1} MB", bytes / MIB)
    }
}

/// Dismisses the panel-owned viewer. Shared by the backdrop and the close
/// control, so the panel supplies one listener instead of two.
pub(super) type ViewerClose = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Render the dismissible overlay above the panel content. The backdrop and the
/// close control both close it; a click on the card stops there.
pub(super) fn render(
    viewer: &ViewerImage,
    tokens: &theme::MaterialTokens,
    locale: &SessionLocale,
    close: ViewerClose,
) -> gpui_kit::AnyElement {
    let title = locale.text(MessageId::SessionImagePreview);
    let close_label = locale.text(MessageId::SessionImageClose);
    let placeholder = viewer.text.clone();
    let tone = tokens.on_surface_variant;
    let card = div()
        .id("session-image-viewer-card")
        .test_support()
        .aria_label(viewer.text.clone())
        .v_flex()
        .gap(theme::spacing::SM)
        .p(theme::spacing::MD)
        // The prototype sizes the dialog to the image: `min(1000px, 92vw)` wide
        // with no fixed height, capped at `90dvh`. A fixed height used to
        // letterbox every image inside an 80% box, which is what left the empty
        // band above and below a wide screenshot.
        .w(gpui_kit::relative(0.92))
        .max_w(gpui_kit::px(1000.))
        .max_h(gpui_kit::relative(0.9))
        .rounded(theme::shape::APPEARANCE_PANEL)
        .border_1()
        .border_color(tokens.outline_variant)
        .bg(tokens.surface_container_high)
        .text_color(tokens.on_surface)
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .gap(theme::spacing::SM)
                .flex_shrink_0()
                .pl(theme::spacing::XS)
                .child(
                    div()
                        .v_flex()
                        .min_w_0()
                        .gap(gpui_kit::px(2.))
                        .child(
                            div()
                                .text_size(theme::typography::TITLE_SMALL.size)
                                .line_height(theme::typography::TITLE_SMALL.line_height)
                                .child(title.clone()),
                        )
                        .child(
                            div()
                                .id("session-image-viewer-meta")
                                .test_support()
                                .aria_label(viewer.meta.clone())
                                .text_size(theme::typography::LABEL_SMALL.size)
                                .line_height(theme::typography::LABEL_SMALL.line_height)
                                .text_color(tokens.on_surface_variant)
                                .child(viewer.meta.clone()),
                        ),
                )
                .child(
                    Button::new("session-image-viewer-close")
                        .outline()
                        .compact()
                        .icon(IconName::Close)
                        .tooltip(close_label.clone())
                        .accessibility_label(close_label)
                        .on_click({
                            let close = close.clone();
                            move |event, window, cx| close(event, window, cx)
                        }),
                ),
        )
        .child(
            div()
                .id("session-image-viewer-image")
                .test_support()
                .aria_label(viewer.text.clone())
                .w_full()
                .min_h_0()
                .rounded(theme::shape::ROW)
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                // A width-only image element takes the picture's own pixel
                // height, which for a small picture is a one-pixel box. Giving
                // the area the picture's aspect ratio is what makes the card as
                // tall as the picture at the card's width.
                .when_some(viewer.aspect, |area, aspect| area.aspect_ratio(aspect))
                .when(viewer.aspect.is_none(), |area| {
                    area.h(VIEWER_UNKNOWN_PICTURE_HEIGHT)
                })
                .child(
                    gpui_kit::img(viewer.image.clone())
                        .size_full()
                        .object_fit(gpui_kit::ObjectFit::Contain)
                        // Corrupt bytes fall back to the same placeholder the
                        // thumbnail would show.
                        .with_fallback(move || {
                            div()
                                .text_color(tone)
                                .child(placeholder.clone())
                                .into_any_element()
                        }),
                ),
        );
    div()
        .id("session-image-viewer")
        .test_support()
        .aria_label(title)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui_kit::black().alpha(0.75))
        .on_click(move |event, window, cx| close(event, window, cx))
        .child(card)
        .into_any_element()
}
