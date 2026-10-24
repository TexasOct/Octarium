use super::*;

#[test]
fn preference_resolves_against_system_without_mutating_it() {
    assert_eq!(
        effective_mode(AppearancePreference::System, WindowAppearance::Light),
        ThemeMode::Light
    );
    assert_eq!(
        effective_mode(AppearancePreference::System, WindowAppearance::VibrantDark),
        ThemeMode::Dark
    );
    assert_eq!(
        effective_mode(AppearancePreference::Light, WindowAppearance::Dark),
        ThemeMode::Light
    );
    assert_eq!(
        effective_mode(AppearancePreference::Dark, WindowAppearance::Light),
        ThemeMode::Dark
    );
}
