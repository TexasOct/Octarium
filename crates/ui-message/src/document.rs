//! UI-only prepared rendering requests; semantic payload equality stays source-based.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::SharedString;
use octarium_ui_text::TextDocument;

#[derive(Clone, Default)]
pub struct DocumentSlot(
    Rc<RefCell<Option<TextDocument>>>,
    Rc<RefCell<ReadingPreferences>>,
    #[cfg(any(test, feature = "test-support"))]
    Rc<RefCell<Option<(gpui_kit::Pixels, gpui_kit::Hsla)>>>,
);

impl std::fmt::Debug for DocumentSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DocumentSlot")
    }
}

// Cache population is not a semantic source change. Content/ProseBlock compare
// their original source and classification independently of this UI-only slot.
impl PartialEq for DocumentSlot {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Clone, Default)]
pub(crate) struct ReadingPreferences {
    pub original: bool,
    pub wrap: bool,
    pub expanded: bool,
}

/// Bridge a mounted key across source revisions, while the Content-owned
/// snapshot keeps the preference alive when the virtual row is unmounted.
pub(crate) fn mounted_reading(
    id: String,
    current: Rc<RefCell<ReadingPreferences>>,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
) -> Rc<RefCell<ReadingPreferences>> {
    let initial = current.clone();
    let mount = window.use_keyed_state(id, cx, move |_, _| initial);
    let previous = mount.read(cx).clone();
    if !Rc::ptr_eq(&previous, &current) {
        *current.borrow_mut() = previous.borrow().clone();
        let adopted = current.clone();
        mount.update(cx, |owner, _| *owner = adopted);
    }
    current
}

impl DocumentSlot {
    pub(crate) fn reading(&self) -> Rc<RefCell<ReadingPreferences>> {
        self.1.clone()
    }
    pub(crate) fn render_markdown(
        &self,
        document: TextDocument,
        tokens: &crate::theme::MaterialTokens,
        mono: SharedString,
        host: Option<octarium_ui_text::markdown::FileOpenHost>,
        typography: crate::theme::TypeToken,
    ) -> gpui_kit::AnyElement {
        use gpui_kit::IntoElement as _;
        let element = document
            .render_markdown(tokens, mono, host, typography)
            .into_any_element();
        #[cfg(any(test, feature = "test-support"))]
        {
            *self.2.borrow_mut() = Some((typography.size, tokens.on_surface));
        }
        element
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn rendered_style(&self) -> Option<(gpui_kit::Pixels, gpui_kit::Hsla)> {
        *self.2.borrow()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn prepared(&self) -> Option<TextDocument> {
        self.0.borrow().clone()
    }
    pub fn document(&self, key: String, source: SharedString) -> TextDocument {
        let mut slot = self.0.borrow_mut();
        if slot.as_ref().is_none_or(|document| {
            document.key() != key
                || document.source().as_ptr() != source.as_ptr()
                || document.source().len() != source.len()
        }) {
            *slot = Some(TextDocument::new(key, source));
        }
        slot.as_ref().expect("prepared document").clone()
    }
}
