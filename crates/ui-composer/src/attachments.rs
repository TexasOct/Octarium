//! Presentational attachment rail for draft composers.
//!
//! The feature owns the payload, import jobs, preview decoding and removal
//! effects. This module owns the shared tile silhouette, the remove affordance
//! and the wrapping rail, so the session composer and the pre-session draft
//! draw one attachment surface.
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    Window,
    base::Button,
    black,
    component::{Icon, IconName, Sizable as _, StyledExt as _},
    div, px, rems, white,
};
use minipi_ui_theme::{MaterialTokens, shape, spacing};

/// A tile/open/remove callback owned by the feature.
pub type AttachmentAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// One attachment tile. `preview` wins over `status`; a clickable `open` wraps
/// the preview without changing the tile silhouette.
pub struct AttachmentItem {
    pub id: ElementId,
    pub remove_id: ElementId,
    pub name: SharedString,
    pub remove_label: SharedString,
    pub on_remove: AttachmentAction,
    pub preview: Option<AnyElement>,
    pub status: Option<AnyElement>,
    pub open_id: Option<ElementId>,
    pub open_label: Option<SharedString>,
    pub on_open: Option<AttachmentAction>,
}

impl AttachmentItem {
    pub fn new(
        id: impl Into<ElementId>,
        remove_id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        remove_label: impl Into<SharedString>,
        on_remove: AttachmentAction,
    ) -> Self {
        Self {
            id: id.into(),
            remove_id: remove_id.into(),
            name: name.into(),
            remove_label: remove_label.into(),
            on_remove,
            preview: None,
            status: None,
            open_id: None,
            open_label: None,
            on_open: None,
        }
    }

    pub fn preview(mut self, preview: impl IntoElement) -> Self {
        self.preview = Some(preview.into_any_element());
        self
    }

    pub fn status(mut self, status: impl IntoElement) -> Self {
        self.status = Some(status.into_any_element());
        self
    }

    pub fn open(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on_open: AttachmentAction,
    ) -> Self {
        self.open_id = Some(id.into());
        self.open_label = Some(label.into());
        self.on_open = Some(on_open);
        self
    }
}

/// Wrapping, scroll-bounded rail of [`AttachmentItem`]s.
pub struct AttachmentRail {
    id: ElementId,
    items: Vec<AttachmentItem>,
    max_height: Option<Pixels>,
}

impl AttachmentRail {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            max_height: None,
        }
    }

    pub fn item(mut self, item: AttachmentItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn max_height(mut self, height: Pixels) -> Self {
        self.max_height = Some(height);
        self
    }

    pub fn build(
        self,
        tokens: &MaterialTokens,
    ) -> gpui_kit::base::ObservedElement<gpui_kit::Stateful<Div>> {
        let mut rail = div()
            .id(self.id)
            .test_support()
            .w_full()
            .min_w_0()
            .h_flex()
            .flex_wrap()
            .gap(spacing::SM)
            .p(spacing::SM);
        if let Some(height) = self.max_height {
            rail = rail.max_h(height).overflow_y_scroll();
        }
        for item in self.items {
            let mut tile = div()
                .id(item.id)
                .test_support()
                .aria_label(item.name.clone())
                .relative()
                // Evidence above the writing area, not a second writing surface.
                .w(rems(4.5))
                .h(rems(3.75))
                .flex_shrink_0()
                .rounded(shape::ROW)
                .bg(tokens.surface_container_low)
                .border_1()
                .border_color(tokens.outline_variant)
                .overflow_hidden();
            match (item.preview, item.open_id, item.on_open) {
                (Some(preview), Some(open_id), Some(on_open)) => {
                    let label = item.open_label.unwrap_or_else(|| item.name.clone());
                    tile = tile.child(
                        div()
                            .id(open_id)
                            .test_support()
                            .aria_label(label)
                            .size_full()
                            .cursor_pointer()
                            .on_click(move |_, window, cx| on_open(window, cx))
                            .child(preview),
                    );
                }
                (Some(preview), _, _) => tile = tile.child(preview),
                (None, _, _) => {
                    if let Some(status) = item.status {
                        tile = tile.child(status);
                    }
                }
            }
            let remove = Button::new(item.remove_id)
                .cursor_default()
                .rounded(shape::CONTROL)
                .accessibility_label(item.remove_label)
                .absolute()
                .top(px(2.))
                .right(px(2.))
                .w(px(24.))
                .h(px(24.))
                .rounded(shape::BADGE)
                .bg(black().alpha(0.65))
                .text_color(white())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    (item.on_remove)(window, cx);
                })
                .child(Icon::new(IconName::Close).small());
            rail = rail.child(tile.child(remove));
        }
        rail
    }
}
