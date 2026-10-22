use crate::{markdown, retained_text, theme};
use gpui_kit::{IntoElement, SharedString};
use std::rc::Rc;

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
mod tests {
    use super::*;
    #[test]
    fn retained_request_clones_share_identity_but_new_requests_do_not() {
        let source: SharedString = "source with trailing  \n".into();
        let request = TextDocument::new("payload-1-0", source.clone());
        let retained = request.clone();
        assert!(request.same_document(&retained));
        assert_eq!(retained.key(), "payload-1-0");
        assert_eq!(retained.source(), &source);
        assert!(!request.same_document(&TextDocument::new("payload-1-0", source)));
    }
}
