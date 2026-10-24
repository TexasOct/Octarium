//! Syntax page leaves: theme fields, the retained preview and the resource inventory.
//!
//! The page follows the design's `.settings-section`: a heading and hint, two
//! theme selects, the sample preview, the follow-the-appearance hint and the
//! flat "languages & themes" resource block. Only the heading of that block
//! carries an id the tests own (`syntax-settings-panel`); the copy around it
//! describes the real accepted inventory instead of design-only placeholders.
use super::SettingsView;
use crate::SettingsIntent;
use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::assets::IconName;
use gpui_kit::base::input::EditorState;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::input::Editor;
use gpui_kit::component::{FocusableExt as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Styled as _, TestSupportExt as _, Window, div, px,
};
use minipi_component::selector::{Choice, select};
use minipi_i18n::message::MessageId;
use minipi_ui_syntax::{EditorSyntax, SyntaxAppearance};
use minipi_ui_theme::{self as theme, MaterialTokens};
use std::rc::Rc;

/// The retained preview's file identity and caption name.
const PREVIEW_FILE: &str = "hello.rs";
/// The sample the design fixes: five highlighted lines at 13 px / 26 px.
const SAMPLE_CODE: &str = "// A small beginning\nfn main() {\n    let message = \"Hello, MiniPi\";\n    println!(\"{}\", message);\n}\n";
/// A 40 px caption above five 26 px code lines.
const SAMPLE_HEIGHT: Pixels = px(210.);
/// Below this width the two theme fields stack, as the design's 760 px breakpoint does.
const FIELDS_BREAKPOINT: Pixels = px(760.);

pub(super) fn page(
    view: &mut SettingsView,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> impl IntoElement + use<> {
    let tokens = MaterialTokens::current(cx);
    let mut page = div()
        .id("settings-syntax-page")
        .test_support()
        .w_full()
        .v_flex()
        .text_color(tokens.on_surface);
    let Some(resources) = view.resources.clone() else {
        return page.child(hint(view.i18n.tr(MessageId::SyntaxLoading, &[]), tokens));
    };
    // Every visible string comes from the active locale; the page never holds
    // translated text of its own.
    let heading = view.i18n.tr(MessageId::SettingsCodeHighlighting, &[]);
    let introduction = view.i18n.tr(MessageId::SettingsSyntaxHint, &[]);
    let follow = view.i18n.tr(MessageId::SettingsSyntaxFollow, &[]);
    let resources_heading = view.i18n.tr(MessageId::SettingsSyntaxResources, &[]);
    let bundled = view.i18n.tr(MessageId::SettingsSyntaxBundled, &[]);
    let resources_hint = view.i18n.tr(MessageId::SettingsSyntaxResourcesHint, &[]);
    let import = view.i18n.tr(MessageId::SettingsSyntaxImport, &[]);
    let reload = view.i18n.tr(MessageId::SettingsSyntaxReload, &[]);
    let defaults = view.i18n.tr(MessageId::SyntaxDefault, &[]);
    let labels = [
        view.i18n.tr(MessageId::SyntaxLightTheme, &[]),
        view.i18n.tr(MessageId::SyntaxDarkTheme, &[]),
    ];
    let mode_labels = [
        view.i18n.tr(MessageId::AppearanceLight, &[]),
        view.i18n.tr(MessageId::AppearanceDark, &[]),
    ];
    let loading = view.i18n.tr(MessageId::SyntaxLoading, &[]);
    let languages_label = view.i18n.tr(MessageId::SyntaxLanguages, &[]);
    let accepted = view.i18n.tr(MessageId::SyntaxAccepted, &[]);
    let missing_theme = view.i18n.tr(MessageId::SyntaxMissingTheme, &[]);
    let preview_label = view.i18n.tr(MessageId::SettingsSyntaxPreview, &[]);
    let narrow = window.viewport_size().width < FIELDS_BREAKPOINT;
    let mono = theme::fonts::family(theme::fonts::FontTarget::File, cx);
    let registry = resources.read(cx).registry();
    let status = resources.read(cx).status();
    let resource_loading = resources.read(cx).loading();
    let directory = resources.read(cx).directory().display().to_string();
    let selected = view.preferences().syntax.clone();
    // The inventory counts are painted copy, so they are resolved before the
    // registry moves into the retained preview binding.
    let resource_status = if resource_loading {
        loading
    } else {
        format!(
            "{accepted}: {} / {}",
            status.syntax_revision, status.theme_revision
        )
    };
    let languages = format!("{languages_label}: {}", registry.languages().len());

    page = page.child(
        div()
            .id("settings-syntax-heading")
            .test_support()
            .v_flex()
            .gap(theme::spacing::XS)
            .pb(px(20.))
            .child(
                div()
                    .id("settings-syntax-title")
                    .test_support()
                    .role(gpui_kit::Role::Heading)
                    .aria_label(heading.clone())
                    .text_size(theme::typography::TITLE_MEDIUM.size)
                    .line_height(theme::typography::TITLE_MEDIUM.line_height)
                    .font_semibold()
                    .child(heading),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .text_color(tokens.on_surface_variant)
                    .child(introduction),
            ),
    );

    let mut fields = div()
        .id("syntax-theme-fields")
        .test_support()
        .w_full()
        .min_w_0()
        .pb(theme::spacing::LG)
        .when(narrow, |fields| fields.v_flex().gap(theme::spacing::MD))
        .when(!narrow, |fields| {
            fields.h_flex().items_start().gap(theme::spacing::LG)
        });
    for (dark, label) in [(false, &labels[0]), (true, &labels[1])] {
        let selected_id = if dark {
            selected.dark.clone()
        } else {
            selected.light.clone()
        };
        let mut entries = vec![Choice::new("default", None, defaults.clone())];
        for theme in registry.themes() {
            entries.push(Choice::new(
                theme.id.clone(),
                Some(theme.id.clone()),
                theme.name.clone(),
            ));
        }
        // A stored theme that no longer resolves stays visible here, and the
        // note next to its field says which value is missing.
        let unavailable = selected_id
            .as_ref()
            .filter(|id| !registry.themes().iter().any(|theme| &theme.id == *id))
            .cloned();
        if let Some(id) = &unavailable {
            entries.push(Choice::new(
                format!("missing-{dark}"),
                Some(id.clone()),
                id.clone(),
            ));
        }
        let selected_label = entries
            .iter()
            .find(|entry| entry.value == selected_id)
            .map(|entry| entry.label.to_string())
            .unwrap_or_default();
        let weak = cx.weak_entity();
        let selector = view.syntax_selectors[usize::from(dark)].sync(
            entries,
            Some(selected_id),
            true,
            Rc::new(move |id, window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.select(SettingsIntent::SyntaxTheme { dark, id }, window, cx)
                });
            }),
            window,
            cx,
        );
        fields = fields.child(
            div()
                .id(format!("syntax-field-{}", usize::from(dark)))
                .test_support()
                .flex_1()
                .min_w_0()
                .v_flex()
                .gap(theme::spacing::SM)
                .child(
                    div()
                        .id(format!("syntax-label-{}", usize::from(dark)))
                        .test_support()
                        .text_size(px(13.))
                        .line_height(theme::typography::LABEL_MEDIUM.line_height)
                        .font_medium()
                        .aria_label(label.clone())
                        .child(label.clone()),
                )
                .child(
                    select(format!("syntax-{dark}"), &selector, selected_label, cx)
                        .focus_ring(false)
                        .bg(tokens.surface_container),
                )
                .when_some(unavailable, |field, id| {
                    field.child(
                        div()
                            .id(format!("syntax-missing-theme-{}", usize::from(dark)))
                            .test_support()
                            .text_size(theme::typography::BODY_SMALL.size)
                            .line_height(px(20.))
                            .text_color(tokens.error)
                            .child(format!("{missing_theme}: {id}")),
                    )
                }),
        );
    }

    // The caption names the palette the retained editor actually paints with:
    // the resolved display mode and the theme the registry resolved for it.
    let dark =
        minipi_ui_theme::effective_mode(view.state.preferences().appearance, window.appearance())
            .is_dark();
    let effective = if dark {
        selected.dark.clone()
    } else {
        selected.light.clone()
    };
    let theme_name = effective
        .as_ref()
        .and_then(|id| {
            registry
                .themes()
                .iter()
                .find(|theme| &theme.id == id)
                .map(|theme| theme.name.clone())
        })
        .unwrap_or_else(|| {
            registry
                .snapshot()
                .theme(dark, None)
                .0
                .name
                .clone()
                .unwrap_or_else(|| defaults.clone())
        });
    let caption = format!("{} · {theme_name}", mode_labels[usize::from(dark)]);
    let appearance = SyntaxAppearance {
        dark,
        light_theme: selected.light.clone(),
        dark_theme: selected.dark.clone(),
    };
    let background = registry
        .theme_background(
            appearance.dark,
            if appearance.dark {
                appearance.dark_theme.as_deref()
            } else {
                appearance.light_theme.as_deref()
            },
        )
        .map(|color| gpui_kit::rgba(u32::from_be_bytes([color.r, color.g, color.b, color.a])));
    if view.preview.is_none() {
        let binding = EditorSyntax::new(
            registry.clone(),
            PREVIEW_FILE.into(),
            "source.rust".into(),
            appearance.clone(),
        );
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx).default_value(SAMPLE_CODE);
            editor.set_highlighter("source.rust", cx);
            editor.set_highlighter_factory(binding.factory(), cx);
            editor
        });
        view.preview = Some((editor, binding));
    }
    let key = (
        appearance.clone(),
        status.syntax_revision,
        status.theme_revision,
    );
    let mut preview = div()
        .id("settings-syntax-preview")
        .test_support()
        .w_full()
        .h(SAMPLE_HEIGHT)
        .flex_none()
        .v_flex()
        .overflow_hidden()
        .rounded(theme::shape::ROW)
        .border_1()
        .border_color(tokens.outline)
        .child(
            div()
                .id("settings-syntax-preview-caption")
                .test_support()
                .h_flex()
                .items_center()
                .justify_between()
                .gap(theme::spacing::MD)
                .px(theme::spacing::LG)
                .py(theme::spacing::MD)
                .bg(tokens.surface_container_low)
                .whitespace_nowrap()
                .text_size(px(12.))
                .line_height(theme::typography::LABEL_SMALL.line_height)
                .text_color(tokens.on_surface_variant)
                .child(
                    div()
                        .id("settings-syntax-preview-file")
                        .test_support()
                        .h_flex()
                        .items_center()
                        .gap(px(6.))
                        .child(Icon::new(IconName::File).size(px(13.)))
                        .child(PREVIEW_FILE),
                )
                .child(
                    div()
                        .id("settings-syntax-preview-theme")
                        .test_support()
                        .min_w_0()
                        .text_ellipsis()
                        .aria_label(caption.clone())
                        .child(caption),
                ),
        );
    if let Some((editor, binding)) = &view.preview {
        if view.preview_key.as_ref() != Some(&key) {
            editor.update(cx, |editor, cx| {
                binding.refresh(appearance, editor, window, cx)
            });
            view.preview_key = Some(key);
        }
        preview = preview.child(
            div()
                .id("settings-syntax-preview-code")
                .test_support()
                .flex_1()
                .min_h_0()
                .w_full()
                .p(theme::spacing::MD)
                .when_some(background, |body, background| body.bg(background))
                .child(
                    Editor::new(editor)
                        .font_family(theme::fonts::family(theme::fonts::FontTarget::File, cx))
                        .readonly(true)
                        .appearance(false)
                        .when_some(background, |editor, background| editor.bg(background))
                        .bordered(false)
                        .rounded(theme::shape::ROW)
                        .text_size(px(13.))
                        .line_height(px(26.))
                        .size_full()
                        .aria_label(preview_label),
                ),
        );
    }

    let mut section = div()
        .id("syntax-settings-panel")
        .test_support()
        .w_full()
        .min_w_0()
        .v_flex()
        .pt(theme::spacing::XL)
        .child(
            div()
                .h_flex()
                .items_center()
                .gap(theme::spacing::SM)
                .child(
                    div()
                        .id("syntax-resources-heading")
                        .test_support()
                        .role(gpui_kit::Role::Heading)
                        .aria_label(resources_heading.clone())
                        .text_size(px(13.))
                        .line_height(theme::typography::LABEL_SMALL.line_height)
                        .font_medium()
                        .child(resources_heading),
                )
                .child(
                    div()
                        .id("syntax-resources-badge")
                        .test_support()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(theme::shape::BADGE)
                        .bg(tokens.surface_container_low)
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(tokens.on_surface_variant)
                        .child(bundled),
                ),
        )
        .child(hint(resources_hint, tokens).pt(theme::spacing::SM))
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap(theme::spacing::SM)
                .pt(theme::spacing::MD)
                .child(
                    outline(
                        Button::new("syntax-import")
                            .accessibility_label(import.clone())
                            .child(action_label(IconName::Import, import)),
                        tokens,
                        cx,
                    )
                    .on_click({
                        let owner = cx.weak_entity();
                        let import = resources.clone();
                        move |_, window, cx| {
                            let selection = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
                                files: true,
                                directories: false,
                                multiple: true,
                                prompt: None,
                            });
                            let import = import.clone();
                            let owner = owner.clone();
                            window
                                .spawn(cx, async move |cx| {
                                    if let Ok(Ok(Some(paths))) = selection.await {
                                        let _ = owner.update_in(cx, |view, window, cx| {
                                            if view.state.is_closing() {
                                                return;
                                            }
                                            import.update(cx, |resources, cx| {
                                                for path in paths {
                                                    resources.import(path, window, cx);
                                                }
                                            });
                                        });
                                    }
                                })
                                .detach();
                        }
                    }),
                )
                .child(
                    outline(
                        Button::new("syntax-reload")
                            .accessibility_label(reload.clone())
                            .child(action_label(IconName::RefreshCw, reload)),
                        tokens,
                        cx,
                    )
                    .on_click({
                        let reload_resources = resources.clone();
                        move |_, window, cx| {
                            reload_resources
                                .update(cx, |resources, cx| resources.reload(window, cx));
                        }
                    }),
                ),
        )
        .child(
            div()
                .id("syntax-resource-formats")
                .test_support()
                .pt(theme::spacing::SM)
                .font_family(mono.clone())
                .text_size(px(11.))
                .line_height(px(20.))
                .text_color(tokens.on_surface_variant)
                // Grammar and theme extensions are technical literals, so they
                // read the same in every locale.
                .child(".sublime-syntax · .tmTheme"),
        )
        .child(
            div()
                .id("syntax-resource-directory")
                .test_support()
                .w_full()
                .min_w_0()
                .pt(theme::spacing::SM)
                .font_family(mono)
                .text_size(px(11.))
                .line_height(px(20.))
                .text_color(tokens.on_surface_variant)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .aria_label(directory.clone())
                .child(directory),
        )
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .pt(theme::spacing::SM)
                .text_size(theme::typography::BODY_SMALL.size)
                .line_height(px(20.))
                .text_color(tokens.on_surface_variant)
                .child(
                    div()
                        .id("syntax-resource-status")
                        .test_support()
                        .aria_label(resource_status.clone())
                        .child(resource_status),
                )
                .child(
                    div()
                        .px(theme::spacing::XS)
                        .text_color(tokens.outline)
                        .child("·"),
                )
                .child(
                    div()
                        .id("syntax-resource-languages")
                        .test_support()
                        .aria_label(languages.clone())
                        .child(languages),
                ),
        );
    if !status.diagnostics.is_empty() {
        section = section.child(
            div()
                .id("syntax-resource-diagnostics")
                .test_support()
                .pt(theme::spacing::SM)
                .text_size(theme::typography::BODY_SMALL.size)
                .line_height(px(20.))
                .text_color(tokens.error)
                .child(
                    status
                        .diagnostics
                        .iter()
                        .map(|diagnostic| {
                            format!(
                                "{}: {}",
                                diagnostic
                                    .path
                                    .as_ref()
                                    .map(|path| path.display().to_string())
                                    .unwrap_or_default(),
                                diagnostic.message
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
        );
    }

    page.child(fields)
        .child(preview)
        .child(hint(follow, tokens).pt(theme::spacing::SM))
        .child(section)
}

/// Design hint type: 12 px muted copy on a 20 px line.
fn hint(text: String, tokens: MaterialTokens) -> Div {
    div()
        .text_size(theme::typography::BODY_SMALL.size)
        .line_height(px(20.))
        .text_color(tokens.on_surface_variant)
        .child(text)
}

/// Design `.settings-outline`: a bordered 34 px action on the page surface.
fn outline(button: Button, tokens: MaterialTokens, cx: &gpui_kit::App) -> Button {
    button
        .custom(
            ButtonCustomVariant::new(cx)
                .color(tokens.surface_container)
                .foreground(tokens.on_surface)
                .hover(tokens.hover)
                .active(tokens.primary_container),
        )
        .h(px(34.))
        .px(px(12.))
        .rounded(theme::shape::ROW)
        .border_1()
        .border_color(tokens.outline)
}

/// A 16 px icon followed by a 12 px label, the design's action button content.
fn action_label(icon: IconName, label: String) -> Div {
    div()
        .h_flex()
        .items_center()
        .gap(theme::spacing::SM)
        .child(Icon::new(icon).size(px(16.)))
        .child(
            div()
                .whitespace_nowrap()
                .text_size(px(12.))
                .line_height(px(16.))
                .child(label),
        )
}
