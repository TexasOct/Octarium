//! Immutable Files-only diagram capability; conversational Markdown never receives it.
use std::{collections::HashMap, sync::Arc};

use gpui_kit::{Image, ParentElement, Styled, StyledImage};
#[derive(Clone)]
pub enum DiagramResult {
    Ready {
        image: Arc<Image>,
        width: f32,
        height: f32,
    },
    Failed(String),
}
#[derive(Clone, Default)]
pub struct PreparedPreview(HashMap<String, DiagramResult>);
impl PreparedPreview {
    pub fn new(results: HashMap<String, DiagramResult>) -> Self {
        Self(results)
    }
    pub fn get(&self, source: &str) -> Option<&DiagramResult> {
        self.0.get(source)
    }
    pub fn render(&self, source: &str) -> gpui_kit::Div {
        self.render_with_appearance(source, false)
    }
    pub(super) fn render_with_appearance(&self, source: &str, dark: bool) -> gpui_kit::Div {
        match self.get(source) {
            Some(DiagramResult::Ready {
                image,
                width,
                height,
            }) => gpui_kit::div().max_w_full().child(
                gpui_kit::img(image.clone())
                    .w(gpui_kit::px(*width))
                    .h(gpui_kit::px(*height))
                    .max_w_full()
                    .object_fit(gpui_kit::ObjectFit::Contain),
            ),
            Some(DiagramResult::Failed(error)) => {
                gpui_kit::div()
                    .child(error.clone())
                    .child(super::code::CodeText::new(
                        "mermaid-source".into(),
                        gpui_kit::SharedString::from(source.to_owned()),
                        Some("mermaid".into()),
                        dark,
                    ))
            }
            None => gpui_kit::div().child(gpui_kit::component::spinner::Spinner::new()),
        }
    }
}
