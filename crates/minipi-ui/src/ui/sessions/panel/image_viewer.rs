//! Full-size image overlay opened from an expanded payload thumbnail.
//!
//! The panel owns the opened image, so the overlay participates in the panel's
//! own render tree: locale changes reformat its title and close label in place,
//! and closing the session drops the overlay with the panel instead of leaving a
//! window-level dialog behind.
use super::locale::SessionLocale;
use crate::i18n::message::MessageId;
use crate::theme;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::button::Button;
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
        .w(gpui_kit::relative(0.8))
        .h(gpui_kit::relative(0.8))
        .max_w(gpui_kit::px(900.))
        .max_h(gpui_kit::px(700.))
        .rounded(theme::shape::OVERLAY)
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
                .child(
                    div()
                        .text_size(theme::typography::TITLE_SMALL.size)
                        .line_height(theme::typography::TITLE_SMALL.line_height)
                        .child(title.clone()),
                )
                .child(
                    Button::new("session-image-viewer-close")
                        .outline()
                        .compact()
                        .label(close_label)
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
                .size_full()
                .flex()
                .items_center()
                .justify_center()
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
        .bg(gpui_kit::black().alpha(0.55))
        .on_click(move |event, window, cx| close(event, window, cx))
        .child(card)
        .into_any_element()
}
