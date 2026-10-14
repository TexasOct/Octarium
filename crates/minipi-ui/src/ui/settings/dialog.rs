//! One stock Root dialog. The builder reads current AppView state on every paint.
use crate::domain::settings::locale::LocalePreference;
use crate::i18n::message::MessageId;
use crate::theme::{self, MaterialTokens, ThemePreset};
use crate::ui::app::AppView;
use crate::ui::syntax::{EditorSyntax, SyntaxAppearance};
use gpui_kit::base::input::EditorState;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::input::Editor;
use gpui_kit::component::{IconName, Selectable as _, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, WeakEntity, Window, div, px,
};

gpui_kit::actions!(settings, [OpenSettings]);

#[cfg(test)]
mod rework_tests;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum SettingsPage {
    #[default]
    Appearance,
    Syntax,
    Language,
}

#[derive(Default)]
pub(in crate::ui) struct SettingsDialogState {
    pub open: bool,
    pub page: SettingsPage,
    pub(in crate::ui) shell_focus: Option<gpui_kit::FocusHandle>,
    preview: Option<SyntaxPreview>,
    pub(super) selectors: [std::rc::Rc<std::cell::RefCell<SelectorState>>; 2],
}

pub(super) type SelectorState = crate::ui::components::selector::Selector<Option<String>>;

struct SyntaxPreview {
    editor: Entity<EditorState>,
    binding: EditorSyntax,
    appearance: SyntaxAppearance,
    revisions: (u64, u64),
}

impl Drop for SyntaxPreview {
    fn drop(&mut self) {
        self.binding.close();
    }
}

pub(in crate::ui) fn init(cx: &mut gpui_kit::App) {
    #[cfg(target_os = "macos")]
    let shortcut = "cmd-,";
    #[cfg(not(target_os = "macos"))]
    let shortcut = "ctrl-,";
    cx.bind_keys([gpui_kit::KeyBinding::new(shortcut, OpenSettings, None)]);
}

impl AppView {
    pub(in crate::ui) fn render_settings_control(&mut self, cx: &mut Context<Self>) -> Button {
        let label = self.locale.text(MessageId::SettingsTitle);
        crate::ui::components::controls::icon_action("settings", IconName::Settings, label)
            .on_click(cx.listener(|view, _, window, cx| view.open_settings(window, cx)))
    }

    pub(in crate::ui) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_closing() || self.settings_dialog.open || window.has_active_dialog(cx) {
            return;
        }
        self.settings_dialog.open = true;
        self.settings_dialog.page = SettingsPage::Appearance;
        let weak = cx.weak_entity();
        window.open_dialog(cx, move |dialog, window, cx| {
            weak.update(cx, |view, cx| view.settings_surface(dialog, window, cx))
                .unwrap_or_else(|_| Dialog::new(cx))
        });
        cx.notify();
    }

    fn settings_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let tokens = MaterialTokens::current(cx);
        let page = self.settings_dialog.page;
        let narrow = window.viewport_size().width < px(600.);
        let mut nav = div()
            .id("settings-categories")
            .test_support()
            .role(gpui_kit::Role::TabList)
            .on_key_down(
                cx.listener(|view, event: &gpui_kit::KeyDownEvent, window, cx| {
                    let pages = [
                        SettingsPage::Appearance,
                        SettingsPage::Syntax,
                        SettingsPage::Language,
                    ];
                    let index = pages
                        .iter()
                        .position(|page| *page == view.settings_dialog.page)
                        .unwrap_or(0);
                    let next = match event.keystroke.key.as_str() {
                        "right" | "down" => (index + 1) % pages.len(),
                        "left" | "up" => (index + pages.len() - 1) % pages.len(),
                        "home" => 0,
                        "end" => pages.len() - 1,
                        _ => return,
                    };
                    view.settings_dialog.page = pages[next];
                    cx.stop_propagation();
                    window.refresh();
                    cx.notify();
                }),
            )
            .gap(px(4.))
            .p(px(12.))
            .bg(tokens.surface_container_low)
            .when(narrow, |nav| nav.h_flex().w_full())
            .when(!narrow, |nav| nav.v_flex().w(px(176.)).flex_none());
        for (target, name, key, icon) in [
            (
                SettingsPage::Appearance,
                "appearance",
                MessageId::AppearanceHeading,
                IconName::Palette,
            ),
            (
                SettingsPage::Syntax,
                "syntax",
                MessageId::SettingsCodeHighlighting,
                IconName::File,
            ),
            (
                SettingsPage::Language,
                "language",
                MessageId::LocaleTooltip,
                IconName::Globe,
            ),
        ] {
            let weak = cx.weak_entity();
            let selected = target == page;
            nav = nav.child(
                Button::new(format!("settings-page-{name}"))
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .foreground(if selected {
                                tokens.on_primary_container
                            } else {
                                tokens.on_surface
                            })
                            .hover(tokens.hover)
                            .active(tokens.primary_container),
                    )
                    .role(gpui_kit::Role::Tab)
                    .label(self.locale.text(key))
                    .icon(icon)
                    .h(px(44.))
                    .rounded(theme::shape::CONTROL)
                    .when(!narrow, |button| button.w_full())
                    .when(narrow, |button| button.flex_1().min_w_0())
                    .selected(selected)
                    .on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |view, cx| {
                            view.settings_dialog.page = target;
                            window.refresh();
                            cx.notify();
                        });
                    }),
            );
        }
        let content = match page {
            SettingsPage::Appearance => div()
                .v_flex()
                .gap(px(20.))
                .child(self.locale.text(MessageId::SettingsAppearanceHint))
                .child(self.render_appearance_page(cx))
                .child(self.appearance_sample(cx))
                .into_any_element(),
            SettingsPage::Syntax => div()
                .v_flex()
                .gap(px(20.))
                .child(self.locale.text(MessageId::SettingsSyntaxHint))
                .child(self.render_syntax_page(window, cx))
                .into_any_element(),
            SettingsPage::Language => div()
                .v_flex()
                .gap(px(20.))
                .child(self.locale.text(MessageId::SettingsLanguageHint))
                .child(self.render_locale_selector(window, cx))
                .child(self.locale.text(MessageId::SettingsLanguageNote))
                .into_any_element(),
        };
        div()
            .id("settings-dialog-body")
            .test_support()
            .w_full()
            .flex_1()
            .min_h_0()
            .h_full()
            .when(narrow, |body| body.v_flex())
            // Stock h_flex centers children vertically; a scrolling column
            // must instead stretch against this allocated dialog body.
            .when(!narrow, |body| body.h_flex().items_stretch())
            .child(nav)
            .child(
                div()
                    .id("settings-content")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(24.))
                    .child(content),
            )
            .into_any_element()
    }

    fn settings_surface(
        &mut self,
        dialog: Dialog,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let tokens = MaterialTokens::current(cx);
        let weak = cx.weak_entity();
        let reset = weak.clone();
        let done = weak.clone();
        let body = weak.clone();
        dialog
            .title(self.locale.text(MessageId::SettingsTitle))
            .w(theme::sizing::SETTINGS_WIDTH)
            .h(theme::sizing::SETTINGS_HEIGHT)
            .p(px(24.))
            .bg(tokens.surface)
            .border_color(tokens.outline_variant)
            .rounded(theme::shape::APPEARANCE_PANEL)
            .overlay_closable(true)
            .content(move |content, window, cx| {
                // A zero intrinsic height lets Kit's header/body flex parent
                // allocate the viewport instead of the page's natural height.
                content.p_0().min_h_0().h_0().overflow_hidden().child(
                    body.update(cx, |view, cx| view.settings_body(window, cx))
                        .unwrap_or_else(|_| div().into_any_element()),
                )
            })
            .footer(
                div()
                    .id("settings-footer")
                    .test_support()
                    .h_flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        Button::new("settings-reset")
                            .ghost()
                            .label(self.locale.text(MessageId::SettingsReset))
                            .on_click(move |_, window, cx| {
                                let _ =
                                    reset.update(cx, |view, cx| match view.settings_dialog.page {
                                        SettingsPage::Appearance => {
                                            view.select_appearance(
                                                theme::AppearancePreference::System,
                                                window,
                                                cx,
                                            );
                                            view.select_theme_preset(ThemePreset::Teal, window, cx);
                                        }
                                        SettingsPage::Syntax => {
                                            view.select_syntax_theme(false, None, window, cx);
                                            view.select_syntax_theme(true, None, window, cx);
                                        }
                                        SettingsPage::Language => {
                                            view.select_locale(LocalePreference::System, window, cx)
                                        }
                                    });
                            }),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("settings-done")
                            .primary()
                            .label(self.locale.text(MessageId::SettingsDone))
                            .on_click(move |_, window, cx| {
                                let _ = done.update(cx, |view, cx| view.finish_settings(cx));
                                window.close_dialog(cx);
                            }),
                    ),
            )
            .on_close(move |_, _, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.finish_settings(cx);
                });
            })
    }

    fn finish_settings(&mut self, cx: &mut Context<Self>) {
        self.locale.reset_selector();
        self.settings_dialog.open = false;
        self.settings_dialog.preview = None;
        self.settings_dialog.selectors = Default::default();
        cx.notify();
    }

    fn appearance_sample(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tokens = MaterialTokens::current(cx);
        let projects = self.locale.text(MessageId::NavigatorProjects);
        div()
            .id("settings-appearance-sample")
            .test_support()
            .h(theme::sizing::SETTINGS_APPEARANCE_SAMPLE_HEIGHT)
            .w_full()
            .h_flex()
            .gap(px(12.))
            .p(px(12.))
            .rounded(theme::shape::CONTROL)
            .border_1()
            .border_color(tokens.outline_variant)
            .bg(tokens.outer_canvas)
            .text_size(px(12.))
            .child(
                div()
                    .w(px(124.))
                    .v_flex()
                    .gap(px(12.))
                    .p(px(4.))
                    .child("MiniPi")
                    .child(
                        div()
                            .p(px(8.))
                            .rounded(theme::shape::BADGE)
                            .bg(tokens.primary_container)
                            .text_color(tokens.on_primary_container)
                            .child(projects),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .rounded(theme::shape::CONTROL)
                    .bg(tokens.surface)
                    .child(
                        div()
                            .p(px(8.))
                            .bg(tokens.surface_container_low)
                            .child(self.locale.text(MessageId::SettingsSampleSession)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .v_flex()
                            .p(px(12.))
                            .gap(px(12.))
                            .child(self.locale.text(MessageId::SettingsSampleMessage))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .p(px(8.))
                                    .border_1()
                                    .border_color(tokens.outline_variant)
                                    .rounded(theme::shape::BADGE)
                                    .text_color(tokens.on_surface_variant)
                                    .child(self.locale.text(MessageId::SettingsSampleInput)),
                            ),
                    ),
            )
    }

    pub(super) fn syntax_sample(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let label = self.locale.text(MessageId::SettingsSyntaxPreview);
        let Some(resources) = &self.syntax_settings.resources else {
            return div().into_any_element();
        };
        let registry = resources.read(cx).registry();
        let status = registry.status();
        let revisions = (status.syntax_revision, status.theme_revision);
        let appearance = SyntaxAppearance {
            dark: theme::effective_mode(self.saved.metadata.appearance, window.appearance())
                .is_dark(),
            light_theme: self.syntax_settings.themes.light.clone(),
            dark_theme: self.syntax_settings.themes.dark.clone(),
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
        if self.settings_dialog.preview.is_none() {
            let binding = EditorSyntax::new(
                registry,
                "settings-preview.rs".into(),
                "source.rust".into(),
                appearance.clone(),
            );
            let editor = cx.new(|cx| {
                let mut editor = EditorState::new(window, cx).default_value(
                    "// Highlighting uses your selected theme\nfn greet(name: &str) -> String {\n    let message = format!(\"Hello, {}!\", name);\n    println!(\"{}\", message);\n    message\n}\n\nfn main() {\n    greet(\"MiniPi\");\n}\n");
                editor.set_highlighter("source.rust", cx);
                editor.set_highlighter_factory(binding.factory(), cx);
                editor
            });
            self.settings_dialog.preview = Some(SyntaxPreview {
                editor,
                binding,
                appearance: appearance.clone(),
                revisions,
            });
        }
        let preview = self
            .settings_dialog
            .preview
            .as_mut()
            .expect("preview created");
        if preview.appearance != appearance || preview.revisions != revisions {
            preview.editor.update(cx, |editor, cx| {
                preview
                    .binding
                    .refresh(appearance.clone(), editor, window, cx)
            });
            preview.appearance = appearance;
            preview.revisions = revisions;
        }
        div()
            .id("settings-syntax-preview")
            .test_support()
            .w_full()
            .h(theme::sizing::SETTINGS_SYNTAX_SAMPLE_HEIGHT)
            .v_flex()
            .gap(px(8.))
            .child(label.clone())
            .child(
                Editor::new(&preview.editor)
                    .readonly(true)
                    .when_some(background, |editor, background| editor.bg(background))
                    .bordered(false)
                    .text_size(px(13.))
                    .line_height(px(26.))
                    .h(px(286.))
                    .aria_label(label),
            )
            .into_any_element()
    }
}

pub(super) fn syntax_selector(
    dark: bool,
    entries: Vec<(Option<String>, String)>,
    selected: Option<String>,
    weak: WeakEntity<AppView>,
    state: std::rc::Rc<std::cell::RefCell<SelectorState>>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> impl IntoElement {
    use crate::ui::components::selector::{Choice, select};
    let kind = if dark { "dark" } else { "light" };
    let label = entries
        .iter()
        .find(|(id, _)| *id == selected)
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| selected.clone().unwrap_or_default());
    let choices = entries
        .into_iter()
        .enumerate()
        .map(|(index, (value, name))| {
            Choice::new(format!("syntax-theme-{kind}-{index}"), value, name)
        })
        .collect();
    let selector = state.borrow_mut().sync(
        choices,
        Some(selected),
        true,
        std::rc::Rc::new(move |id, window, cx| {
            let _ = weak.update(cx, |view, cx| {
                view.select_syntax_theme(dark, id, window, cx)
            });
        }),
        window,
        cx,
    );
    select(
        format!("syntax-select-{kind}"),
        &selector,
        label.clone(),
        cx,
    )
    .placeholder(label)
    .menu_width(px(640.).min((window.viewport_size().width - px(48.)).max(px(120.))))
}
