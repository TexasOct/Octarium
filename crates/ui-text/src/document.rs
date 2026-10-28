use std::rc::Rc;

use gpui_kit::{IntoElement, SharedString};

use crate::{markdown, retained_text, theme};

/// Immutable rendering request retained with the caller's prepared payload.
/// Layout and selection remain owned by the mounted renderer.
#[derive(Clone)]
pub struct TextDocument(Rc<DocumentSource>);
struct DocumentSource {
    key: String,
    source: SharedString,
}
impl TextDocument {
    pub fn new(key: impl Into<String>, source: SharedString) -> Self {
        Self(Rc::new(DocumentSource {
            key: key.into(),
            source,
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
    pub fn render_plain(&self) -> impl IntoElement {
        retained_text::render(self.0.key.clone(), self.0.source.clone())
    }
    /// Readonly syntax enhancement over the exact source, without parsing a
    /// Markdown envelope. Unknown/pending/failed syntax stays readable; source
    /// selection and Copy remain owned by the same retained text participant.
    pub fn render_code(&self, language: Option<&str>, dark: bool) -> impl IntoElement {
        crate::readonly_code::CodeText::new(
            self.0.key.clone(),
            self.0.source.clone(),
            language.map(str::to_owned),
            dark,
        )
    }
    pub fn render_markdown(
        &self,
        tokens: &theme::MaterialTokens,
        mono: SharedString,
        file_host: Option<markdown::FileOpenHost>,
        typography: theme::TypeToken,
    ) -> impl IntoElement {
        markdown::render_tool_shared(
            self.0.key.clone(),
            self.0.source.clone(),
            tokens,
            mono,
            file_host,
            typography,
        )
    }
}

#[cfg(test)]
mod tests;
