//! Retained Navigator behavior suites, one child per projection contract.

mod hydration;
mod interaction;
mod labels;

#[gpui_kit::test]
fn workspace_selection_uses_accent_roles_in_light_dark_and_custom_accents(
    cx: &mut gpui_kit::TestAppContext,
) {
    use crate::theme::{self, AppearancePreference, MaterialTokens, ThemePreset};
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::register_themes(cx);
    });
    use gpui_kit::AppContext as _;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let nav = cx.new(|_| super::Navigator::new(Vec::new(), None));
        gpui_kit::component::Root::new(nav, window, cx)
    });
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        for preset in [ThemePreset::Teal, ThemePreset::Blue] {
            cx.update(|window, cx| {
                theme::apply_theme(preset, appearance, window, cx);
                let tokens = MaterialTokens::current(cx);
                assert_eq!(
                    super::workspace_selection_colors(&tokens, true),
                    (tokens.primary_container, tokens.on_primary_container)
                );
                assert_eq!(
                    super::workspace_selection_colors(&tokens, false),
                    (tokens.surface_container_low, tokens.on_surface_variant)
                );
            });
        }
    }
}
