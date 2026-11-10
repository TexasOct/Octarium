//! One resource service feeds Settings and all retained workspace editors.
use gpui_kit::{Context, Window};
use octarium_ui_syntax::SyntaxAppearance;

use super::AppView;

impl<R: Send + 'static, T: octarium_ui_terminal::runtime::TerminalRuntime> AppView<R, T> {
    fn syntax_appearance(&self, window: &Window, cx: &Context<Self>) -> SyntaxAppearance {
        let p = self.settings.read(cx).preferences();
        SyntaxAppearance {
            dark: octarium_ui_theme::effective_mode(p.appearance, window.appearance()).is_dark(),
            light_theme: p.syntax.light.clone(),
            dark_theme: p.syntax.dark.clone(),
        }
    }
    pub(super) fn configure_feature_syntax(
        &self,
        features: &mut crate::hosting::SelectedFeatures,
        root: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(resources) = self.syntax_resources.clone() else {
            return;
        };
        let appearance = self.syntax_appearance(window, cx);
        features.files.configure_syntax(
            root.to_path_buf(),
            resources,
            appearance.clone(),
            window,
            cx,
        );
        features.syntax_binding = Some((root.to_path_buf(), appearance));
    }
    pub(super) fn refresh_files_syntax(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(resources) = self.syntax_resources.clone() else {
            return;
        };
        let appearance = self.syntax_appearance(window, cx);
        octarium_ui_syntax::set_readonly_resources(
            resources.read(cx).registry(),
            appearance.light_theme.clone(),
            appearance.dark_theme.clone(),
            cx,
        );
        for features in self
            .selected
            .iter_mut()
            .chain(self.residents.values_mut().map(|r| &mut r.features))
        {
            if let Some((root, previous)) = &mut features.syntax_binding
                && previous != &appearance
            {
                features.files.configure_syntax(
                    root.clone(),
                    resources.clone(),
                    appearance.clone(),
                    window,
                    cx,
                );
                *previous = appearance.clone();
            }
        }
    }
}
