//! App-owned font preferences shared by retained UI surfaces.
use gpui_kit::component::Theme;
use gpui_kit::{App, Global, SharedString};
pub use minipi_domain::settings::fonts::{FontPreferences, FontTarget};

struct Fonts {
    preferences: FontPreferences,
    system_ui: SharedString,
    system_mono: SharedString,
}
impl Global for Fonts {}

pub(super) fn init(cx: &mut App) {
    if !cx.has_global::<Fonts>() {
        let theme = Theme::global(cx);
        cx.set_global(Fonts {
            preferences: FontPreferences::default(),
            system_ui: theme.font_family.clone(),
            system_mono: theme.mono_font_family.clone(),
        });
    }
}

pub fn apply(preferences: FontPreferences, cx: &mut App) {
    init(cx);
    cx.global_mut::<Fonts>().preferences = preferences;
    reapply(cx);
    cx.refresh_windows();
}

pub(super) fn reapply(cx: &mut App) {
    init(cx);
    let ui = family(FontTarget::Ui, cx);
    Theme::global_mut(cx).font_family = ui;
}

fn override_family(target: FontTarget, cx: &App) -> Option<SharedString> {
    cx.try_global::<Fonts>()?
        .preferences
        .resolve(target)
        .map(|name| name.to_owned().into())
}

pub fn family(target: FontTarget, cx: &App) -> SharedString {
    override_family(target, cx).unwrap_or_else(|| {
        if let Some(fonts) = cx.try_global::<Fonts>() {
            match target {
                FontTarget::Unified | FontTarget::Ui => fonts.system_ui.clone(),
                FontTarget::Terminal | FontTarget::File => fonts.system_mono.clone(),
            }
        } else {
            let theme = Theme::global(cx);
            match target {
                FontTarget::Unified | FontTarget::Ui => theme.font_family.clone(),
                FontTarget::Terminal | FontTarget::File => theme.mono_font_family.clone(),
            }
        }
    })
}

/// Editable and Markdown text must use the same family for wrapping and paint.
/// On macOS the pinned Kit's per-character wrapper undermeasures CoreText's
/// contextual `.SystemUIFont` runs. Keep the existing Markdown compatibility
/// family for this virtual default; explicit installed font choices are retained.
pub fn reading_family(cx: &App) -> SharedString {
    let family = family(FontTarget::Ui, cx);
    if cfg!(target_os = "macos") && family.as_ref() == ".SystemUIFont" {
        super::typography::MARKDOWN_FONT_FAMILY.into()
    } else {
        family
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    fn live_fonts_keep_area_overrides_and_restore_captured_defaults(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let system_ui = family(FontTarget::Ui, cx);
            let system_mono = family(FontTarget::File, cx);
            apply(
                FontPreferences {
                    unified: Some("Shared".into()),
                    ui: Some("UI".into()),
                    file: Some("File".into()),
                    terminal: None,
                },
                cx,
            );
            assert_eq!(Theme::global(cx).font_family.as_ref(), "UI");
            assert_eq!(reading_family(cx).as_ref(), "UI");
            assert_eq!(family(FontTarget::File, cx).as_ref(), "File");
            assert_eq!(family(FontTarget::Terminal, cx).as_ref(), "Shared");
            Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
            reapply(cx);
            assert_eq!(Theme::global(cx).font_family.as_ref(), "UI");
            apply(FontPreferences::default(), cx);
            assert_eq!(Theme::global(cx).font_family, system_ui);
            assert_eq!(family(FontTarget::Terminal, cx), system_mono);
            assert_eq!(family(FontTarget::File, cx), system_mono);
        });
    }
}
