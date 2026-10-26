//! The common AST-code leaf for all Markdown consumers, including quote/list
//! descendants and failed prepared diagrams. Identity and Copy stay with the
//! existing retained text; only syntax foreground is supplied here.
use gpui_kit::{App, IntoElement, RenderOnce, SharedString, Window};
use minipi_ui_syntax::ReadonlySyntax;

#[derive(IntoElement)]
pub(super) struct CodeText {
    id: String,
    source: SharedString,
    language: Option<String>,
    dark: bool,
}
impl CodeText {
    pub(super) fn new(
        id: String,
        source: SharedString,
        language: Option<String>,
        dark: bool,
    ) -> Self {
        Self {
            id,
            source,
            language,
            dark,
        }
    }
}
impl RenderOnce for CodeText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let syntax = window.use_keyed_state(format!("{}-syntax", self.id), cx, |_, _| {
            ReadonlySyntax::default()
        });
        let colors = syntax.update(cx, |syntax, cx| {
            syntax.highlight(self.source.clone(), self.language.as_deref(), self.dark, cx)
        });
        #[cfg(test)]
        record(&self.id, &self.source, &self.language, &colors);
        crate::retained_text::render(self.id, self.source).with_highlights(colors)
    }
}

#[cfg(test)]
#[derive(Clone, Debug)]
struct Observation {
    id: String,
    source: String,
    language: Option<String>,
    colors: minipi_ui_syntax::ForegroundHighlights,
}
#[cfg(test)]
static OBSERVATIONS: std::sync::Mutex<Vec<Observation>> = std::sync::Mutex::new(Vec::new());
#[cfg(test)]
fn record(
    id: &str,
    source: &str,
    language: &Option<String>,
    colors: &minipi_ui_syntax::ForegroundHighlights,
) {
    let mut observations = OBSERVATIONS.lock().unwrap();
    if observations.len() > 512 {
        observations.clear();
    }
    observations.push(Observation {
        id: id.into(),
        source: source.into(),
        language: language.clone(),
        colors: colors.clone(),
    });
}
#[cfg(test)]
mod tests;
