//! One owner-scoped full-image modal shared by transcript and draft attachments.
use octarium_ui_theme::style::{
    self, ColorRole, ModernStyled, dimension, shape, space, typography,
};

use super::*;

mod geometry;
mod sizing;
use geometry::Geometry;

/// Mount directly in an open branch. Closing/removing that branch releases the
/// full-resolution lease and all viewer-local geometry and keyboard bindings.
pub fn mount_viewer(
    key: impl Into<String>,
    request: ImageRequest,
    labels: impl IntoReactive<ImageLabels>,
    close: impl Fn() + Clone + 'static,
) -> AnyElement {
    let labels = labels.into_reactive();
    let labels = computed(move || labels.get());
    let name = request.label().to_owned();
    let title = computed(move || {
        if name.is_empty() {
            labels.get().preview
        } else {
            name.clone()
        }
    });
    let state = load(request, Resolution::Full);
    let viewport = signal((0.0, 0.0));
    let header_height = signal(sizing::HEADER_HEIGHT);
    let footer_height = signal(sizing::FOOTER_HEIGHT);
    let card_size = computed(move || {
        let source = state.with(|s| {
            s.as_ref()
                .and_then(|r| r.as_ref().ok())
                .map(|r| (r.width, r.height))
        });
        sizing::card_size(
            viewport.get(),
            source,
            header_height.get() + footer_height.get(),
        )
    });
    let geometry = signal(Geometry::default());
    let status = signal(NativeStatus::Loading);
    let ready = computed(move || state.with(|s| matches!(s, Some(Ok(_)))));
    let diagnostic = computed(move || {
        state.with(|s| match s {
            None => labels.get().loading,
            Some(Err(error)) => format!("{}: {error}", labels.get().unavailable),
            Some(Ok(_)) => match status.get() {
                NativeStatus::Loading => labels.get().loading,
                NativeStatus::Ready => String::new(),
                NativeStatus::Failed(error) => format!("{}: {error}", labels.get().unavailable),
            },
        })
    });
    // Preserve complete diagnostics even when a tiny source's canvas is too
    // short for the visible overlay; this detail never participates in sizing.
    let details = computed(move || {
        let metadata = state.with(|s| match s {
            Some(Ok(raster)) => raster.metadata.clone(),
            _ => String::new(),
        });
        format!(
            "{metadata}\n{}\n{} · {}",
            diagnostic.get(),
            labels.get().actual_size,
            labels.get().controls_hint
        )
    });
    let dragging = signal(false);
    let drag_origin = signal((0.0, 0.0));
    let close_button = element_ref();
    let focused = std::cell::Cell::new(false);
    for key in [
        "plus",
        "shift+plus",
        "minus",
        "0",
        "1",
        "left",
        "right",
        "up",
        "down",
    ] {
        on_key_with(
            key,
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                repeat: true,
                ..Default::default()
            },
            move |key| {
                if !ready.get() {
                    return;
                }
                geometry.update(|g| match key {
                    "plus" | "shift+plus" => g.zoom(1.25, g.center()),
                    "minus" => g.zoom(0.8, g.center()),
                    "0" => g.fit(),
                    "1" => g.actual(),
                    "left" => g.pan_to((g.offset().0 + 40.0, g.offset().1)),
                    "right" => g.pan_to((g.offset().0 - 40.0, g.offset().1)),
                    "up" => g.pan_to((g.offset().0, g.offset().1 + 40.0)),
                    "down" => g.pan_to((g.offset().0, g.offset().1 - 40.0)),
                    _ => {}
                });
            },
        );
    }
    let cancel = close.clone();
    octarium_ui_theme::occlusion::modal();
    dialog()
        .key(key.into())
        .test_id("image-viewer")
        .label(move || title.get())
        .accessibility_description(move || details.get())
        .close_on_escape(true)
        .close_on_backdrop_press(true)
        .close_on_swipe(false)
        .on_cancel(cancel)
        .on_close({ let close = close.clone(); move || close() })
        .child(view().flex_1().relative().child(
            view().absolute().inset(px(0.0)).items_center().justify_center()
                .on_layout(move |bounds: &nsh_core::Bounds<Points>| {
                    viewport.set((bounds.size.width.0, bounds.size.height.0));
                })
                .child(view().test_id("image-viewer-card").element_ref(&octarium_ui_theme::occlusion::region(|| true)).flex_col().flex_none()
                    .on_layout(move |_: &nsh_core::Bounds<Points>| {
                        // Move focus out of the retained composer only after the
                        // modal and its button have actually been inserted.
                        if !focused.replace(true) { close_button.focus(); }
                    })
                    .w(move || px(card_size.get().0)).h(move || px(card_size.get().1))
                    .min_w(px(0.0)).min_h(px(0.0))
                    .bg(style::color(ColorRole::Pane))
                    .border(px(dimension::BORDER)).border_color(style::color(ColorRole::Border))
                    .rounded(px(shape::PANE)).overflow_hidden()
                    .child(view().test_id("image-viewer-header").flex_none().flex_row().items_center().gap(px(space::SM))
                        .on_layout(move |bounds: &nsh_core::Bounds<Points>| header_height.set(bounds.size.height.0))
                        .px(px(space::MD)).py(px(space::XS))
                        .bg(style::color(ColorRole::Chrome))
                        .child(style::icon("image"))
                        .child(text(move || title.get()).modern_type(typography::UI)
                            .text_color(style::color(ColorRole::Text)).flex_1().min_w(px(0.0)).number_of_lines(1u32)
                            .tooltip(text(move || details.get()).modern_secondary().into_element()))
                        .child(style::icon_action("close").element_ref(&close_button)
                            .accessibility_label(move || Some(labels.get().close.into()))
                            .on_press(close)))
                    .child(view().test_id("image-viewer-canvas").flex_1().min_h(px(0.0)).min_w(px(0.0))
                        .relative().overflow_hidden().bg(style::color(ColorRole::Inset))
                        .on_layout(move |bounds: &nsh_core::Bounds<Points>| {
                            geometry.update(|g| g.resize(bounds.size.width.0, bounds.size.height.0));
                        })
                        .style_when(move || geometry.get().can_pan(), |s| s.cursor(Cursor::Grab))
                        .style_when(move || dragging.get(), |s| s.cursor(Cursor::Grabbing))
                        .on_wheel(move |e: &WheelEvent| {
                            if !ready.get() { return; }
                            let delta = e.delta.points(px(20.0)).y.0;
                            if delta.is_finite() && delta != 0.0 {
                                geometry.update(|g| g.zoom((-delta * 0.005).clamp(-1.0, 1.0).exp(), (e.position.x.0, e.position.y.0)));
                            }
                        })
                        .claim_touches(TouchClaim::on_move().ask(move |r: &ClaimRequest| {
                            let d = r.event.gesture.delta;
                            if geometry.get().can_pan() && d.x.0.hypot(d.y.0) >= 4.0 { r.claim(); }
                        }))
                        .keep_touches(true)
                        .on_responder_grant(move |_: &ResponderEvent| { drag_origin.set(geometry.get().offset()); dragging.set(true); })
                        .on_responder_move(move |e: &ResponderEvent| {
                            let origin = drag_origin.get();
                            geometry.update(|g| g.pan_to((origin.0 + e.gesture.delta.x.0, origin.1 + e.gesture.delta.y.0)));
                        })
                        .on_responder_release(move |_: &ResponderEvent| dragging.set(false))
                        .on_responder_terminate(move |_: &ResponderEvent| dragging.set(false))
                        .child(dynamic(move || state.with(|s| match s {
                            Some(Ok(raster)) => {
                                geometry.update(|g| g.image(raster.width, raster.height));
                                let lease = raster.clone();
                                image(raster.uri.clone())
                                    .absolute()
                                    .left(move || px(geometry.get().origin().0))
                                    .top(move || px(geometry.get().origin().1))
                                    .w(move || px(geometry.get().size().0))
                                    .h(move || px(geometry.get().size().1))
                                    .object_fit(ResizeMode::Contain)
                                    .on_load(move |_: &nsh_core::Size<nsh_core::geometry::DevicePixels>| {
                                        let _ = &lease;
                                        status.set(NativeStatus::Ready);
                                    })
                                    .on_error(move |error: &str| status.set(NativeStatus::Failed(error.to_owned())))
                                    .into_element()
                            }
                            _ => view().into_element(),
                        })))
                        .child(view().absolute().inset(px(0.0)).items_center().justify_center().p(px(space::MD))
                            .style_when(move || diagnostic.get().is_empty(), |s| s.hidden())
                            .child(text(move || diagnostic.get()).modern_type(typography::UI)
                                .text_color(style::color(ColorRole::Muted)).number_of_lines(4u32))))
                    .child(scroll().test_id("image-viewer-footer").horizontal().scrollbar(false).flex_none()
                        .h(px(sizing::FOOTER_HEIGHT)).min_w(px(0.0))
                        .on_layout(move |bounds: &nsh_core::Bounds<Points>| footer_height.set(bounds.size.height.0))
                        .bg(style::color(ColorRole::Chrome))
                        .child(view().test_id("image-viewer-controls").flex_row().items_center().justify_center()
                            .min_w(px(sizing::TOOLBAR_WIDTH)).w_full().gap(px(space::XS)).p(px(space::SM))
                            .child(view().flex_none()
                                .tooltip(text(move || labels.get().zoom_out).modern_secondary().into_element())
                                .child(style::icon_action("minus")
                                    .accessibility_label(move || Some(labels.get().zoom_out.into()))
                                    .disabled(move || !ready.get() || !geometry.get().can_zoom_out())
                                    .on_press(move || geometry.update(|g| g.zoom(0.8, g.center())))))
                            .child(text(move || format!("{:.0}%", geometry.get().scale() * 100.0))
                                .test_id("image-viewer-scale").modern_type(typography::UI).text_color(style::color(ColorRole::Text))
                                .flex_none().w(px(sizing::SCALE_WIDTH)).text_center())
                            .child(view().flex_none()
                                .tooltip(text(move || labels.get().zoom_in).modern_secondary().into_element())
                                .child(style::icon_action("plus")
                                    .accessibility_label(move || Some(labels.get().zoom_in.into()))
                                    .disabled(move || !ready.get() || !geometry.get().can_zoom_in())
                                    .on_press(move || geometry.update(|g| g.zoom(1.25, g.center())))))
                            .child(view().flex_none()
                                .tooltip(text(move || labels.get().fit).modern_secondary().into_element())
                                .child(style::icon_action("maximize")
                                    .accessibility_label(move || Some(labels.get().fit.into()))
                                    .selected(move || geometry.get().is_fit()).disabled(move || !ready.get())
                                    .on_press(move || geometry.update(Geometry::fit)))))))
        ))
        .into_element()
}
