use std::{cell::OnceCell, rc::Rc};

use nsh_core::{element::set_clipboard, prelude::*};

use crate::{ansi, markdown};

/// Immutable rendering request retained with the caller's prepared payload.
/// Clones share source identity and lazy preparation, never mounted selection.
#[derive(Clone)]
pub struct TextDocument(Rc<DocumentSource>);
impl PartialEq for TextDocument {
    fn eq(&self, other: &Self) -> bool {
        self.same_document(other)
    }
}
impl Eq for TextDocument {}

struct DocumentSource {
    key: String,
    source: SharedString,
    terminal: OnceCell<Option<ansi::Projection>>,
    markdown: OnceCell<markdown::PreparedMarkdown>,
    definitions: OnceCell<markdown::DocumentUpdates>,
    context: Option<TextDocument>,
}
impl TextDocument {
    pub fn new(key: impl Into<String>, source: SharedString) -> Self {
        Self(Rc::new(DocumentSource {
            key: key.into(),
            source,
            terminal: OnceCell::new(),
            markdown: OnceCell::new(),
            definitions: OnceCell::new(),
            context: None,
        }))
    }
    /// Paint a source slice using its original message's definitions. Neither
    /// the context nor synthetic definition fragments enter exact Source Copy.
    pub fn new_fragment(
        key: impl Into<String>,
        source: SharedString,
        context: &TextDocument,
    ) -> Self {
        Self(Rc::new(DocumentSource {
            key: key.into(),
            source,
            terminal: OnceCell::new(),
            markdown: OnceCell::new(),
            definitions: OnceCell::new(),
            context: Some(context.clone()),
        }))
    }
    pub fn key(&self) -> &str {
        &self.0.key
    }
    pub fn source(&self) -> &SharedString {
        &self.0.source
    }
    /// Compares retained requests, not mounted layout or selection caches.
    pub fn same_document(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
    /// Explicit Source Copy: exact immutable bytes, including Markdown and controls.
    /// Invoke from an NSH event/owner, where platform services are installed.
    pub fn copy_source(&self) {
        set_clipboard(self.0.source.to_string());
    }
    pub(crate) fn terminal_projection(&self) -> Option<&ansi::Projection> {
        self.0
            .terminal
            .get_or_init(|| ansi::project(&self.0.source))
            .as_ref()
    }
    pub fn render_plain(&self) -> AnyElement {
        crate::retained_text::render_document(self)
    }
    /// Safe terminal display. ANSI colors take precedence over code/Markdown.
    pub fn render_terminal(&self) -> AnyElement {
        self.render_plain()
    }
    /// Native code block, with the built-in Copy code action and highlighter.
    /// An ancestor can supply NSH's CodeHighlighter to override syntax colors.
    pub fn render_code(&self, language: Option<&str>) -> AnyElement {
        use nsh_base::text_view::{Block, CodeBlock, Document, TextViewCodeAction, text_view};
        if self.terminal_projection().is_some() {
            return self.render_terminal();
        }
        text_view()
            .key(self.0.key.clone())
            .document(Some(Document::new(vec![Block::CodeBlock(CodeBlock::new(
                language.map(str::to_owned),
                self.0.source.to_string(),
            ))])))
            .selectable(true)
            .code_block_actions(vec![
                TextViewCodeAction::new("copy").with_label("Copy code"),
            ])
            .into_element()
    }
    /// Prepared rich Markdown using native NSH default typography/theme.
    /// File/anchor routing is opt-in through the host; unsafe targets are copied.
    pub fn render_markdown(&self, file_host: Option<markdown::FileOpenHost>) -> AnyElement {
        if self.terminal_projection().is_some() {
            return self.render_terminal();
        }
        self.prepared_markdown()
            .render(self.key(), file_host)
            .into_element()
    }
    pub fn prepared_markdown(&self) -> &markdown::PreparedMarkdown {
        self.0.markdown.get_or_init(|| {
            if let Some(context) = &self.0.context {
                let definitions = context
                    .0
                    .definitions
                    .get_or_init(|| markdown::DocumentUpdates::new(context.0.source.clone()));
                markdown::prepare_fragment(self.0.source.clone(), definitions)
            } else {
                markdown::prepare(self.0.source.clone())
            }
        })
    }
}

#[cfg(test)]
mod tests;
