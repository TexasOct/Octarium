//! One generation-fenced background decode per admitted image snapshot.
use std::sync::Arc;

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, TestSupportExt as _, Window,
    component::StyledExt as _,
};
use octarium_ui_text::image::PreparedImage;

use super::RetainedEditor;

pub(super) enum ImageState {
    Loading,
    Ready(PreparedImage),
    Failed(String),
}
impl ImageState {
    pub fn render(
        &self,
        label: &str,
        tokens: &octarium_ui_theme::MaterialTokens,
    ) -> gpui_kit::AnyElement {
        let content = gpui_kit::div()
            .id("file-image-preview")
            .test_support()
            .aria_label(label.to_owned())
            .flex_1()
            .min_w_0()
            .min_h_0()
            .v_flex()
            .p_4()
            .gap_2();
        match self {
            Self::Loading => content
                .child(gpui_kit::component::spinner::Spinner::new())
                .into_any_element(),
            Self::Failed(error) => content
                .child(
                    gpui_kit::div()
                        .id("file-image-error")
                        .test_support()
                        .aria_label(error.clone())
                        .text_color(tokens.error)
                        .child(error.clone()),
                )
                .into_any_element(),
            Self::Ready(image) => content
                .child(
                    gpui_kit::div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .relative()
                        .child(
                            gpui_kit::img(image.image.clone())
                                .absolute()
                                .size_full()
                                .object_fit(gpui_kit::ObjectFit::Contain),
                        ),
                )
                .child(
                    gpui_kit::div()
                        .id("file-image-metadata")
                        .test_support()
                        .aria_label(image.metadata())
                        .text_sm()
                        .text_color(tokens.on_surface_variant)
                        .child(image.metadata()),
                )
                .into_any_element(),
        }
    }
}
impl RetainedEditor {
    pub(super) fn invalidate_image(&mut self) {
        self.image_generation = self
            .image_generation
            .checked_add(1)
            .expect("image generation exhausted");
        self.image_task = None;
        self.image = None;
    }
    pub(super) fn install_image(
        &mut self,
        bytes: Arc<[u8]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.invalidate_image();
        self.error = None;
        self.diagram_preview.invalidate();
        self.preview_source = None;
        self.preview = false;
        self.editor = None;
        self.subscription = None;
        self.search_bar = None;
        if let Some(syntax) = self.syntax.take() {
            syntax.close();
        }
        self.image = Some(ImageState::Loading);
        let generation = self.image_generation;
        let decode = cx
            .background_executor()
            .spawn(async move { octarium_ui_text::image::decode(&bytes) });
        self.image_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = decode.await;
            let _ = this.update_in(cx, |this, _, cx| {
                if this.image_generation != generation {
                    return;
                }
                this.image = Some(match result {
                    Ok(image) => ImageState::Ready(image),
                    Err(error) => ImageState::Failed(error),
                });
                this.image_task = None;
                cx.notify();
            });
        }));
        if let Some(prior) = self.pending_focus.take()
            && window.focused(cx) == prior
        {
            self.focus(window, cx);
        }
        cx.notify();
    }
}
