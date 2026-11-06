//! One retained readonly code leaf shared by Markdown and direct payloads.
//! Identity and exact Copy stay with retained_text; syntax foreground uses the
//! application's existing accepted registry, theme and cancelable owner cache.
use gpui_kit::{App, IntoElement, RenderOnce, SharedString, Window};
use octarium_ui_syntax::ReadonlySyntax;

#[derive(IntoElement)]
pub(crate) struct CodeText {
    id: String,
    source: SharedString,
    language: Option<String>,
    dark: bool,
}
impl CodeText {
    pub(crate) fn new(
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
pub(crate) struct Observation {
    pub(crate) id: String,
    pub(crate) source: String,
    pub(crate) language: Option<String>,
    pub(crate) colors: octarium_ui_syntax::ForegroundHighlights,
}
#[cfg(test)]
pub(crate) static OBSERVATIONS: std::sync::Mutex<Vec<Observation>> =
    std::sync::Mutex::new(Vec::new());
#[cfg(test)]
fn record(
    id: &str,
    source: &str,
    language: &Option<String>,
    colors: &octarium_ui_syntax::ForegroundHighlights,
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
