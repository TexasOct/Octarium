//! Read-only projections of the retained input's local text, never a draft owner.
use nsh_base::{
    TextViewLinks, text_view,
    text_view::{Block, CodeBlock, Document},
};
use nsh_core::prelude::*;
use octarium_ui_text::{TextDocument, ansi, markdown, native};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PreviewKind {
    Plain,
    Markdown,
    Code,
}

/// `language` is the accepted grammars' detection for this document; the Code
/// preview labels its block with it so NSH highlights that language.
pub(super) fn preview(
    local: Signal<String>,
    kind: Signal<PreviewKind>,
    language: Memo<Option<String>>,
) -> impl IntoElement {
    let request = computed(move || TextDocument::new("file-preview", local.get().into()));
    when(
        move || kind.get() == PreviewKind::Markdown,
        move || {
            text_view()
                .document(move || {
                    Some(request.with(|request| request.prepared_markdown().document().clone()))
                })
                .selectable(true)
                .styles(markdown::reading_styles)
                // A preview is not a file/URL authorization host. Report without
                // an activation callback: no URL, path or anchor is dispatched.
                .links(TextViewLinks::Report)
        },
    )
    .otherwise(move || {
        when(
            move || {
                kind.get() == PreviewKind::Code
                    && request.with(|request| ansi::project(request.source()).is_none())
            },
            move || {
                text_view()
                    .document(move || {
                        Some(request.with(|request| {
                            Document::new(vec![Block::CodeBlock(CodeBlock::new(
                                language.get(),
                                request.source().to_string(),
                            ))])
                        }))
                    })
                    .selectable(true)
                    .links(TextViewLinks::Report)
                // No code actions: the built-in copy action shows a success
                // check after a void clipboard submission, not a write receipt.
            },
        )
        .otherwise(move || {
            native::reading(
                "file-preview-literal",
                move || request.get(),
                || native::ReadingKind::Plain,
                None,
            )
        })
    })
}
