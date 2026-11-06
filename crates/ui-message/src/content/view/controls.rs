//! One reading-command lane, mounted either in the section toolbar or above a
//! standalone technical leaf. Both mounts share the payload's retained settings.
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, component::StyledExt as _, div,
    prelude::FluentBuilder as _,
};

use super::super::{Content, ContentKind};
use crate::{i18n::message::MessageId, locale::SessionLocale, theme};

#[derive(IntoElement)]
pub(crate) struct ReadingControls {
    id: String,
    content: Content,
    locale: SessionLocale,
    resized: Option<crate::stream_render::PayloadResized>,
}
impl ReadingControls {
    pub(crate) fn new(
        id: String,
        content: Content,
        locale: SessionLocale,
        resized: Option<crate::stream_render::PayloadResized>,
    ) -> Self {
        Self {
            id,
            content,
            locale,
            resized,
        }
    }
}
fn command(
    id: String,
    label: SharedString,
    selected: bool,
    tokens: theme::MaterialTokens,
) -> gpui_kit::base::Button {
    octarium_component::controls::content_button(id)
        .accessibility_label(label.clone())
        .h(crate::information::PAYLOAD_COPY_CONTROL)
        .flex_shrink_0()
        .px(theme::spacing::XS)
        .border_1()
        .border_color(tokens.focus.alpha(0.))
        .text_size(theme::typography::LABEL_SMALL.size)
        .line_height(theme::typography::LABEL_SMALL.line_height)
        .text_color(tokens.on_surface_variant)
        .when(selected, |button| {
            button.bg(tokens.hover).text_color(tokens.on_surface)
        })
        .hover(move |style| style.bg(tokens.hover))
        .active(move |style| style.bg(tokens.hover))
        .focus_visible(move |style| style.border_color(tokens.focus))
        .child(label)
}

impl RenderOnce for ReadingControls {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = crate::document::mounted_reading(
            format!("{}-reading", self.id),
            self.content.reading(),
            window,
            cx,
        );
        let reading = state.borrow();
        let original = reading.original;
        let wrap = reading.wrap;
        drop(reading);
        let technical = matches!(
            self.content.kind,
            ContentKind::Code
                | ContentKind::Json
                | ContentKind::IncompleteJson
                | ContentKind::Terminal
        );
        let tokens = theme::MaterialTokens::current(cx);
        let mut controls = div()
            .h_flex()
            .min_h(crate::information::PAYLOAD_COPY_CONTROL)
            .max_w_full()
            .flex_wrap()
            .items_center()
            .gap(theme::spacing::XS);
        if self.content.formatted.is_some() {
            let label: SharedString = self
                .locale
                .text(if original {
                    MessageId::SessionPayloadFormatted
                } else {
                    MessageId::SessionPayloadOriginal
                })
                .into();
            let owner = state.clone();
            let resized = self.resized.clone();
            controls = controls.child(
                command(format!("{}-original", self.id), label, false, tokens).on_click(
                    move |_, window, cx| {
                        let original = owner.borrow().original;
                        owner.borrow_mut().original = !original;
                        window.refresh();
                        if let Some(resized) = &resized {
                            resized(cx);
                        }
                    },
                ),
            );
        }
        if technical {
            let label: SharedString = self.locale.text(MessageId::SessionPayloadWrap).into();
            let owner = state;
            let resized = self.resized;
            controls = controls.child(
                command(format!("{}-wrap", self.id), label, wrap, tokens)
                    .aria_toggled(if wrap {
                        gpui_kit::accesskit::Toggled::True
                    } else {
                        gpui_kit::accesskit::Toggled::False
                    })
                    .on_click(move |_, window, cx| {
                        let wrap = owner.borrow().wrap;
                        owner.borrow_mut().wrap = !wrap;
                        window.refresh();
                        if let Some(resized) = &resized {
                            resized(cx);
                        }
                    }),
            );
        }
        controls
    }
}
