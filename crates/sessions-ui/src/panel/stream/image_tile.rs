//! Cached image frames. Callers own gallery allocation, captions and viewer state.

use super::information::{IMAGE_THUMBNAIL_HEIGHT, IMAGE_THUMBNAIL_WIDTH, ImageOpenSink};
use super::rows::{GALLERY_SINGLE_TILE_HEIGHT, GALLERY_TILE_HEIGHT};
use crate::theme::{self, MaterialTokens};
use gpui_kit::{
    Div, ElementId, Image, InteractiveElement as _, IntoElement as _, ObjectFit,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, TestSupportExt as _, div,
};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(in crate::panel) enum Presentation {
    Thumbnail,
    Gallery,
    GallerySingle,
}

impl Presentation {
    fn fit(self) -> ObjectFit {
        match self {
            Self::Thumbnail => ObjectFit::Cover,
            Self::Gallery | Self::GallerySingle => ObjectFit::Contain,
        }
    }
}

pub(in crate::panel) struct ImageTile {
    id: ElementId,
    image: Arc<Image>,
    label: SharedString,
    fallback: SharedString,
    presentation: Presentation,
    inherit_fallback_tone: bool,
    open: Option<(ImageOpenSink, SharedString)>,
}

impl ImageTile {
    pub(in crate::panel) fn new(
        id: impl Into<ElementId>,
        image: Arc<Image>,
        label: impl Into<SharedString>,
        fallback: impl Into<SharedString>,
        presentation: Presentation,
    ) -> Self {
        Self {
            id: id.into(),
            image,
            label: label.into(),
            fallback: fallback.into(),
            presentation,
            inherit_fallback_tone: false,
            open: None,
        }
    }

    /// Viewer description is separate from the fallback: gallery callers use
    /// their localized preview title, while thumbnails keep the payload text.
    pub(in crate::panel) fn on_open(
        mut self,
        description: impl Into<SharedString>,
        open: ImageOpenSink,
    ) -> Self {
        self.open = Some((open, description.into()));
        self
    }

    /// Prose galleries inherit their caller's foreground, including user bubbles.
    pub(in crate::panel) fn inherit_fallback_tone(mut self) -> Self {
        self.inherit_fallback_tone = true;
        self
    }

    /// Returns a composable frame; gallery callers retain flex and row geometry.
    pub(in crate::panel) fn render(
        self,
        tokens: &MaterialTokens,
    ) -> gpui_kit::base::ObservedElement<gpui_kit::Stateful<Div>> {
        let inherit_fallback_tone = self.inherit_fallback_tone;
        let fallback = self.fallback;
        let tone = match self.presentation {
            Presentation::Thumbnail => tokens.on_surface_variant,
            Presentation::Gallery | Presentation::GallerySingle => tokens.on_surface,
        };
        let mut tile = div()
            .id(self.id)
            .test_support()
            .aria_label(self.label)
            .rounded(theme::shape::ROW)
            .border_1()
            .border_color(tokens.outline_variant)
            .overflow_hidden();
        tile = match self.presentation {
            Presentation::Thumbnail => tile
                .w(IMAGE_THUMBNAIL_WIDTH)
                .h(IMAGE_THUMBNAIL_HEIGHT)
                .flex_shrink_0(),
            Presentation::Gallery => tile.h(GALLERY_TILE_HEIGHT).bg(tokens.surface_container_low),
            Presentation::GallerySingle => tile
                .h(GALLERY_SINGLE_TILE_HEIGHT)
                .bg(tokens.surface_container_low),
        };
        tile = tile.child(
            gpui_kit::img(self.image.clone())
                .size_full()
                .object_fit(self.presentation.fit())
                .with_fallback(move || {
                    // Scoped below the tile, so repeated gallery fallbacks remain distinct.
                    let mut fallback_element = div()
                        .id("image-tile-fallback")
                        .test_support()
                        .aria_label(fallback.clone());
                    if !inherit_fallback_tone {
                        fallback_element = fallback_element.text_color(tone);
                    }
                    fallback_element.child(fallback.clone()).into_any_element()
                }),
        );
        if let Some((open, description)) = self.open {
            tile = tile.cursor_pointer();
            if matches!(
                self.presentation,
                Presentation::Gallery | Presentation::GallerySingle
            ) {
                tile = tile.hover(|style| style.border_color(tokens.primary));
            }
            let image = self.image;
            tile = tile.on_click(move |_, _, cx| open(&image, &description, cx));
        }
        tile
    }
}

#[cfg(test)]
#[path = "image_tile/tests.rs"]
mod tests;
