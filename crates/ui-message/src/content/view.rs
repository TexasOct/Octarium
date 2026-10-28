//! Retained per-payload reading controls. Source identity/Copy stay with Content;
//! a formatted JSON document and wrapping are reversible presentation state.
mod controls;
#[cfg(test)]
mod tests;
pub(crate) use controls::ReadingControls;
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    component::StyledExt as _, div, prelude::FluentBuilder as _,
};

use super::{Content, ContentKind};
use crate::locale::SessionLocale;

#[derive(IntoElement)]
pub(crate) struct PayloadView {
    id: String,
    content: Content,
    mono: SharedString,
    dark: bool,
    locale: SessionLocale,
    resized: Option<crate::stream_render::PayloadResized>,
    external_toolbar: bool,
}
impl PayloadView {
    pub(super) fn new(
        id: String,
        content: Content,
        mono: SharedString,
        dark: bool,
        locale: SessionLocale,
        resized: Option<crate::stream_render::PayloadResized>,
    ) -> Self {
        Self {
            id,
            content,
            mono,
            dark,
            locale,
            resized,
            external_toolbar: false,
        }
    }
    pub(crate) fn with_external_toolbar(mut self) -> Self {
        self.external_toolbar = true;
        self
    }
}
impl RenderOnce for PayloadView {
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
        // Simultaneous mounts must never share a mutable horizontal handle.
        let scroll_state =
            window.use_keyed_state(format!("{}-horizontal-state", self.id), cx, |_, _| {
                gpui_kit::ScrollHandle::default()
            });
        let scroll = scroll_state.read(cx).clone();
        let technical = matches!(
            self.content.kind,
            ContentKind::Code
                | ContentKind::Json
                | ContentKind::IncompleteJson
                | ContentKind::Terminal
        );
        let formatted = self.content.formatted.as_ref();
        let source = if !original {
            formatted.unwrap_or(&self.content.text)
        } else {
            &self.content.text
        };
        let displayed_source = source.clone();
        let original_source = self.content.text.clone();
        let document = self
            .content
            .document
            .document(format!("{}-text", self.id), source.clone());
        let text = if let Some(language) = self.content.language.as_deref() {
            document
                .render_code(Some(language), self.dark)
                .into_any_element()
        } else {
            document.render_plain().into_any_element()
        };
        let mut body = div().v_flex().w_full().min_w_0().capture_action(
            move |_: &gpui_kit::base::input::Copy, window, cx| {
                let selected = gpui_kit::base::TextSelection::selected_text(window, cx);
                // A complete selection is the full original payload, even when
                // whitespace is formatted for reading. Partial selections remain
                // the visible selected fragment, never a fabricated range.
                if !selected.is_empty() && selected == displayed_source.as_ref() {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                        original_source.to_string(),
                    ));
                    cx.stop_propagation();
                }
            },
        );
        if !self.external_toolbar && (formatted.is_some() || technical) {
            body = body.child(div().h_flex().justify_end().child(ReadingControls::new(
                self.id.clone(),
                self.content.clone(),
                self.locale,
                self.resized,
            )));
        }
        // The outer tool owns vertical scrolling. This surface owns only the
        // technical horizontal axis; wrapping changes no source/clipboard data.
        body.child(
            div()
                .id(format!("{}-horizontal", self.id))
                .test_support()
                .aria_label(source.clone())
                .w_full()
                .min_w_0()
                .flex()
                .items_start()
                .overflow_x_scroll()
                .track_scroll(&scroll)
                .child(
                    div()
                        .id(format!("{}-text-area", self.id))
                        .test_support()
                        .min_w_0()
                        .when(technical && !wrap, |body| body.w_auto().flex_shrink_0())
                        .when(!technical || wrap, |body| body.w_full())
                        .when(technical, |body| body.font_family(self.mono))
                        .when(technical && !wrap, |body| body.whitespace_nowrap())
                        .when(!technical || wrap, |body| body.whitespace_normal())
                        .child(
                            div()
                                .id("session-detail-expanded-content")
                                .test_support()
                                .aria_label(self.content.text.clone())
                                .child(text),
                        ),
                ),
        )
    }
}
