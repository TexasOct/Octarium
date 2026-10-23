//! One Copy-format and document-action owner for both scoped block adapters.
use super::{html_literals, references};
use crate::theme;
use gpui_kit::base::{
    MarkdownExtensions, SelectionFormat, TextSelection, TextView, input::SelectAll,
};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div,
};

#[derive(IntoElement)]
pub(super) struct MappedTextView {
    view: TextView,
    tokens: theme::MaterialTokens,
    mono: SharedString,
    typography: theme::TypeToken,
    format: SelectionFormat,
    file_host: Option<super::FileOpenHost>,
}

impl MappedTextView {
    pub(super) fn new(
        view: TextView,
        tokens: theme::MaterialTokens,
        mono: SharedString,
        typography: theme::TypeToken,
    ) -> Self {
        Self {
            view,
            tokens,
            mono,
            typography,
            format: SelectionFormat::Source,
            file_host: None,
        }
        .selection_format(SelectionFormat::Source)
    }

    pub(super) fn selection_format(mut self, format: SelectionFormat) -> Self {
        self.format = format;
        let tokens = self.tokens;
        let typography = self.typography;
        let html_mono = self.mono.clone();
        let reference_mono = self.mono.clone();
        let html_host = self.file_host.clone();
        let reference_host = self.file_host.clone();
        self.view = self
            .view
            .selection_format(format)
            .markdown_block_renderer(html_literals::NAME, move |node, _, _| {
                html_literals::render_with_file_host(
                    node,
                    &tokens,
                    html_mono.clone(),
                    format,
                    typography,
                    html_host.clone(),
                )
            })
            .markdown_block_renderer(references::NAME, move |node, _, _| {
                references::render_with_file_host(
                    node,
                    &tokens,
                    reference_mono.clone(),
                    format,
                    typography,
                    reference_host.clone(),
                )
            });
        self
    }

    pub(super) fn markdown_extensions(mut self, extensions: MarkdownExtensions) -> Self {
        self.view = self.view.markdown_extensions(extensions);
        let format = self.format;
        self.selection_format(format)
    }

    pub(super) fn file_host(mut self, host: Option<super::FileOpenHost>) -> Self {
        self.file_host = host.clone();
        self.view = self.view.on_link_click(move |target, event, window, cx| {
            super::activate_link_with_file_host(target, event, host.clone(), window, cx);
        });
        let format = self.format;
        self.selection_format(format)
    }
}

impl RenderOnce for MappedTextView {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .min_w_0()
            .w_full()
            // Keep the text root wrapping on its own inherited typography even
            // if an ancestor carries `white-space: nowrap`; Base's `InlineFlow`
            // only wraps when the resolved `white_space` is `Normal`.
            .whitespace_normal()
            // The adapter, not the Base text root, owns the body typography, so
            // the same resolved size and line height reach both the ordinary
            // `Inline`/`StyledText` path and the inline-code `InlineFlow` path.
            .text_size(self.typography.size)
            .line_height(self.typography.line_height)
            .font_family(theme::fonts::reading_family(cx))
            .capture_action(|_: &SelectAll, window, cx| TextSelection::clear(window, cx))
            .child(super::text_layout::TextRootProbe::new(
                self.view.into_any_element(),
            ))
    }
}
